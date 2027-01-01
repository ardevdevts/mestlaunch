//! Bounded filesystem watcher with burst debouncing (spec §6.4).
//!
//! Each available scope root gets its own `notify` watcher (inotify on Linux,
//! ReadDirectoryChangesW on Windows), but watches are installed per directory
//! up to [`MAX_WATCH_DEPTH`] and capped at [`WATCH_BUDGET`] per root, skipping
//! hidden and noise directories. Deeper directories are covered by a periodic
//! sweep instead of one watch per directory, so a broad scope cannot exhaust
//! the OS watch limit. A single trailing debounce coalesces bursts of
//! creates/renames/deletes into one refresh. Buffer overflow forces a full
//! resync, and disconnected roots are probed until they reappear so they can
//! be rescanned without restarting the app.
//!
//! `WatchBackend` is an injectable seam: headless tests drive synthetic
//! signals through a fake backend instead of spawning OS watchers.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use notify::Watcher as NotifyWatcher;

use crate::core::path::normalize_path;
use crate::features::files::scan;
use crate::platform;

/// Trailing debounce applied to bursts of filesystem changes.
pub const DEFAULT_DEBOUNCE: Duration = Duration::from_secs(1);
/// How often unavailable scope roots are probed for reconnection.
pub const RECONNECT_POLL: Duration = Duration::from_secs(3);
/// Deepest directory level that gets its own OS watch; children below it are
/// covered by [`SWEEP_INTERVAL`] sweeps.
pub const MAX_WATCH_DEPTH: usize = 6;
/// Maximum number of directory watches installed for one scope root. When a
/// scope has more directories than this, the remaining ones fall back to the
/// periodic sweep.
pub const WATCH_BUDGET: usize = 4096;
/// How often the watched scopes are swept to pick up changes in directories
/// without a watch.
pub const SWEEP_INTERVAL: Duration = Duration::from_secs(300);

/// The kind of refresh a coalesced burst requests from the index service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshKind {
    /// Normal debounced refresh of the watched scopes.
    Refresh,
    /// Full resync: buffer overflow, root reconnection, or scope change.
    Resync,
}

/// Normalized signal emitted by a root watcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WatchSignal {
    pub root: PathBuf,
    pub kind: SignalKind,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignalKind {
    Changed,
    Overflow,
    Disconnected,
    Reconnected,
}

/// A live bounded watch. The handle must be kept alive for the watch to stay
/// active; dropping it unwatches the root.
pub trait RootWatch: Send + 'static {}

/// Seam for creating one bounded watcher per scope root.
pub trait WatchBackend: Send + 'static {
    fn watch(&mut self, root: &Path, tx: Sender<WatchSignal>)
        -> io::Result<Box<dyn RootWatch>>;
}

impl WatchBackend for Box<dyn WatchBackend> {
    fn watch(
        &mut self,
        root: &Path,
        tx: Sender<WatchSignal>,
    ) -> io::Result<Box<dyn RootWatch>> {
        (**self).watch(root, tx)
    }
}

/// Target for coalesced refresh requests.
pub trait RefreshSink: Send + Sync + 'static {
    fn request_refresh(&self, kind: RefreshKind);
}

/// Trailing debounce state machine shared by the supervisor and unit tests.
#[derive(Debug)]
pub struct Debounce {
    duration: Duration,
    pending: Option<RefreshKind>,
    since: Option<Instant>,
}

impl Debounce {
    pub fn new(duration: Duration) -> Self {
        Self {
            duration,
            pending: None,
            since: None,
        }
    }

