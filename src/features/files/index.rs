use std::fs;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::core::path::path_key;
use crate::core::settings::Settings;
use crate::features::files::model::{
    CACHE_VERSION, FileIndex, FileRecord, IndexConfig, MAX_CACHE_BYTES,
};
use crate::features::files::recent::RecentFiles;
use crate::features::files::scan::{self, DirItem, ScanResult};
use crate::features::files::search_worker::{FileSearchOutput, SearchEngine};
use crate::features::files::watch::{self, DEFAULT_DEBOUNCE, RECONNECT_POLL, RefreshKind};
use crate::storage;

/// Injectable directory reader for deterministic cancellation tests.
type ReadDirFn = Arc<
    dyn Fn(&Path, &mut dyn FnMut(DirItem) -> bool) -> io::Result<()> + Send + Sync,
>;

#[derive(Clone)]
struct IndexState {
    snapshot: Arc<RwLock<Arc<FileIndex>>>,
    config: Arc<RwLock<IndexConfig>>,
    recent: Arc<RwLock<RecentFiles>>,
    gate: Arc<Mutex<()>>,
    revision: Arc<AtomicU64>,
    read_dir: Option<ReadDirFn>,
}

/// Status exposed for Settings → Files (PER-91) and diagnostics.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct IndexStatus {
    pub started: bool,
    pub indexing: bool,
    pub watcher_active: bool,
    pub records: usize,
    pub truncated: bool,
    pub offline_scopes: Vec<PathBuf>,
    pub scanned_at: Option<u64>,
}

/// Owns the atomic snapshot, config, recent list, serialized scan worker, and
/// bounded scope watchers.
///
/// Readers clone the snapshot under a short read lock and never wait on a scan.
/// Scans are cooperative and swap the snapshot only on completion; cancelling
/// one keeps the last good snapshot intact.
pub struct FileIndexService {
    state: IndexState,
    started: AtomicBool,
    active_cancel: Mutex<Option<Arc<AtomicBool>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    watcher: Mutex<Option<watch::Watcher>>,
    backend: Mutex<Option<Box<dyn watch::WatchBackend>>>,
    search: Arc<SearchEngine>,
    debounce: Duration,
    reconnect_poll: Duration,
}

impl Default for FileIndexService {
    fn default() -> Self {
        Self::new()
    }
}

impl watch::RefreshSink for Weak<FileIndexService> {
    fn request_refresh(&self, kind: RefreshKind) {
        if let Some(service) = self.upgrade() {
            service.apply_refresh(kind);
        }
    }
}

impl FileIndexService {
    pub fn new() -> Self {
        Self {
            state: IndexState {
                snapshot: Arc::new(RwLock::new(Arc::new(FileIndex::default()))),
                config: Arc::new(RwLock::new(IndexConfig {
                    scopes: Vec::new(),
                    ignore_patterns: Vec::new(),
                    include_hidden: false,
                })),
                recent: Arc::new(RwLock::new(RecentFiles::default())),
                gate: Arc::new(Mutex::new(())),
                revision: Arc::new(AtomicU64::new(0)),
                read_dir: None,
            },
            started: AtomicBool::new(false),
            active_cancel: Mutex::new(None),
            worker: Mutex::new(None),
            watcher: Mutex::new(None),
            backend: Mutex::new(None),
            search: Arc::new(SearchEngine::new()),
            debounce: DEFAULT_DEBOUNCE,
            reconnect_poll: RECONNECT_POLL,
        }
    }

    /// Override the debounce window (used by watcher tests).
    #[allow(dead_code)]
    pub fn with_debounce(mut self, debounce: Duration) -> Self {
        self.debounce = debounce;
        self
    }

    /// Slow each background search chunk (used by async streaming tests).
    #[allow(dead_code)]
    pub fn with_search_pace(mut self, pace: Duration) -> Self {
        self.search = Arc::new(SearchEngine::with_pace(pace));
        self
    }

    /// Inject a faked watcher backend (used by watcher tests).
    #[allow(dead_code)]
    pub fn with_watch_backend(self, backend: Box<dyn watch::WatchBackend>) -> Self {
        *self
            .backend
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(backend);
        self
    }

