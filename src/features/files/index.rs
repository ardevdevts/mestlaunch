use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::settings::Settings;
use crate::features::files::model::{CACHE_VERSION, FileIndex, IndexConfig};
use crate::features::files::recent::RecentFiles;
use crate::features::files::scan::{self, ScanResult};
use crate::storage;

#[derive(Clone)]
struct IndexState {
    snapshot: Arc<RwLock<FileIndex>>,
    config: Arc<RwLock<IndexConfig>>,
    recent: Arc<RwLock<RecentFiles>>,
    gate: Arc<Mutex<()>>,
}

/// Owns the atomic snapshot, config, recent list, and serialized scan worker.
///
/// Readers clone the snapshot under a short read lock and never wait on a scan.
/// Scans are cooperative and swap the snapshot only on completion; cancelling
/// one keeps the last good snapshot intact.
pub struct FileIndexService {
    state: IndexState,
    started: AtomicBool,
    active_cancel: Mutex<Option<Arc<AtomicBool>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for FileIndexService {
    fn default() -> Self {
        Self::new()
    }
}

impl FileIndexService {
    pub fn new() -> Self {
        Self {
            state: IndexState {
                snapshot: Arc::new(RwLock::new(FileIndex::default())),
                config: Arc::new(RwLock::new(IndexConfig {
                    scopes: Vec::new(),
                    ignore_patterns: Vec::new(),
                    include_hidden: false,
                })),
                recent: Arc::new(RwLock::new(RecentFiles::default())),
                gate: Arc::new(Mutex::new(())),
            },
            started: AtomicBool::new(false),
            active_cancel: Mutex::new(None),
            worker: Mutex::new(None),
        }
    }

    pub fn started(&self) -> bool {
        self.started.load(Ordering::SeqCst)
    }

    /// Status for Settings → Files (PER-91) and the watcher (PER-90).
    #[allow(dead_code)]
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

    pub fn snapshot(&self) -> FileIndex {
        self.state
            .snapshot
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    /// Empty-query rows in the Files view (PER-86) and tests.
    #[allow(dead_code)]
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

    /// Lazy start: loads the warm cache and recent list, then scans in the
    /// background. A second call is a cheap no-op.
    pub fn ensure_started(&self, settings: &Settings) {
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
                    .unwrap_or_else(|error| error.into_inner()) = cache;
            } else {
                eprintln!("mestlauch: ignoring stale file index cache");
            }
        }
        *self
            .state
            .recent
            .write()
            .unwrap_or_else(|error| error.into_inner()) = storage::load_files_recent();
        self.start_scan_with_cache(storage::files_index_path(), false);
    }

    pub fn refresh(&self) {
        if self.started() {
            self.start_scan_with_cache(storage::files_index_path(), true);
        }
    }

    pub fn rescan(&self, settings: &Settings) {
        self.started.store(true, Ordering::SeqCst);
        self.sync_config(settings);
        self.start_scan_with_cache(storage::files_index_path(), true);
    }

    /// Cancels any in-flight scan while keeping the last good snapshot.
    pub fn cancel(&self) {
        if let Some(token) = self
            .active_cancel
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
        {
            token.store(true, Ordering::SeqCst);
        }
    }

    #[allow(dead_code)]
    pub fn load_cache_from(&self, path: &Path) -> bool {
        let Ok(contents) = std::fs::read_to_string(path) else {
            return false;
        };
        let index: FileIndex = match serde_json::from_str(&contents) {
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
            .unwrap_or_else(|error| error.into_inner()) = index;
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
        let index = build_index(&config, &result);
        *self
            .state
            .snapshot
            .write()
            .unwrap_or_else(|error| error.into_inner()) = index.clone();
        if let Some(path) = cache_path {
            if let Err(error) = storage::write_json_atomic_at(path, &index) {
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
    let result = scan::scan_scopes(&config, &cancel);
    if result.cancelled || cancel.load(Ordering::SeqCst) {
        return;
    }
    let index = build_index(&config, &result);
    *state
        .snapshot
        .write()
        .unwrap_or_else(|error| error.into_inner()) = index.clone();
    if let Err(error) = storage::write_json_atomic_at(&cache_path, &index) {
        eprintln!("mestlauch: failed to save file index cache: {error}");
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}