    /// Feed one signal. Returns a refresh immediately for signals that bypass
    /// debouncing (overflow/reconnect); otherwise the caller should schedule a
    /// wake for `deadline()`.
    pub fn push(&mut self, kind: SignalKind, now: Instant) -> Option<RefreshKind> {
        match kind {
            SignalKind::Changed => {
                // Every event in a burst restarts the trailing window.
                self.pending = Some(self.pending.unwrap_or(RefreshKind::Refresh));
                self.since = Some(now);
                None
            }
            SignalKind::Disconnected => {
                // Drop stale rows for the unavailable root after the burst.
                self.pending = Some(RefreshKind::Resync);
                self.since = Some(now);
                None
            }
            SignalKind::Overflow | SignalKind::Reconnected => {
                // A lost event buffer or a reattached mount cannot wait for a
                // trailing window; also clears any pending debounced refresh so
                // the burst produces exactly one full resync.
                self.pending = None;
                self.since = None;
                Some(RefreshKind::Resync)
            }
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.since.map(|since| since + self.duration)
    }

    /// Emits the pending refresh once the debounce window has elapsed.
    pub fn poll(&mut self, now: Instant) -> Option<RefreshKind> {
        if self.deadline().is_some_and(|deadline| now >= deadline) {
            self.since = None;
            self.pending.take()
        } else {
            None
        }
    }

    pub fn clear(&mut self) {
        self.pending = None;
        self.since = None;
    }
}

enum Control {
    UpdateRoots(Vec<PathBuf>),
    CancelPending,
    Stop,
}

/// Owns the watcher supervisor thread and its control channel.
///
/// Dropping the handle stops all root watchers and joins the supervisor.
pub struct Watcher {
    control: Sender<Control>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Watcher {
    pub fn start<B, S>(
        backend: B,
        sink: Arc<S>,
        roots: Vec<PathBuf>,
        debounce: Duration,
        reconnect_poll: Duration,
    ) -> Self
    where
        B: WatchBackend,
        S: RefreshSink,
    {
        let (signal_tx, signal_rx) = mpsc::channel();
        let (control_tx, control_rx) = mpsc::channel();
        let supervisor = Supervisor {
            backend,
            sink,
            debounce: Debounce::new(debounce),
            signal_tx,
            signal_rx,
            control_rx,
            watched: HashMap::new(),
            offline: HashSet::new(),
            reconnect_poll,
        };
        let thread = std::thread::spawn(move || supervisor.run(roots));
        Self {
            control: control_tx,
            thread: Mutex::new(Some(thread)),
        }
    }

    /// Reconcile recursive watches with the current scope roots.
    pub fn update_roots(&self, roots: Vec<PathBuf>) {
        let _ = self.control.send(Control::UpdateRoots(roots));
    }

    /// Discard a pending debounced refresh (used by `Stop Indexing`).
    pub fn cancel_pending(&self) {
        let _ = self.control.send(Control::CancelPending);
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.control.send(Control::Stop);
        if let Some(handle) = self
            .thread
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
        {
            let _ = handle.join();
        }
    }
}

struct Supervisor<B: WatchBackend, S: RefreshSink> {
    backend: B,
    sink: Arc<S>,
    debounce: Debounce,
    /// Kept alive so `signal_rx` never disconnects while no roots are watched.
    #[allow(dead_code)]
    signal_tx: Sender<WatchSignal>,
    signal_rx: Receiver<WatchSignal>,
    control_rx: Receiver<Control>,
    watched: HashMap<PathBuf, Box<dyn RootWatch>>,
    offline: HashSet<PathBuf>,
    reconnect_poll: Duration,
}

impl<B: WatchBackend, S: RefreshSink> Supervisor<B, S> {
    fn run(mut self, roots: Vec<PathBuf>) {
        self.sync_roots(roots);
        let mut next_probe = Instant::now() + self.reconnect_poll;
        let mut next_sweep = Instant::now() + SWEEP_INTERVAL;
        loop {
            loop {
                match self.control_rx.try_recv() {
                    Ok(Control::UpdateRoots(roots)) => self.sync_roots(roots),
                    Ok(Control::CancelPending) => self.debounce.clear(),
                    Ok(Control::Stop) | Err(TryRecvError::Disconnected) => return,
                    Err(TryRecvError::Empty) => break,
                }
            }
            let now = Instant::now();
            if let Some(kind) = self.debounce.poll(now) {
                self.sink.request_refresh(kind);
            }
            if now >= next_sweep {
                next_sweep = now + SWEEP_INTERVAL;
                if !self.watched.is_empty() {
                    self.sink.request_refresh(RefreshKind::Refresh);
                }
            }
            let deadline = self
                .debounce
                .deadline()
                .unwrap_or(now + self.reconnect_poll)
                .min(now + self.reconnect_poll)
                .min(next_sweep);
            let timeout = deadline.saturating_duration_since(Instant::now());
            match self.signal_rx.recv_timeout(timeout) {
                Ok(signal) => self.handle_signal(signal),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if Instant::now() >= next_probe {
                self.probe_roots();
                next_probe = Instant::now() + self.reconnect_poll;
            }
        }
    }

    fn sync_roots(&mut self, wanted: Vec<PathBuf>) {
        let wanted: HashSet<PathBuf> = wanted
            .into_iter()
            .map(|root| normalize_path(&root))
            .filter(|root| root.is_absolute())
            .collect();
        self.watched.retain(|root, _| wanted.contains(root));
        self.offline.retain(|root| wanted.contains(root));
        for root in wanted {
            if self.watched.contains_key(&root) {
                continue;
            }
            self.ensure_watch(&root);
        }
    }

    /// Attach a root watch and emit a resync if it came back from offline.
    fn ensure_watch(&mut self, root: &Path) {
        let was_offline = self.offline.contains(root);
        if self.attach(root) && was_offline {
            eprintln!("mestlauch: scope root reconnected: {}", root.display());
            self.sink.request_refresh(RefreshKind::Resync);
        }
    }

    fn attach(&mut self, root: &Path) -> bool {
        if !platform::is_indexable_location(root) || platform::is_symlink(root) {
            self.offline.insert(root.to_path_buf());
            return false;
        }
        match self.backend.watch(root, self.signal_tx.clone()) {
            Ok(handle) => {
                self.watched.insert(root.to_path_buf(), handle);
                self.offline.remove(root);
                true
            }
            Err(error) => {
                eprintln!(
                    "mestlauch: cannot watch scope root {}: {error}",
                    root.display()
                );
                self.offline.insert(root.to_path_buf());
                false
            }
        }
    }

    fn handle_signal(&mut self, signal: WatchSignal) {
        let root = normalize_path(&signal.root);
        let now = Instant::now();
        let immediate = match signal.kind {
            SignalKind::Changed => {
                if self.watched.contains_key(&root) {
                    self.debounce.push(SignalKind::Changed, now)
                } else {
                    None
                }
            }
            SignalKind::Overflow => {
                // A dropped event buffer may have hidden structural changes:
                // re-attach the root watch and force a full resync, clearing
                // any pending debounced refresh.
                self.watched.remove(&root);
                let _ = self.attach(&root);
                self.debounce.push(SignalKind::Overflow, now)
            }
            SignalKind::Disconnected => {
                self.watched.remove(&root);
                self.offline.insert(root.clone());
                self.debounce.push(SignalKind::Disconnected, now)
            }
            SignalKind::Reconnected => {
                self.offline.remove(&root);
                let _ = self.attach(&root);
                self.debounce.push(SignalKind::Reconnected, now)
            }
        };
        if let Some(kind) = immediate.or_else(|| self.debounce.poll(now)) {
            self.sink.request_refresh(kind);
        }
    }

    /// Detects vanished watched roots and reattaches offline roots when they
    /// become available again.
    fn probe_roots(&mut self) {
        let stale: Vec<PathBuf> = self
            .watched
            .keys()
            .filter(|root| !platform::is_indexable_location(root))
            .cloned()
            .collect();
        for root in stale {
            self.watched.remove(&root);
            self.offline.insert(root.clone());
            if let Some(kind) = self
                .debounce
                .push(SignalKind::Disconnected, Instant::now())
            {
                self.sink.request_refresh(kind);
            }
        }
        let offline: Vec<PathBuf> = self.offline.iter().cloned().collect();
        for root in offline {
            self.ensure_watch(&root);
        }
    }
}

/// `notify`-backed bounded watcher for Linux (inotify) and Windows
/// (ReadDirectoryChangesW).
pub struct NotifyBackend;

/// Keeps the OS watcher handle alive for the lifetime of the root watch.
struct NotifyRootWatch {
    commands: Sender<WatchCommand>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

enum WatchCommand {
    Event(notify::Result<notify::Event>),
    Stop,
}

impl RootWatch for NotifyRootWatch {}

impl Drop for NotifyRootWatch {
    fn drop(&mut self) {
        let _ = self.commands.send(WatchCommand::Stop);
        if let Some(handle) = self
            .thread
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
        {
            let _ = handle.join();
        }
    }
}

/// Owns the OS watcher plus the per-directory watch table for one root.
struct WatchTree {
    watcher: notify::RecommendedWatcher,
    /// Watched directory to its depth below the root.
    watched: HashMap<PathBuf, usize>,
}

impl WatchTree {
    fn add_tree(&mut self, seeds: Vec<(PathBuf, usize)>) {
        let budget = WATCH_BUDGET.saturating_sub(self.watched.len());
        let plan = plan_watches(seeds, budget, &|dir| !self.watched.contains_key(dir));
        for (dir, depth) in plan {
            if self
                .watcher
                .watch(&dir, notify::RecursiveMode::NonRecursive)
                .is_ok()
            {
                self.watched.insert(dir, depth);
            }
        }
    }