    /// Override directory enumeration (used by cancellation tests).
    #[allow(dead_code)]
    pub fn with_read_dir(mut self, read_dir: ReadDirFn) -> Self {
        self.state.read_dir = Some(read_dir);
        self
    }

    pub fn started(&self) -> bool {
        self.started.load(Ordering::SeqCst)
    }

    /// Increments whenever a new snapshot is published, so the open Files view
    /// can re-filter in place even if a scan finishes between poll ticks.
    pub fn revision(&self) -> u64 {
        self.state.revision.load(Ordering::SeqCst)
    }

    /// Cheap shared snapshot for readers that must not copy the whole index.
    pub fn snapshot_arc(&self) -> Arc<FileIndex> {
        self.state
            .snapshot
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    /// Status for Settings → Files (PER-91) and the watcher.
    #[allow(dead_code)]
    pub fn status(&self) -> IndexStatus {
        let snapshot = self.snapshot_arc();
        let config = self.config();
        let mut offline = snapshot.offline_scopes.clone();
        for scope in &config.scopes {
            if !crate::platform::is_indexable_location(scope)
                && !offline
                    .iter()
                    .any(|existing| path_key(existing) == path_key(scope))
            {
                offline.push(scope.clone());
            }
        }
        IndexStatus {
            started: self.started(),
            indexing: self.is_indexing(),
            watcher_active: self
                .watcher
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .is_some(),
            records: snapshot.records.len(),
            truncated: snapshot.truncated,
            offline_scopes: offline,
            scanned_at: snapshot.scanned_at,
        }
    }

    pub fn is_indexing(&self) -> bool {
        self.worker
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
            .is_some_and(|handle| !handle.is_finished())
    }

    pub fn config(&self) -> IndexConfig {
        self.state
            .config
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    /// Returns true when crawl-relevant settings changed.
    pub fn sync_config(&self, settings: &Settings) -> bool {
        let next = IndexConfig::from_settings(settings);
        let mut config = self
            .state
            .config
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if *config == next {
            return false;
        }
        *config = next;
        true
    }

    /// Apply live scope/hidden/ignore changes from Settings → Files (PER-91)
    /// and schedule a reindex without restarting. Returns true when a reindex
    /// was scheduled; an unstarted index stays lazy.
    pub fn apply_settings(self: &Arc<Self>, settings: &Settings) -> bool {
        if !self.started() {
            self.sync_config(settings);
            return false;
        }
        if self.sync_config(settings) {
            self.sync_watcher_roots();
            self.start_scan_with_cache(storage::files_index_path(), true);
            true
        } else {
            false
        }
    }

    #[allow(dead_code)]
    pub fn snapshot(&self) -> FileIndex {
        (*self.snapshot_arc()).clone()
    }

    /// Returns the latest incremental search output without touching the index
    /// or running a search on the caller's thread.
    pub fn search_output(&self) -> FileSearchOutput {
        self.search.output()
    }

    pub fn search_revision(&self) -> u64 {
        self.search.revision()
    }

    pub fn request_search(&self, query: &str, limit: usize) -> u64 {
        let (snapshot, revision) = loop {
            let before = self.revision();
            let snapshot = self.snapshot_arc();
            let after = self.revision();
            if before == after {
                break (snapshot, before);
            }
        };
        self.search
            .request(snapshot, revision, query, limit)
    }

    pub fn cancel_search(&self) {
        self.search.cancel();
    }

    pub fn is_searching(&self) -> bool {
        self.search.is_searching()
    }

    pub fn set_search_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.search.set_wake(wake);
    }

    /// Finds records for a small list of paths using the sorted snapshot, with
    /// a linear fallback for unsorted/test snapshots.
    pub fn records_for_paths(&self, paths: &[std::path::PathBuf]) -> Vec<Option<FileRecord>> {
        let snapshot = self.snapshot_arc();
        paths
            .iter()
            .map(|path| {
                let key = path_key(path);
                let found = snapshot
                    .records
                    .binary_search_by(|record| compare_record_path(record, &key))
                    .ok()
                    .map(|index| snapshot.records[index].clone())
                    .or_else(|| {
                        (snapshot.records.len() <= 4096)
                            .then(|| {
                                snapshot
                                    .records
                                    .iter()
                                    .find(|record| record.key() == key)
                                    .cloned()
                            })
                            .flatten()
                    });
                found
            })
            .collect()
    }

    /// Empty-query rows in the Files view (PER-86) and tests.
    pub fn recent(&self) -> Vec<PathBuf> {
        self.state
            .recent
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .paths()
            .to_vec()
    }

    pub fn record_recent_open(&self, path: &Path) {
        let recent = {
            let mut guard = self
                .state
                .recent
                .write()
                .unwrap_or_else(|error| error.into_inner());
            guard.record(path);
            guard.clone()
        };
        if let Err(error) = storage::save_files_recent(&recent) {
            eprintln!("mestlauch: failed to save recent files: {error}");
        }
    }

    /// Lazy start: loads the warm cache and recent list, starts the bounded
    /// scope watchers, then scans in the background. A second call is a no-op.
    pub fn ensure_started(self: &Arc<Self>, settings: &Settings) {
        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }
        self.sync_config(settings);
        if let Some(cache) = storage::load_files_index() {
            if cache.is_compatible(&self.config()) {
                *self
                    .state
                    .snapshot
                    .write()
                    .unwrap_or_else(|error| error.into_inner()) = Arc::new(cache);
            } else {
                eprintln!("mestlauch: ignoring stale file index cache");
            }
        }
        *self
            .state
            .recent
            .write()
            .unwrap_or_else(|error| error.into_inner()) = storage::load_files_recent();
        self.start_watcher();
        self.start_scan_with_cache(storage::files_index_path(), false);
    }

