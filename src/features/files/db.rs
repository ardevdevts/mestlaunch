//! Disk-backed file index modelled after Vicinae's Linux file indexer.
//!
//! The catalog lives in SQLite (WAL mode) instead of a resident `Vec<FileRecord>`.
//! A full crawl writes into one transaction so readers keep the previous
//! snapshot until the scan commits, and no record-count or byte-budget cap
//! truncates the crawl. Full paths, names, stems, parents, and an acronym
//! skeleton are indexed with FTS5's trigram tokenizer for fuzzy substring
//! candidate retrieval; results are then reranked with Mestlauch's existing
//! match tiers.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};

use crate::core::fuzzy::normalize;
use crate::core::path::{glob_path, path_key};
use crate::features::files::model::{FileIndex, FileRecord, IndexConfig};
use crate::features::files::search::StoredQuery;

const DB_SCHEMA_VERSION: i64 = 3;
/// Query-time candidate ceiling, matching Vicinae's file-indexer candidate pool.
/// This bounds one query's working set, never the number of indexed files.
const SEARCH_CANDIDATE_LIMIT: usize = 10_000;

static DB_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub(crate) const INSERT_RECORD_SQL: &str = "\
INSERT INTO files (path, path_key, is_dir, size_bytes, created, modified, removable, \
                   name_norm, stem_norm, parent_norm, skeleton) \
VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) \
ON CONFLICT(path_key) DO NOTHING";

const SELECT_STORED_COLUMNS: &str = "\
f.path, f.is_dir, f.size_bytes, f.created, f.modified, f.removable, \
f.name_norm, f.stem_norm, f.parent_norm";

#[derive(Clone, Debug)]
pub(crate) struct DbMeta {
    pub scopes: Vec<PathBuf>,
    pub offline_scopes: Vec<PathBuf>,
    pub scanned_at: Option<u64>,
    pub include_hidden: bool,
    pub ignore_code_files: bool,
    pub ignore_sdk_folders: bool,
    pub ignore_patterns: Vec<String>,
}

impl DbMeta {
    pub fn compatible(&self, config: &IndexConfig) -> bool {
        self.include_hidden == config.include_hidden
            && self.ignore_code_files == config.ignore_code_files
            && self.ignore_sdk_folders == config.ignore_sdk_folders
            && self.ignore_patterns == config.ignore_patterns
            && self.scopes.len() == config.scopes.len()
            && self
                .scopes
                .iter()
                .zip(&config.scopes)
                .all(|(cached, wanted)| path_key(cached) == path_key(wanted))
    }
}

struct StoredRow {
    record: FileRecord,
    name_norm: String,
    stem_norm: String,
    parent_norm: String,
}

/// A SQLite file with one serialized writer connection. Readers open their own
/// connection so WAL snapshots let searches continue against the last committed
/// index while a full crawl is in flight.
pub(crate) struct FileDb {
    path: PathBuf,
    ephemeral: bool,
    write: Mutex<Option<Connection>>,
}