    fn handle_event(&mut self, event: &notify::Event) {
        let mut seeds = Vec::new();
        for path in &event.paths {
            if self.watched.contains_key(path) {
                if event.kind.is_remove() || !path.is_dir() {
                    self.watched.remove(path);
                }
                continue;
            }
            let arrived = event.kind.is_create()
                || matches!(
                    event.kind,
                    notify::EventKind::Modify(notify::event::ModifyKind::Name(_))
                );
            if !arrived {
                continue;
            }
            let Some(parent) = path.parent() else {
                continue;
            };
            let Some(&depth) = self.watched.get(parent) else {
                continue;
            };
            if depth >= MAX_WATCH_DEPTH || !watchable_dir(path) {
                continue;
            }
            seeds.push((path.to_path_buf(), depth + 1));
        }
        if !seeds.is_empty() {
            self.add_tree(seeds);
        }
    }
}

/// Directories worth installing a watch on: real directories that are neither
/// hidden nor noise, matching the scan filter closely enough that watches are
/// never spent on trees the index ignores.
fn watchable_dir(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return false;
    }
    if platform::is_hidden_or_system(path) {
        return false;
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    !scan::is_noise_dir_name(name)
}

/// Breadth-first list of directories to watch at or below `seeds`, stopping at
/// [`MAX_WATCH_DEPTH`] and [`WATCH_BUDGET`].
fn plan_watches(
    seeds: Vec<(PathBuf, usize)>,
    budget: usize,
    accepts: &dyn Fn(&Path) -> bool,
) -> Vec<(PathBuf, usize)> {
    let mut plan = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut queue: VecDeque<(PathBuf, usize)> = seeds.into();
    while let Some((dir, depth)) = queue.pop_front() {
        if plan.len() >= budget || depth > MAX_WATCH_DEPTH {
            continue;
        }
        if !seen.insert(dir.clone()) {
            continue;
        }
        if depth > 0 && !watchable_dir(&dir) {
            continue;
        }
        if !accepts(&dir) {
            continue;
        }
        plan.push((dir.clone(), depth));
        if depth == MAX_WATCH_DEPTH {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let is_dir = entry
                .file_type()
                .map(|kind| kind.is_dir() && !kind.is_symlink())
                .unwrap_or(false);
            if is_dir {
                queue.push_back((entry.path(), depth + 1));
            }
        }
    }
    plan
}

impl WatchBackend for NotifyBackend {
    fn watch(
        &mut self,
        root: &Path,
        tx: Sender<WatchSignal>,
    ) -> io::Result<Box<dyn RootWatch>> {
        let root = root.to_path_buf();
        let (commands, command_rx) = mpsc::channel();
        let signal_tx = tx.clone();
        let event_root = root.clone();
        let command_tx = commands.clone();
        let watcher = notify::recommended_watcher(
            move |result: notify::Result<notify::Event>| {
                let kind = match &result {
                    Ok(event) if event.need_rescan() => SignalKind::Overflow,
                    Ok(event) if matches!(event.kind, notify::EventKind::Access(_)) => return,
                    Ok(_) => SignalKind::Changed,
                    Err(error) => {
                        eprintln!(
                            "mestlauch: file watcher error for {}: {error}",
                            event_root.display()
                        );
                        match error.kind {
                            notify::ErrorKind::PathNotFound
                            | notify::ErrorKind::WatchNotFound
                            | notify::ErrorKind::MaxFilesWatch => SignalKind::Disconnected,
                            _ => SignalKind::Overflow,
                        }
                    }
                };
                let _ = signal_tx.send(WatchSignal {
                    root: event_root.clone(),
                    kind,
                });
                let _ = command_tx.send(WatchCommand::Event(result));
            },
        )
        .map_err(|error| io::Error::other(error.to_string()))?;
        let mut tree = WatchTree {
            watcher,
            watched: HashMap::new(),
        };
        tree.add_tree(vec![(root, 0)]);
        let thread = std::thread::spawn(move || {
            while let Ok(command) = command_rx.recv() {
                match command {
                    WatchCommand::Event(Ok(event)) => tree.handle_event(&event),
                    WatchCommand::Event(Err(_)) => {}
                    WatchCommand::Stop => break,
                }
            }
            drop(tree);
        });
        Ok(Box::new(NotifyRootWatch {
            commands,
            thread: Mutex::new(Some(thread)),
        }))
    }
}

#[cfg(test)]
pub mod testing {
    use super::*;

