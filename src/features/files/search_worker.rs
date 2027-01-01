use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::features::files::model::{FileIndex, FileRecord};
use crate::features::files::search::SearchRun;

/// Small snapshots finish within a few microseconds; keeping this path inline
/// avoids thread round-trips for tests and tiny indexes. Larger indexes always
/// search on the background worker.
const SYNC_SEARCH_THRESHOLD: usize = 512;
const SEARCH_CHUNK: usize = 1024;
const PUBLISH_INTERVAL: Duration = Duration::from_millis(16);

#[derive(Clone, Debug)]
pub struct FileSearchOutput {
    pub generation: u64,
    pub query: String,
    pub limit: usize,
    pub index_revision: u64,
    pub records: Arc<Vec<FileRecord>>,
    pub complete: bool,
}

impl Default for FileSearchOutput {
    fn default() -> Self {
        Self {
            generation: 0,
            query: String::new(),
            limit: 0,
            index_revision: 0,
            records: Arc::new(Vec::new()),
            complete: true,
        }
    }
}

#[derive(Clone)]
struct SearchMeta {
    generation: u64,
    query: String,
    limit: usize,
    index_revision: u64,
}

struct SearchRequest {
    meta: SearchMeta,
    snapshot: Arc<FileIndex>,
}

struct JobState {
    pending: Option<SearchRequest>,
    current: Option<SearchMeta>,
}

struct OutputState {
    output: FileSearchOutput,
    revision: u64,
}

struct Shared {
    generation: AtomicU64,
    stop: AtomicBool,
    job: Mutex<JobState>,
    ready: Condvar,
    output: RwLock<OutputState>,
    wake: RwLock<Option<Arc<dyn Fn() + Send + Sync>>>,
    pace: Duration,
}

pub struct SearchEngine {
    shared: Arc<Shared>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchEngine {
    pub fn new() -> Self {
        Self::with_pace(Duration::ZERO)
    }

    pub fn with_pace(pace: Duration) -> Self {
        Self {
            shared: Arc::new(Shared {
                generation: AtomicU64::new(0),
                stop: AtomicBool::new(false),
                job: Mutex::new(JobState {
                    pending: None,
                    current: None,
                }),
                ready: Condvar::new(),
                output: RwLock::new(OutputState {
                    output: FileSearchOutput::default(),
                    revision: 0,
                }),
                wake: RwLock::new(None),
                pace,
            }),
            worker: Mutex::new(None),
        }
    }

    pub fn set_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        *self
            .shared
            .wake
            .write()
            .unwrap_or_else(|error| error.into_inner()) = Some(wake);
    }

    pub fn request(
        &self,
        snapshot: Arc<FileIndex>,
        index_revision: u64,
        query: &str,
        limit: usize,
    ) -> u64 {
        let query = query.trim().to_string();
        if query.is_empty() || limit == 0 {
            self.cancel();
            return self.shared.generation.load(Ordering::SeqCst);
        }

        let mut job = self
            .shared
            .job
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(current) = &job.current {
            if current.query == query
                && current.limit >= limit
                && current.index_revision == index_revision
            {
                return current.generation;
            }
        }

        let generation = self.shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let small_snapshot = snapshot.records.len() <= SYNC_SEARCH_THRESHOLD;
        let meta = SearchMeta {
            generation,
            query,
            limit,
            index_revision,
        };
        let request = SearchRequest {
            meta: meta.clone(),
            snapshot,
        };

        if small_snapshot {
            job.current = Some(meta);
            job.pending = None;
            drop(job);
            let records = run_search(&request.snapshot.records, &request.meta.query, request.meta.limit);
            publish(&self.shared, &request.meta, records, true);
            return generation;
        }

        job.current = Some(meta);
        job.pending = Some(request);
        drop(job);
        if let Err(error) = self.ensure_worker() {
            eprintln!("mestlauch: failed to start file search worker: {error}");
            let mut job = self
                .shared
                .job
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            job.pending = None;
            job.current = None;
            drop(job);
            let mut output = self
                .shared
                .output
                .write()
                .unwrap_or_else(|error| error.into_inner());
            output.revision = output.revision.wrapping_add(1);
            output.output = FileSearchOutput {
                generation,
                query: String::new(),
                limit,
                index_revision,
                records: Arc::new(Vec::new()),
                complete: true,
            };
            return generation;
        }
        self.shared.ready.notify_one();
        generation
    }

