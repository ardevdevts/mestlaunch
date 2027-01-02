use std::fs;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::TransactionBehavior;

use crate::core::path::path_key;
use crate::core::settings::Settings;
use crate::features::files::db::{self, DbMeta, FileDb, INSERT_RECORD_SQL};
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
    db: Arc<RwLock<Arc<FileDb>>>,
    meta: Arc<RwLock<Option<DbMeta>>>,
    records_len: Arc<AtomicUsize>,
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

struct ScanOutcome {
    offline_scopes: Vec<PathBuf>,
    records: usize,
    scanned_at: u64,
}

/// Owns the SQLite catalog, config, recent list, serialized scan worker, and
/// bounded scope watchers.
///
/// Searches read committed SQLite snapshots through their own connection, so a
/// long full crawl never blocks the UI or exposes a half-written index.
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
        let db = Arc::new(FileDb::ephemeral().expect("create temporary file index database"));
        Self {
            state: IndexState {
                db: Arc::new(RwLock::new(db)),
                meta: Arc::new(RwLock::new(None)),
                records_len: Arc::new(AtomicUsize::new(0)),
                config: Arc::new(RwLock::new(IndexConfig {
                    scopes: Vec::new(),
                    ignore_patterns: Vec::new(),
                    include_hidden: false,
                    ignore_code_files: false,
                    ignore_sdk_folders: false,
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

    /// Slow streaming fallback scans (used by async search tests).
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

    /// Override directory enumeration (used by cancellation and synthetic tests).
    #[allow(dead_code)]
    pub fn with_read_dir(mut self, read_dir: ReadDirFn) -> Self {
        self.state.read_dir = Some(read_dir);
        self
    }

    fn current_db(&self) -> Arc<FileDb> {
        self.state
            .state_db()
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    fn install_db(&self, db: Arc<FileDb>, meta: Option<DbMeta>, records: usize, bump_revision: bool) {
        let db_changed = {
            let mut slot = self
                .state
                .db
                .write()
                .unwrap_or_else(|error| error.into_inner());
            let changed = !Arc::ptr_eq(&slot, &db);
            *slot = db;
            changed
        };
        *self
            .state
            .meta
            .write()
            .unwrap_or_else(|error| error.into_inner()) = meta;
        self.state.records_len.store(records, Ordering::SeqCst);
        if bump_revision || db_changed {
            self.state.revision.fetch_add(1, Ordering::SeqCst);
        }
    }

    fn publish_scan_outcome(&self, outcome: ScanOutcome, config: &IndexConfig) {
        *self
            .state
            .meta
            .write()
            .unwrap_or_else(|error| error.into_inner()) = Some(DbMeta {
            scopes: config.scopes.clone(),
            offline_scopes: outcome.offline_scopes,
            scanned_at: Some(outcome.scanned_at),
            include_hidden: config.include_hidden,
            ignore_code_files: config.ignore_code_files,
            ignore_sdk_folders: config.ignore_sdk_folders,
            ignore_patterns: config.ignore_patterns.clone(),
        });
        self.state.records_len.store(outcome.records, Ordering::SeqCst);
        self.state.revision.fetch_add(1, Ordering::SeqCst);
    }

    pub fn started(&self) -> bool {
        self.started.load(Ordering::SeqCst)
    }

    /// Increments whenever a new index revision is committed, so the open Files
    /// view can re-filter in place even if a scan finishes between poll ticks.
    pub fn revision(&self) -> u64 {
        self.state.revision.load(Ordering::SeqCst)
    }

    /// Compatibility view of the whole catalog. Production paths never call
    /// this; readers use SQLite queries and bounded top-K searches instead.
    #[allow(dead_code)]
    pub fn snapshot_arc(&self) -> Arc<FileIndex> {
        Arc::new(self.snapshot())
    }

    /// Status for Settings → Files (PER-91) and the watcher.
    #[allow(dead_code)]
    pub fn status(&self) -> IndexStatus {
        let meta = self
            .state
            .meta
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let config = self.config();
        let mut offline = meta
            .as_ref()
            .map(|meta| meta.offline_scopes.clone())
            .unwrap_or_default();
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
            records: self.state.records_len.load(Ordering::SeqCst),
            truncated: false,
            offline_scopes: offline,
            scanned_at: meta.and_then(|meta| meta.scanned_at),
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
        let db = self.current_db();
        let config = self.config();
        let meta = self
            .state
            .meta
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        FileIndex {
            version: CACHE_VERSION,
            records: db.records_all(),
            scopes: config.scopes,
            offline_scopes: meta
                .as_ref()
                .map(|meta| meta.offline_scopes.clone())
                .unwrap_or_default(),
            scanned_at: meta.and_then(|meta| meta.scanned_at),
            include_hidden: config.include_hidden,
            ignore_code_files: config.ignore_code_files,
            ignore_sdk_folders: config.ignore_sdk_folders,
            ignore_patterns: config.ignore_patterns,
            truncated: false,
        }
    }

    pub fn search_output(&self) -> FileSearchOutput {
        self.search.output()
    }

    pub fn search_revision(&self) -> u64 {
        self.search.revision()
    }

    pub fn request_search(&self, query: &str, limit: usize) -> u64 {
        let db = self.current_db();
        let records = self.state.records_len.load(Ordering::SeqCst);
        self.search
            .request(db, records, self.revision(), query, limit)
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

    /// Finds records for a small list of paths (recent files) via SQLite.
    pub fn records_for_paths(&self, paths: &[std::path::PathBuf]) -> Vec<Option<FileRecord>> {
        self.current_db().records_for_paths(paths)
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

    /// Lazy start: opens the on-disk SQLite catalog, starts the bounded scope
    /// watchers, then scans in the background. A second call is a no-op.
    pub fn ensure_started(self: &Arc<Self>, settings: &Settings) {
        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }
        self.sync_config(settings);
        let config = self.config();
        // Unit tests construct many services in one shared profile; keep each
        // service on its own temporary SQLite catalog so parallel watcher tests
        // cannot race on the production database path. Production always opens
        // the persistent data-dir database below.
        if !cfg!(test) {
            let path = storage::files_index_path();
            let db = match FileDb::open(&path) {
                Ok(db) => db,
                Err(error) => {
                    eprintln!(
                        "mestlauch: failed to open file index database at {}: {error}; rebuilding",
                        path.display()
                    );
                    let _ = fs::remove_file(&path);
                    let _ = fs::remove_file(sidecar_path(&path, "-wal"));
                    let _ = fs::remove_file(sidecar_path(&path, "-shm"));
                    match FileDb::open(&path) {
                        Ok(db) => db,
                        Err(error) => {
                            eprintln!("mestlauch: could not rebuild file index database: {error}");
                            self.start_watcher();
                            self.start_scan_with_cache(path, false);
                            return;
                        }
                    }
                }
            };
            let meta = db.meta().filter(|meta| meta.compatible(&config));
            if meta.is_none() {
                if let Err(error) = db.clear() {
                    eprintln!("mestlauch: failed to clear stale file index: {error}");
                }
            }
            let count = if meta.is_some() { db.record_count() } else { 0 };
            self.install_db(Arc::new(db), meta, count, false);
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
    /// refresh while keeping the last committed catalog intact.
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

    /// Loads either a native SQLite catalog or a legacy JSON snapshot (tests
    /// and migration). Oversized legacy JSON is rejected before parsing.
    #[allow(dead_code)]
    pub fn load_cache_from(&self, path: &Path) -> bool {
        let Ok(mut file) = fs::File::open(path) else {
            return false;
        };
        let mut header = [0u8; 16];
        let Ok(read) = file.read(&mut header) else {
            return false;
        };
        if read == header.len() && &header == b"SQLite format 3\0" {
            drop(file);
            let Ok(db) = FileDb::open(path) else {
                return false;
            };
            let Some(meta) = db.meta() else {
                return false;
            };
            if !meta.compatible(&self.config()) {
                return false;
            }
            let count = db.record_count();
            self.install_db(Arc::new(db), Some(meta), count, true);
            return true;
        }
        drop(file);

        let oversized = fs::metadata(path)
            .map(|metadata| metadata.len() > MAX_CACHE_BYTES)
            .unwrap_or(true);
        if oversized {
            eprintln!(
                "mestlauch: ignoring oversized legacy file index cache at {}",
                path.display()
            );
            return false;
        }
        let Ok(file) = fs::File::open(path) else {
            return false;
        };
        let index: FileIndex = match serde_json::from_reader(BufReader::new(file)) {
            Ok(index) => index,
            Err(error) => {
                eprintln!(
                    "mestlauch: ignoring invalid legacy file index cache at {}: {error}",
                    path.display()
                );
                return false;
            }
        };
        if !index.is_compatible(&self.config()) {
            return false;
        }
        let Ok(db) = FileDb::ephemeral() else {
            return false;
        };
        if let Err(error) = db.import_legacy(&index) {
            eprintln!("mestlauch: failed to migrate legacy file index: {error}");
            return false;
        }
        let meta = DbMeta {
            scopes: index.scopes.clone(),
            offline_scopes: index.offline_scopes.clone(),
            scanned_at: index.scanned_at,
            include_hidden: index.include_hidden,
            ignore_code_files: index.ignore_code_files,
            ignore_sdk_folders: index.ignore_sdk_folders,
            ignore_patterns: index.ignore_patterns.clone(),
        };
        let count = index.records.len();
        self.install_db(Arc::new(db), Some(meta), count, true);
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
    /// A `cache_path` of `Some` retargets the database to that file; `None`
    /// keeps the service's current (temporary by default) catalog.
    #[allow(dead_code)]
    pub fn scan_sync(&self, settings: &Settings, cache_path: Option<&Path>) -> ScanResult {
        self.sync_config(settings);
        if let Some(path) = cache_path {
            let current = self.current_db();
            if current.path() != path {
                // An explicit cache path replaces any previous catalog there,
                // including a legacy JSON fixture written by `load_cache_from`.
                let _ = fs::remove_file(path);
                let _ = fs::remove_file(sidecar_path(path, "-wal"));
                let _ = fs::remove_file(sidecar_path(path, "-shm"));
                match FileDb::open(path) {
                    Ok(db) => {
                        let config = self.config();
                        let meta = db.meta().filter(|meta| meta.compatible(&config));
                        let count = if meta.is_some() { db.record_count() } else { 0 };
                        self.install_db(Arc::new(db), meta, count, false);
                    }
                    Err(error) => {
                        eprintln!(
                            "mestlauch: failed to open file index at {}: {error}",
                            path.display()
                        );
                        return ScanResult::default();
                    }
                }
            }
        }
        self.scan_sync_with_cancel(settings, None, Arc::new(AtomicBool::new(false)))
    }

    #[allow(dead_code)]
    pub fn scan_sync_with_cancel(
        &self,
        settings: &Settings,
        _cache_path: Option<&Path>,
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
        let db = self.current_db();
        match run_scan_transaction(&db, &config, &cancel, self.state.read_dir.as_ref()) {
            Ok(Some(outcome)) => {
                let offline = outcome.offline_scopes.clone();
                self.publish_scan_outcome(outcome, &config);
                ScanResult {
                    records: Vec::new(),
                    offline_scopes: offline,
                    cancelled: false,
                    truncated: false,
                }
            }
            Ok(None) => ScanResult {
                cancelled: true,
                ..ScanResult::default()
            },
            Err(error) => {
                eprintln!("mestlauch: file index scan failed: {error}");
                ScanResult::default()
            }
        }
    }

    pub fn start_scan_with_cache(&self, _cache_path: PathBuf, cancel_current: bool) {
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
            run_scan(state, cancel);
        });
        *self
            .worker
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(handle);
    }
}

impl IndexState {
    fn state_db(&self) -> &Arc<RwLock<Arc<FileDb>>> {
        &self.db
    }
}

/// Streams one crawl into a single SQLite transaction. Readers keep the last
/// committed catalog until commit; cancellation or error rolls the whole crawl
/// back so a partial scan can never replace good results.
fn run_scan_transaction(
    db: &FileDb,
    config: &IndexConfig,
    cancel: &AtomicBool,
    read_dir: Option<&ReadDirFn>,
) -> Result<Option<ScanOutcome>, String> {
    db.with_writer(|conn| {
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|error| error.to_string())?;
        tx.execute("DELETE FROM files", [])
            .map_err(|error| error.to_string())?;
        let mut stmt = tx
            .prepare(INSERT_RECORD_SQL)
            .map_err(|error| error.to_string())?;
        let injected = read_dir.cloned();
        let crawl = scan::crawl_scopes_with(
            config,
            cancel,
            move |path, emit| match injected.as_ref() {
                Some(read_dir) => read_dir(path, emit),
                None => scan::read_dir_items(path, emit),
            },
            |record| {
                db::insert_record_stmt(&mut stmt, &record).map_err(|error| error.to_string())
            },
        );
        let crawl = match crawl {
            Ok(outcome) => outcome,
            Err(error) => return Err(error),
        };
        if crawl.cancelled || cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }
        drop(stmt);
        let count: i64 = tx
            .query_row("SELECT COUNT(*) FROM files", [], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        let scanned_at = now_secs();
        db::write_meta_values(
            &tx,
            &config.scopes,
            &crawl.offline_scopes,
            config.include_hidden,
            config.ignore_code_files,
            config.ignore_sdk_folders,
            &config.ignore_patterns,
            Some(scanned_at),
        )
        .map_err(|error| error.to_string())?;
        tx.commit().map_err(|error| error.to_string())?;
        Ok(Some(ScanOutcome {
            offline_scopes: crawl.offline_scopes,
            records: count.max(0) as usize,
            scanned_at,
        }))
    })
}

fn run_scan(state: IndexState, cancel: Arc<AtomicBool>) {
    let _gate = state.gate.lock().unwrap_or_else(|error| error.into_inner());
    if cancel.load(Ordering::SeqCst) {
        return;
    }
    let config = state
        .config
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    let db = state
        .db
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    let result = run_scan_transaction(&db, &config, &cancel, state.read_dir.as_ref());
    if cancel.load(Ordering::SeqCst) {
        return;
    }
    match result {
        Ok(Some(outcome)) => {
            *state.meta.write().unwrap_or_else(|error| error.into_inner()) = Some(DbMeta {
                scopes: config.scopes.clone(),
                offline_scopes: outcome.offline_scopes,
                scanned_at: Some(outcome.scanned_at),
                include_hidden: config.include_hidden,
                ignore_code_files: config.ignore_code_files,
                ignore_sdk_folders: config.ignore_sdk_folders,
                ignore_patterns: config.ignore_patterns.clone(),
            });
            state.records_len.store(outcome.records, Ordering::SeqCst);
            state.revision.fetch_add(1, Ordering::SeqCst);
        }
        Ok(None) => {}
        Err(error) => eprintln!("mestlauch: file index scan failed: {error}"),
    }
}

fn sidecar_path(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}