    /// Faked watcher backend: records watched roots and lets tests inject
    /// signals without spawning a real filesystem watcher.
    #[derive(Clone, Default)]
    pub struct FakeBackend {
        state: Arc<Mutex<FakeState>>,
    }

    #[derive(Default)]
    struct FakeState {
        signals: HashMap<PathBuf, Sender<WatchSignal>>,
        watched: HashSet<PathBuf>,
        unavailable: HashSet<PathBuf>,
    }

    struct FakeRootWatch {
        state: Arc<Mutex<FakeState>>,
        root: PathBuf,
    }

    impl Drop for FakeRootWatch {
        fn drop(&mut self) {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            state.watched.remove(&self.root);
            state.signals.remove(&self.root);
        }
    }

    impl RootWatch for FakeRootWatch {}

    impl FakeBackend {
        pub fn watched_roots(&self) -> Vec<PathBuf> {
            self.state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .watched
                .iter()
                .cloned()
                .collect()
        }

        pub fn set_unavailable(&self, root: &Path, unavailable: bool) {
            let root = normalize_path(root);
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if unavailable {
                state.unavailable.insert(root);
            } else {
                state.unavailable.remove(&root);
            }
        }

        pub fn signal(&self, root: &Path, kind: SignalKind) {
            let root = normalize_path(root);
            let tx = self
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .signals
                .get(&root)
                .cloned();
            if let Some(tx) = tx {
                let _ = tx.send(WatchSignal { root, kind });
            }
        }
    }