    pub fn cancel(&self) {
        let mut job = self
            .shared
            .job
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if job.current.is_none() && job.pending.is_none() {
            return;
        }
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        job.current = None;
        job.pending = None;
        drop(job);
        self.shared.ready.notify_all();
    }

    pub fn output(&self) -> FileSearchOutput {
        self.shared
            .output
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .output
            .clone()
    }

    pub fn revision(&self) -> u64 {
        self.shared
            .output
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .revision
    }

    pub fn is_searching(&self) -> bool {
        let job = self
            .shared
            .job
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let Some(current) = &job.current else {
            return false;
        };
        let output = self
            .shared
            .output
            .read()
            .unwrap_or_else(|error| error.into_inner());
        output.output.generation < current.generation
            || (output.output.generation == current.generation && !output.output.complete)
    }

    fn ensure_worker(&self) -> std::io::Result<()> {
        let mut worker = self
            .worker
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if worker.as_ref().is_some_and(|handle| !handle.is_finished()) {
            return Ok(());
        }
        let shared = Arc::clone(&self.shared);
        let handle = thread::Builder::new()
            .name("mestlauch-files-search".into())
            .spawn(move || worker_loop(shared))?;
        *worker = Some(handle);
        Ok(())
    }
}

impl Drop for SearchEngine {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.generation.fetch_add(1, Ordering::SeqCst);
        let mut job = self
            .shared
            .job
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        job.current = None;
        job.pending = None;
        drop(job);
        self.shared.ready.notify_all();
        if let Some(handle) = self
            .worker
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
        {
            let _ = handle.join();
        }
    }
}

fn worker_loop(shared: Arc<Shared>) {
    loop {
        let request = {
            let mut job = shared
                .job
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            loop {
                if shared.stop.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(request) = job.pending.take() {
                    break request;
                }
                job = shared
                    .ready
                    .wait(job)
                    .unwrap_or_else(|error| error.into_inner());
            }
        };
        execute_request(&shared, request);
    }
}

fn execute_request(shared: &Arc<Shared>, request: SearchRequest) {
    let current = || {
        shared.generation.load(Ordering::SeqCst) == request.meta.generation
            && !shared.stop.load(Ordering::SeqCst)
    };
    if !current() {
        return;
    }
    let Some(mut run) = SearchRun::new(
        &request.snapshot.records,
        &request.meta.query,
        request.meta.limit,
    ) else {
        publish(shared, &request.meta, Arc::new(Vec::new()), true);
        return;
    };

    let mut published_any = false;
    let mut last_publish = Instant::now();
    while !run.is_finished() {
        if !current() {
            return;
        }
        let changed = run.advance(SEARCH_CHUNK);
        if !current() {
            return;
        }
        if run.is_finished() {
            break;
        }
        if changed && (!published_any || last_publish.elapsed() >= PUBLISH_INTERVAL) {
            let records = run.results_arc();
            if !current() {
                return;
            }
            publish(shared, &request.meta, records, false);
            published_any = true;
            last_publish = Instant::now();
        }
        if !shared.pace.is_zero() && !run.is_finished() {
            thread::sleep(shared.pace);
        }
    }
    if !current() {
        return;
    }
    let records = run.results_arc();
    publish(shared, &request.meta, records, true);
}

fn run_search(
    records: &[FileRecord],
    query: &str,
    limit: usize,
) -> Arc<Vec<FileRecord>> {
    let Some(mut run) = SearchRun::new(records, query, limit) else {
        return Arc::new(Vec::new());
    };
    while !run.is_finished() {
        run.advance(usize::MAX);
    }
    run.results_arc()
}

fn publish(
    shared: &Arc<Shared>,
    meta: &SearchMeta,
    records: Arc<Vec<FileRecord>>,
    complete: bool,
) {
    if shared.generation.load(Ordering::SeqCst) != meta.generation
        || shared.stop.load(Ordering::SeqCst)
    {
        return;
    }
    {
        let mut output = shared
            .output
            .write()
            .unwrap_or_else(|error| error.into_inner());
        if output.output.generation > meta.generation {
            return;
        }
        output.revision = output.revision.wrapping_add(1);
        output.output = FileSearchOutput {
            generation: meta.generation,
            query: meta.query.clone(),
            limit: meta.limit,
            index_revision: meta.index_revision,
            records,
            complete,
        };
    }
    if shared.stop.load(Ordering::SeqCst) {
        return;
    }
    let wake = shared
        .wake
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .clone();
    if let Some(wake) = wake {
        wake();
    }
}