impl FileDb {
    pub fn ephemeral() -> Result<Self, String> {
        let path = std::env::temp_dir().join(format!(
            "mestlauch-files-{}-{}.sqlite3",
            std::process::id(),
            DB_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        Self::open_inner(path, true)
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        Self::open_inner(path.to_path_buf(), false)
    }

    fn open_inner(path: PathBuf, ephemeral: bool) -> Result<Self, String> {
        let conn = Connection::open(&path).map_err(|error| error.to_string())?;
        init_connection(&conn).map_err(|error| error.to_string())?;
        Ok(Self {
            path,
            ephemeral,
            write: Mutex::new(Some(conn)),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn writer(&self) -> MutexGuard<'_, Option<Connection>> {
        self.write.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn with_writer<T>(
        &self,
        f: impl FnOnce(&mut Connection) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut guard = self.writer();
        let conn = guard.as_mut().ok_or_else(|| "file index is closed".to_string())?;
        f(conn)
    }

    pub fn reader(&self) -> Result<Connection, String> {
        let conn = Connection::open(&self.path).map_err(|error| error.to_string())?;
        conn.busy_timeout(Duration::from_secs(5))
            .map_err(|error| error.to_string())?;
        Ok(conn)
    }

    pub fn meta(&self) -> Option<DbMeta> {
        let conn = self.reader().ok()?;
        let raw = conn
            .query_row(
                "SELECT scopes, offline_scopes, include_hidden, ignore_code_files, \
                        ignore_sdk_folders, ignore_patterns, scanned_at \
                 FROM index_meta WHERE id = 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, i64>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, Option<i64>>(6)?,
                    ))
                },
            )
            .optional()
            .ok()??;
        Some(DbMeta {
            scopes: serde_json::from_str(&raw.0).unwrap_or_default(),
            offline_scopes: serde_json::from_str(&raw.1).unwrap_or_default(),
            include_hidden: raw.2 != 0,
            ignore_code_files: raw.3 != 0,
            ignore_sdk_folders: raw.4 != 0,
            ignore_patterns: serde_json::from_str(&raw.5).unwrap_or_default(),
            scanned_at: raw.6.map(|value| value.max(0) as u64),
        })
    }

    pub fn record_count(&self) -> usize {
        let Ok(conn) = self.reader() else {
            return 0;
        };
        conn.query_row("SELECT COUNT(*) FROM files", [], |row| {
            row.get::<_, i64>(0)
        })
        .map(|count| count.max(0) as usize)
        .unwrap_or(0)
    }

    /// Drops an incompatible or cancelled catalog atomically.
    pub fn clear(&self) -> Result<(), String> {
        self.with_writer(|conn| {
            conn.execute_batch("DELETE FROM files; DELETE FROM index_meta;")
                .map_err(|error| error.to_string())
        })
    }

    pub fn records_all(&self) -> Vec<FileRecord> {
        let Ok(conn) = self.reader() else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT path, is_dir, size_bytes, created, modified, removable \
             FROM files ORDER BY path_key",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map([], row_to_record);
        let Ok(rows) = rows else {
            return Vec::new();
        };
        rows.filter_map(Result::ok).collect()
    }

    pub fn records_for_paths(&self, paths: &[PathBuf]) -> Vec<Option<FileRecord>> {
        let Ok(conn) = self.reader() else {
            return vec![None; paths.len()];
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT path, is_dir, size_bytes, created, modified, removable \
             FROM files WHERE path_key = ?1",
        ) else {
            return vec![None; paths.len()];
        };
        paths
            .iter()
            .map(|path| {
                stmt.query_row(params![path_key(path)], row_to_record)
                    .optional()
                    .ok()
                    .flatten()
            })
            .collect()
    }

    pub fn import_legacy(&self, index: &FileIndex) -> Result<(), String> {
        self.with_writer(|conn| {
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|error| error.to_string())?;
            tx.execute("DELETE FROM files", [])
                .map_err(|error| error.to_string())?;
            {
                let mut stmt = tx
                    .prepare(INSERT_RECORD_SQL)
                    .map_err(|error| error.to_string())?;
                for record in &index.records {
                    insert_record_stmt(&mut stmt, record).map_err(|error| error.to_string())?;
                }
            }
            write_meta_values(
                &tx,
                &index.scopes,
                &index.offline_scopes,
                index.include_hidden,
                index.ignore_code_files,
                index.ignore_sdk_folders,
                &index.ignore_patterns,
                index.scanned_at,
            )
            .map_err(|error| error.to_string())?;
            tx.commit().map_err(|error| error.to_string())
        })
    }

    /// Vicinae-style candidate retrieval: FTS5 trigram lookup over full-path
    /// tokens for terms of at least three characters, then exact Mestlauch tier
    /// reranking. Short or abbreviation queries that miss the candidate pool
    /// fall back to a bounded-memory streaming scan of the SQLite rows.
    pub fn search(
        &self,
        query: &str,
        limit: usize,
        current: &dyn Fn() -> bool,
        pace: Duration,
    ) -> Vec<FileRecord> {
        if query.trim().is_empty() || limit == 0 || !current() {
            return Vec::new();
        }
        let normalized = normalize(query);
        let terms: Vec<&str> = normalized.split_whitespace().collect();
        if terms.is_empty() {
            return Vec::new();
        }
        let Ok(conn) = self.reader() else {
            return Vec::new();
        };

        if terms.iter().all(|term| term.chars().count() >= 3) {
            let expr = terms
                .iter()
                .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
                .collect::<Vec<_>>()
                .join(" ");
            let sql = format!(
                "SELECT {SELECT_STORED_COLUMNS} FROM files_fts \
                 JOIN files f ON f.id = files_fts.rowid \
                 WHERE files_fts MATCH ?1 \
                 ORDER BY bm25(files_fts) \
                 LIMIT ?2"
            );
            if let Ok(mut stmt) = conn.prepare(&sql) {
                if let Ok(mut rows) = stmt.query(params![expr, SEARCH_CANDIDATE_LIMIT as i64]) {
                    let mut top = StoredQuery::new(query, limit);
                    loop {
                        if !current() {
                            return Vec::new();
                        }
                        let row = match rows.next() {
                            Ok(Some(row)) => row,
                            _ => break,
                        };
                        let Ok(stored) = row_to_stored(row) else {
                            continue;
                        };
                        if let Some(top) = top.as_mut() {
                            let StoredRow {
                                record,
                                name_norm,
                                stem_norm,
                                parent_norm,
                            } = stored;
                            top.push(record, &name_norm, &stem_norm, &parent_norm);
                        }
                    }
                    if let Some(top) = top {
                        if !top.is_empty() {
                            return top.results();
                        }
                    }
                }
            }
        }

        // Streaming fallback: memory stays O(limit), never O(index).
        let sql = format!("SELECT {SELECT_STORED_COLUMNS} FROM files f");
        let Ok(mut stmt) = conn.prepare(&sql) else {
            return Vec::new();
        };
        let Ok(mut rows) = stmt.query([]) else {
            return Vec::new();
        };
        let mut top = StoredQuery::new(query, limit);
        let mut seen = 0usize;
        loop {
            if !current() {
                return Vec::new();
            }
            let row = match rows.next() {
                Ok(Some(row)) => row,
                _ => break,
            };
            let Ok(stored) = row_to_stored(row) else {
                continue;
            };
            if let Some(top) = top.as_mut() {
                let StoredRow {
                    record,
                    name_norm,
                    stem_norm,
                    parent_norm,
                } = stored;
                top.push(record, &name_norm, &stem_norm, &parent_norm);
            }
            seen += 1;
            if seen % 1024 == 0 && !pace.is_zero() {
                thread::sleep(pace);
            }
        }
        top.map(StoredQuery::results).unwrap_or_default()
    }
}

impl Drop for FileDb {
    fn drop(&mut self) {
        if let Some(conn) = self
            .write
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
        {
            drop(conn);
        }
        if self.ephemeral {
            let _ = fs::remove_file(&self.path);
            let _ = fs::remove_file(sidecar(&self.path, "-wal"));
            let _ = fs::remove_file(sidecar(&self.path, "-shm"));
        }
    }
}

fn sidecar(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

fn init_connection(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;",
    )?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version != DB_SCHEMA_VERSION {
        conn.execute_batch(
            "DROP TRIGGER IF EXISTS files_ai;
             DROP TRIGGER IF EXISTS files_ad;
             DROP TRIGGER IF EXISTS files_au;
             DROP TABLE IF EXISTS files_fts;
             DROP TABLE IF EXISTS files;
             DROP TABLE IF EXISTS index_meta;
             CREATE TABLE index_meta (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 scopes TEXT NOT NULL,
                 offline_scopes TEXT NOT NULL,
                 include_hidden INTEGER NOT NULL,
                 ignore_code_files INTEGER NOT NULL DEFAULT 0,
                 ignore_sdk_folders INTEGER NOT NULL DEFAULT 0,
                 ignore_patterns TEXT NOT NULL,
                 scanned_at INTEGER
             );
             CREATE TABLE files (
                 id INTEGER PRIMARY KEY,
                 path TEXT NOT NULL,
                 path_key TEXT NOT NULL UNIQUE,
                 is_dir INTEGER NOT NULL,
                 size_bytes INTEGER,
                 created INTEGER,
                 modified INTEGER,
                 removable INTEGER NOT NULL,
                 name_norm TEXT NOT NULL,
                 stem_norm TEXT NOT NULL,
                 parent_norm TEXT NOT NULL,
                 skeleton TEXT NOT NULL
             );
             CREATE INDEX files_parent_norm_idx ON files(parent_norm);
             CREATE VIRTUAL TABLE files_fts USING fts5(
                 name_norm,
                 stem_norm,
                 parent_norm,
                 skeleton,
                 content='files',
                 content_rowid='id',
                 tokenize='trigram remove_diacritics 2'
             );
             CREATE TRIGGER files_ai AFTER INSERT ON files BEGIN
                 INSERT INTO files_fts(rowid, name_norm, stem_norm, parent_norm, skeleton)
                 VALUES (new.id, new.name_norm, new.stem_norm, new.parent_norm, new.skeleton);
             END;
             CREATE TRIGGER files_ad AFTER DELETE ON files BEGIN
                 INSERT INTO files_fts(files_fts, rowid, name_norm, stem_norm, parent_norm, skeleton)
                 VALUES ('delete', old.id, old.name_norm, old.stem_norm, old.parent_norm, old.skeleton);
             END;
             CREATE TRIGGER files_au AFTER UPDATE ON files BEGIN
                 INSERT INTO files_fts(files_fts, rowid, name_norm, stem_norm, parent_norm, skeleton)
                 VALUES ('delete', old.id, old.name_norm, old.stem_norm, old.parent_norm, old.skeleton);
                 INSERT INTO files_fts(rowid, name_norm, stem_norm, parent_norm, skeleton)
                 VALUES (new.id, new.name_norm, new.stem_norm, new.parent_norm, new.skeleton);
             END;
             PRAGMA user_version = 3;",
        )?;
    }
    Ok(())
}

pub(crate) fn insert_record_stmt(
    stmt: &mut rusqlite::Statement<'_>,
    record: &FileRecord,
) -> rusqlite::Result<()> {
    let name = record.name();
    let stem = record.stem();
    let name_norm = normalize(&name);
    let stem_norm = normalize(&stem);
    let parent = glob_path(record.parent());
    let parent_norm = normalize(&parent);
    let skeleton = skeleton_for_path(&record.path);
    stmt.execute(params![
        record.path.to_string_lossy(),
        path_key(&record.path),
        if record.is_dir { 1i64 } else { 0i64 },
        record.size_bytes.map(|value| i64::try_from(value).unwrap_or(i64::MAX)),
        record.created.map(|value| i64::try_from(value).unwrap_or(i64::MAX)),
        record.modified.map(|value| i64::try_from(value).unwrap_or(i64::MAX)),
        if record.removable { 1i64 } else { 0i64 },
        name_norm,
        stem_norm,
        parent_norm,
        skeleton,
    ])?;
    Ok(())
}

pub(crate) fn write_meta_values(
    conn: &Connection,
    scopes: &[PathBuf],
    offline_scopes: &[PathBuf],
    include_hidden: bool,
    ignore_code_files: bool,
    ignore_sdk_folders: bool,
    ignore_patterns: &[String],
    scanned_at: Option<u64>,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO index_meta \
         (id, scopes, offline_scopes, include_hidden, ignore_code_files, ignore_sdk_folders, \
          ignore_patterns, scanned_at) \
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7) \
         ON CONFLICT(id) DO UPDATE SET \
           scopes = excluded.scopes, offline_scopes = excluded.offline_scopes, \
           include_hidden = excluded.include_hidden, \
           ignore_code_files = excluded.ignore_code_files, \
           ignore_sdk_folders = excluded.ignore_sdk_folders, \
           ignore_patterns = excluded.ignore_patterns, scanned_at = excluded.scanned_at",
        params![
            serde_json::to_string(scopes).unwrap_or_else(|_| "[]".to_string()),
            serde_json::to_string(offline_scopes).unwrap_or_else(|_| "[]".to_string()),
            if include_hidden { 1i64 } else { 0i64 },
            if ignore_code_files { 1i64 } else { 0i64 },
            if ignore_sdk_folders { 1i64 } else { 0i64 },
            serde_json::to_string(ignore_patterns).unwrap_or_else(|_| "[]".to_string()),
            scanned_at.map(|value| i64::try_from(value).unwrap_or(i64::MAX)),
        ],
    )?;
    Ok(())
}