    impl WatchBackend for FakeBackend {
        fn watch(
            &mut self,
            root: &Path,
            tx: Sender<WatchSignal>,
        ) -> io::Result<Box<dyn RootWatch>> {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if state.unavailable.contains(root)
                || !platform::is_indexable_location(root)
                || platform::is_symlink(root)
            {
                return Err(io::Error::from(io::ErrorKind::NotFound));
            }
            state.watched.insert(root.to_path_buf());
            state.signals.insert(root.to_path_buf(), tx);
            Ok(Box::new(FakeRootWatch {
                state: Arc::clone(&self.state),
                root: root.to_path_buf(),
            }))
        }
    }

    /// Records every refresh requested by the supervisor.
    #[derive(Clone, Default)]
    pub struct RecordingSink {
        events: Arc<Mutex<Vec<RefreshKind>>>,
    }

    impl RecordingSink {
        pub fn events(&self) -> Vec<RefreshKind> {
            self.events
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone()
        }
    }

    impl RefreshSink for RecordingSink {
        fn request_refresh(&self, kind: RefreshKind) {
            self.events
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push(kind);
        }
    }

    #[test]
    fn debounce_coalesces_burst_and_overflow_bypasses_it() {
        let start = Instant::now();
        let mut debounce = Debounce::new(Duration::from_millis(200));
        assert_eq!(debounce.push(SignalKind::Changed, start), None);
        assert_eq!(debounce.push(SignalKind::Changed, start + Duration::from_millis(100)), None);
        assert_eq!(debounce.push(SignalKind::Disconnected, start + Duration::from_millis(150)), None);
        assert_eq!(
            debounce.deadline(),
            Some(start + Duration::from_millis(350))
        );
        assert_eq!(debounce.poll(start + Duration::from_millis(300)), None);
        assert_eq!(
            debounce.poll(start + Duration::from_millis(350)),
            Some(RefreshKind::Resync)
        );
        assert_eq!(debounce.poll(start + Duration::from_millis(600)), None);

        assert_eq!(debounce.push(SignalKind::Changed, start), None);
        assert_eq!(
            debounce.push(SignalKind::Overflow, start + Duration::from_millis(20)),
            Some(RefreshKind::Resync)
        );
        assert_eq!(debounce.poll(start + Duration::from_millis(500)), None);
    }
}

#[cfg(test)]
mod plan_tests {
    use super::*;
    use std::fs;