    pub fn refresh(&self) {
        if self.started() {
            self.sync_watcher_roots();
            self.start_scan_with_cache(storage::files_index_path(), true);
        }
    }

    /// `Index Files`: force a full scan through the single scan gate, starting
    /// the watcher if the index had not started yet.
    pub fn rescan(self: &Arc<Self>, settings: &Settings) {
        self.started.store(true, Ordering::SeqCst);
        self.sync_config(settings);
        self.start_watcher();
        self.sync_watcher_roots();
        self.start_scan_with_cache(storage::files_index_path(), true);
    }

    /// `Stop Indexing`: cancels any in-flight scan and pending debounced
    /// refresh while keeping the last good snapshot.
    pub fn cancel(&self) {
        if let Some(token) = self
            .active_cancel
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
        {
            token.store(true, Ordering::SeqCst);
        }
        if let Some(watcher) = self
            .watcher
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
        {
            watcher.cancel_pending();
        }
    }

    /// Handles one coalesced request from the watcher supervisor.
    fn apply_refresh(&self, _kind: RefreshKind) {
        if self.started() {
            self.sync_watcher_roots();
            self.start_scan_with_cache(storage::files_index_path(), true);
        }
    }

    fn start_watcher(self: &Arc<Self>) {
        let mut guard = self
            .watcher
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if guard.is_some() {
            return;
        }
        let backend = self
            .backend
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
            .unwrap_or_else(|| Box::new(watch::NotifyBackend));
        let roots = self.config().scopes;
        *guard = Some(watch::Watcher::start(
            backend,
            Arc::new(Arc::downgrade(self)),
            roots,
            self.debounce,
            self.reconnect_poll,
        ));
    }

    fn sync_watcher_roots(&self) {
        let roots = self.config().scopes;
        if let Some(watcher) = self
            .watcher
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
        {
            watcher.update_roots(roots);
        }
    }

    #[allow(dead_code)]
    pub fn load_cache_from(&self, path: &Path) -> bool {
        let Ok(file) = fs::File::open(path) else {
            return false;
        };
        if file
            .metadata()
            .map(|metadata| metadata.len() > MAX_CACHE_BYTES)
            .unwrap_or(true)
        {
            eprintln!(
                "mestlauch: ignoring oversized file index cache at {}",
                path.display()
            );
            return false;
        }
        let index: FileIndex = match serde_json::from_reader(BufReader::new(file)) {
            Ok(index) => index,
            Err(error) => {
                eprintln!(
                    "mestlauch: ignoring invalid file index cache at {}: {error}",
                    path.display()
                );
                return false;
            }
        };
        let config = self.config();
        if !index.is_compatible(&config) {
            eprintln!(
                "mestlauch: ignoring stale file index cache at {}",
                path.display()
            );
            return false;
        }
        *self
            .state
            .snapshot
            .write()
            .unwrap_or_else(|error| error.into_inner()) = Arc::new(index);
        self.state.revision.fetch_add(1, Ordering::SeqCst);
        true
    }