fn row_to_record(row: &Row<'_>) -> rusqlite::Result<FileRecord> {
    let path: String = row.get(0)?;
    let is_dir: i64 = row.get(1)?;
    let size_bytes: Option<i64> = row.get(2)?;
    let created: Option<i64> = row.get(3)?;
    let modified: Option<i64> = row.get(4)?;
    let removable: i64 = row.get(5)?;
    Ok(FileRecord {
        path: PathBuf::from(path),
        is_dir: is_dir != 0,
        size_bytes: size_bytes.map(|value| value.max(0) as u64),
        created: created.map(|value| value.max(0) as u64),
        modified: modified.map(|value| value.max(0) as u64),
        removable: removable != 0,
    })
}

fn row_to_stored(row: &Row<'_>) -> rusqlite::Result<StoredRow> {
    Ok(StoredRow {
        record: row_to_record(row)?,
        name_norm: row.get(6)?,
        stem_norm: row.get(7)?,
        parent_norm: row.get(8)?,
    })
}

/// Acronym skeleton for Vicinae-style abbreviation matching. Word starts come
/// from separators and camel-case boundaries, so `VisualStudioCode` yields
/// `pvsc` within a path and `vsc` matches it through the trigram index.
fn skeleton_for_path(path: &Path) -> String {
    let text = glob_path(path);
    let mut out = String::new();
    let mut word_start = true;
    let mut previous_lower = false;
    for ch in text.chars() {
        if !ch.is_alphanumeric() {
            word_start = true;
            previous_lower = false;
            continue;
        }
        let is_upper = ch.is_uppercase();
        if word_start || (previous_lower && is_upper) {
            if let Some(lower) = ch.to_lowercase().next() {
                if lower.is_alphanumeric() {
                    out.push(lower);
                }
            }
        }
        word_start = false;
        previous_lower = ch.is_lowercase() || ch.is_numeric();
    }
    out
}