    #[test]
    fn plan_respects_depth_noise_and_budget() {
        let root = std::env::temp_dir().join(format!("mestlauch-watch-plan-{}", std::process::id()));
        let mut path = root.clone();
        for level in 0..=MAX_WATCH_DEPTH + 2 {
            path = path.join(format!("level{level}"));
            fs::create_dir_all(&path).expect("nested dir");
        }
        fs::create_dir_all(root.join("node_modules").join("pkg")).expect("noise dir");
        fs::create_dir_all(root.join(".hidden")).expect("hidden dir");

        let plan = plan_watches(vec![(root.clone(), 0)], WATCH_BUDGET, &|_| true);
        let depth_of = |suffix: &str| {
            plan.iter()
                .find(|(dir, _)| dir.ends_with(suffix))
                .map(|(_, depth)| *depth)
        };
        assert_eq!(depth_of("level0"), Some(1));
        assert_eq!(depth_of(&format!("level{}", MAX_WATCH_DEPTH - 1)), Some(MAX_WATCH_DEPTH));
        assert_eq!(depth_of(&format!("level{MAX_WATCH_DEPTH}")), None);
        assert_eq!(depth_of(&format!("level{}", MAX_WATCH_DEPTH + 1)), None);
        assert!(plan.iter().all(|(dir, _)| !dir.ends_with("node_modules")));
        assert!(plan.iter().all(|(dir, _)| !dir.ends_with(".hidden")));

        let capped = plan_watches(vec![(root.clone(), 0)], 1, &|_| true);
        assert_eq!(capped.len(), 1);
        let _ = fs::remove_dir_all(&root);
    }
}