    #[allow(dead_code)]
    pub fn load_recent_from(&self, path: &Path) {
        *self
            .state
            .recent
            .write()
            .unwrap_or_else(|error| error.into_inner()) = RecentFiles::load(path);
    }

    /// Runs a full scan inline (used by tests and synchronous initialization).
    /// A `cache_path` of `None` skips persistence.
    #[allow(dead_code)]
    pub fn scan_sync(&self, settings: &Settings, cache_path: Option<&Path>) -> ScanResult {
        self.scan_sync_with_cancel(settings, cache_path, Arc::new(AtomicBool::new(false)))
    }

    #[allow(dead_code)]
    pub fn scan_sync_with_cancel(
        &self,
        settings: &Settings,
        cache_path: Option<&Path>,
        cancel: Arc<AtomicBool>,
    ) -> ScanResult {
        self.sync_config(settings);
        *self
            .active_cancel
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(cancel.clone());
        let _gate = self
            .state
            .gate
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let config = self.config();
        let result = scan::scan_scopes(&config, &cancel);
        if result.cancelled {
            return result;
        }
        let index = Arc::new(build_index(&config, &result));
        *self
            .state
            .snapshot
            .write()
            .unwrap_or_else(|error| error.into_inner()) = Arc::clone(&index);
        self.state.revision.fetch_add(1, Ordering::SeqCst);
        if let Some(path) = cache_path {
            if let Err(error) = storage::write_json_atomic_at(path, &*index) {
                eprintln!("mestlauch: failed to save file index cache: {error}");
            }
        }
        result
    }

    pub fn start_scan_with_cache(&self, cache_path: PathBuf, cancel_current: bool) {
        if cancel_current {
            self.cancel();
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *self
            .active_cancel
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(cancel.clone());
        let state = self.state.clone();
        let handle = std::thread::spawn(move || {
            run_scan(state, cancel, cache_path);
        });
        *self
            .worker
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(handle);
    }
}

fn build_index(config: &IndexConfig, result: &ScanResult) -> FileIndex {
    FileIndex {
        version: CACHE_VERSION,
        records: result.records.clone(),
        scopes: config.scopes.clone(),
        offline_scopes: result.offline_scopes.clone(),
        scanned_at: Some(now_secs()),
        include_hidden: config.include_hidden,
        ignore_patterns: config.ignore_patterns.clone(),
        truncated: result.truncated,
    }
}

fn run_scan(state: IndexState, cancel: Arc<AtomicBool>, cache_path: PathBuf) {
    let _gate = state.gate.lock().unwrap_or_else(|error| error.into_inner());
    if cancel.load(Ordering::SeqCst) {
        return;
    }
    let config = state
        .config
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    let result = match &state.read_dir {
        Some(read_dir) => {
            let read_dir = Arc::clone(read_dir);
            scan::scan_scopes_with(&config, &cancel, move |path, emit| read_dir(path, emit))
        }
        None => scan::scan_scopes(&config, &cancel),
    };
    if result.cancelled || cancel.load(Ordering::SeqCst) {
        return;
    }
    let index = Arc::new(FileIndex {
        version: CACHE_VERSION,
        records: result.records,
        scopes: config.scopes.clone(),
        offline_scopes: result.offline_scopes,
        scanned_at: Some(now_secs()),
        include_hidden: config.include_hidden,
        ignore_patterns: config.ignore_patterns.clone(),
        truncated: result.truncated,
    });
    *state
        .snapshot
        .write()
        .unwrap_or_else(|error| error.into_inner()) = Arc::clone(&index);
    state.revision.fetch_add(1, Ordering::SeqCst);
    if let Err(error) = storage::write_json_atomic_at(&cache_path, &*index) {
        eprintln!("mestlauch: failed to save file index cache: {error}");
    }
}

fn compare_record_path(record: &FileRecord, key: &str) -> std::cmp::Ordering {
    #[cfg(windows)]
    {
        record.key().cmp(key)
    }
    #[cfg(not(windows))]
    {
        record.path.to_string_lossy().as_ref().cmp(key)
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}
