use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::app::{AppCore, Effect};
use crate::core::path::glob_path;
use crate::core::settings::Settings;
use crate::core::{
    ActionCommand, ActionSpec, CommandView, Entry, EntryKind, EntryPayload, Feature, FeatureContext,
    Icon, SettingsTab,
};
use crate::features::files::index::FileIndexService;
use crate::features::files::model::{CACHE_VERSION, FileIndex, FileRecord, MAX_CACHE_BYTES};
use crate::features::files::recent::RecentFiles;
use crate::features::files::scan::{self, DirItem, read_dir_items};
use crate::features::files::search::search_records;
use crate::features::files::watch::testing::{FakeBackend, RecordingSink};
use crate::features::files::watch::{RefreshKind, SignalKind, Watcher};
use crate::features::files::{FilesFeature, exclude_pattern_for};
use crate::core::CurrencyRates;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "mestlauch-files-{}-{}-{label}",
            std::process::id(),
            TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).expect("create temp fixture");
        Self { path }
    }

    fn write(&self, rel: &str, contents: &str) -> PathBuf {
        let path = self.path.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, contents).expect("write fixture");
        path
    }

    fn mkdir(&self, rel: &str) -> PathBuf {
        let path = self.path.join(rel);
        fs::create_dir_all(&path).expect("create dir");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn settings_with_scopes(scopes: &[PathBuf]) -> Settings {
    Settings {
        files_scopes: scopes.to_vec(),
        ..Settings::default()
    }
}

fn record(dir: &TempDir, rel: &str, is_dir: bool) -> FileRecord {
    let path = dir.path.join(rel);
    FileRecord::from_path(
        path,
        crate::platform::FileMeta {
            is_dir,
            size_bytes: if is_dir { None } else { Some(12) },
            created: None,
            modified: None,
        },
        false,
    )
}

#[test]
fn cold_scan_finds_nested_files_and_folders_in_deterministic_order() {
    let dir = TempDir::new("cold");
    dir.write("docs/report.pdf", "pdf");
    dir.write("docs/notes/todo.txt", "todo");
    dir.mkdir("pictures");

    let settings = settings_with_scopes(&[dir.path.clone()]);
    let service = FileIndexService::new();
    let result = service.scan_sync(&settings, None);
    assert!(!result.cancelled);
    let names: Vec<String> = service
        .snapshot()
        .records
        .iter()
        .map(|record| record.name().into_owned())
        .collect();
    assert_eq!(names, vec!["docs", "notes", "todo.txt", "report.pdf", "pictures"]);
    let keys: Vec<String> = service
        .snapshot()
        .records
        .iter()
        .map(FileRecord::key)
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted, "snapshot must be sorted by normalized path");
    assert!(result.offline_scopes.is_empty());
}

#[test]
fn unreadable_folder_is_skipped_without_aborting_scan() {
    let dir = TempDir::new("denied");
    dir.write("good.txt", "ok");
    dir.mkdir("denied/secret.txt");

    let settings = settings_with_scopes(&[dir.path.clone()]);
    let fake_read = |path: &Path, emit: &mut dyn FnMut(DirItem) -> bool| {
        if path.file_name().is_some_and(|name| name == "denied") {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        read_dir_items(path, emit)
    };
    let config = crate::features::files::model::IndexConfig::from_settings(&settings);
    let result = scan::scan_scopes_with(&config, &Arc::new(AtomicBool::new(false)), fake_read);
    let names: Vec<String> = result.records.iter().map(|r| r.name().into_owned()).collect();
    assert_eq!(names, vec!["denied", "good.txt"]);
}

#[test]
fn duplicate_scopes_are_deduplicated_after_sorting() {
    let dir = TempDir::new("duplicate-scope");
    dir.write("only.txt", "ok");
    let config = crate::features::files::model::IndexConfig {
        scopes: vec![dir.path.clone(), dir.path.clone()],
        ignore_patterns: Vec::new(),
        include_hidden: false,
        ignore_code_files: false,
        ignore_sdk_folders: false,
    };
    let result = scan::scan_scopes(&config, &AtomicBool::new(false));
    assert!(!result.cancelled);
    assert!(!result.truncated);
    assert_eq!(result.records.len(), 1);
    assert_eq!(result.records[0].name().as_ref(), "only.txt");
}

#[test]
fn scan_indexes_everything_past_the_old_memory_cap() {
    let dir = TempDir::new("cap");
    let root = dir.path.clone();
    let read_root = root.clone();
    // Larger than the old 65,536-record ceiling: the crawl must not truncate.
    let total = 65_600usize;
    let fake_read = move |path: &Path, emit: &mut dyn FnMut(DirItem) -> bool| {
        if path != read_root.as_path() {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        for index in 0..total {
            let name = format!("file-{index:06}.txt");
            if !emit(DirItem {
                path: read_root.join(&name),
                name,
                is_dir: false,
                is_symlink: false,
                hidden: false,
                placeholder: false,
                meta: Some(crate::platform::FileMeta {
                    is_dir: false,
                    size_bytes: Some(1),
                    created: None,
                    modified: None,
                }),
            }) {
                break;
            }
        }
        Ok(())
    };
    let config = crate::features::files::model::IndexConfig {
        scopes: vec![root],
        ignore_patterns: Vec::new(),
        include_hidden: false,
        ignore_code_files: false,
        ignore_sdk_folders: false,
    };
    let result = scan::scan_scopes_with(&config, &AtomicBool::new(false), fake_read);
    assert!(!result.cancelled);
    assert!(!result.truncated);
    assert_eq!(result.records.len(), total);
}

#[test]
fn streaming_directory_read_stops_when_consumer_stops() {
    let dir = TempDir::new("stream-stop");
    for index in 0..32 {
        dir.write(&format!("file-{index}.txt"), "ok");
    }
    let mut seen = 0usize;
    read_dir_items(&dir.path, &mut |_| {
        seen += 1;
        seen < 3
    })
    .expect("read directory");
    assert_eq!(seen, 3);
}

#[test]
fn oversized_cache_is_rejected_before_parsing() {
    let dir = TempDir::new("oversized-cache");
    let cache = dir.path.join("cache.json");
    let file = fs::File::create(&cache).expect("create oversized cache");
    file.set_len(MAX_CACHE_BYTES + 1).expect("size sparse cache");
    drop(file);
    let service = FileIndexService::new();
    assert!(!service.load_cache_from(&cache));
}

#[test]
fn hidden_noise_and_user_globs_are_excluded() {
    let dir = TempDir::new("ignore");
    dir.write("visible.txt", "ok");
    dir.write(".hidden-file", "hidden");
    dir.write("app.log", "log");
    dir.write("build/output.o", "obj");
    dir.write("node_modules/pkg/index.js", "js");
    dir.write("docs/private.txt", "secret");
    dir.write("docs/keep.txt", "keep");
    dir.write("scratch.tmp", "tmp");

    let mut settings = settings_with_scopes(&[dir.path.clone()]);
    settings.files_ignore_patterns = vec!["docs/private.txt".into(), "*.log".into()];
    let service = FileIndexService::new();
    service.scan_sync(&settings, None);
    let names: Vec<String> = service
        .snapshot()
        .records
        .iter()
        .map(|r| r.name().into_owned())
        .collect();
    assert_eq!(names, vec!["docs", "keep.txt", "visible.txt"]);

    settings.files_include_hidden = true;
    service.scan_sync(&settings, None);
    let names: Vec<String> = service
        .snapshot()
        .records
        .iter()
        .map(|r| r.name().into_owned())
        .collect();
    assert!(names.iter().any(|name| name == ".hidden-file"));
    assert!(!names.iter().any(|name| name == "app.log"));
    assert!(!names.iter().any(|name| name == "output.o"));
    assert!(!names.iter().any(|name| name == "index.js"));
    assert!(!names.iter().any(|name| name == "private.txt"));
    assert!(!names.iter().any(|name| name == "scratch.tmp"));
}

#[test]
fn ignore_code_files_option_skips_source_config_and_database_extensions() {
    let dir = TempDir::new("ignore-code");
    dir.write("keep.txt", "text");
    dir.write("photo.png", "image");
    dir.write("notes.md", "markdown");
    dir.write("main.ts", "ts");
    dir.write("app.JS", "js");
    dir.write("component.tsx", "tsx");
    dir.write("engine.cpp", "cpp");
    dir.write("header.hpp", "hpp");
    dir.write("server.py", "py");
    dir.write("package.json", "{}");
    dir.write("config.yaml", "key: value");
    dir.write("Cargo.lock", "lock");
    dir.write("cache.db", "db");
    dir.write("index.sqlite3", "sqlite");
    dir.write(".env", "SECRET=1");
    dir.mkdir("types.module.ts");

    let mut settings = settings_with_scopes(&[dir.path.clone()]);
    let service = FileIndexService::new();
    service.scan_sync(&settings, None);
    let names: Vec<String> = service
        .snapshot()
        .records
        .iter()
        .map(|record| record.name().into_owned())
        .collect();
    assert!(names.iter().any(|name| name == "main.ts"));
    assert!(names.iter().any(|name| name == "package.json"));
    assert!(names.iter().any(|name| name == "cache.db"));
    assert!(names.iter().any(|name| name == "types.module.ts"), "directories are not extension-filtered");

    settings.files_ignore_code_files = true;
    settings.files_include_hidden = true;
    service.scan_sync(&settings, None);
    let names: Vec<String> = service
        .snapshot()
        .records
        .iter()
        .map(|record| record.name().into_owned())
        .collect();
    for ignored in [
        "main.ts",
        "app.JS",
        "component.tsx",
        "engine.cpp",
        "header.hpp",
        "server.py",
        "package.json",
        "config.yaml",
        "Cargo.lock",
        "cache.db",
        "index.sqlite3",
        ".env",
    ] {
        assert!(!names.iter().any(|name| name == ignored), "{ignored} should be ignored");
    }
    for kept in ["keep.txt", "photo.png", "notes.md", "types.module.ts"] {
        assert!(names.iter().any(|name| name == kept), "{kept} should remain indexed");
    }
}

#[test]
fn ignore_sdk_folders_option_skips_toolkits_but_keeps_project_folders() {
    let dir = TempDir::new("ignore-sdks");
    // Installed toolkits and package caches.
    dir.write("Android/Sdk/platforms/android-36/icon.png", "png");
    dir.write("Desktop/SDK/flutter/bin/cache/tool.txt", "tool");
    dir.write("flutter/packages/foo/lib/a.dart", "dart");
    dir.write("Tools/jdk-21.0.2/bin/java.txt", "jdk");
    dir.write("Tools/java/lib/rt.txt", "runtime");
    dir.write("dart-sdk/bin/dart.txt", "dart-sdk");
    dir.write(".pub-cache/hosted/pkg.txt", "pub");
    dir.write("Dev/app/.gradle/caches/build.txt", "gradle");
    dir.write("node-v20.11.0-linux-x64/bin/node.txt", "node");
    dir.write("Projects/keep/readme.txt", "keep");
    // Real project folders that merely share a toolkit name must stay indexed.
    dir.write("Dev/app/android/app/src/main/MainActivity.txt", "android-project");
    dir.write("Dev/app/src/main/java/com/example/App.txt", "java-source");
    dir.write("Dev/app/lib/dart/util.txt", "dart-source");
    dir.write("Projects/android/notes.txt", "nested-project");

    let ignored = [
        "Android/Sdk/platforms/android-36/icon.png",
        "Desktop/SDK/flutter/bin/cache/tool.txt",
        "flutter/packages/foo/lib/a.dart",
        "Tools/jdk-21.0.2/bin/java.txt",
        "Tools/java/lib/rt.txt",
        "dart-sdk/bin/dart.txt",
        ".pub-cache/hosted/pkg.txt",
        "Dev/app/.gradle/caches/build.txt",
        "node-v20.11.0-linux-x64/bin/node.txt",
    ];
    let kept = [
        "Projects/keep/readme.txt",
        "Dev/app/android/app/src/main/MainActivity.txt",
        "Dev/app/src/main/java/com/example/App.txt",
        "Dev/app/lib/dart/util.txt",
        "Projects/android/notes.txt",
    ];
    let mut settings = settings_with_scopes(&[dir.path.clone()]);
    settings.files_include_hidden = true;
    let service = FileIndexService::new();
    service.scan_sync(&settings, None);
    let has = |rel: &str| {
        service
            .snapshot()
            .records
            .iter()
            .any(|record| record.path == dir.path.join(rel))
    };
    for rel in ignored.iter().chain(kept.iter()) {
        assert!(has(rel), "{rel} should be indexed while SDK filtering is off");
    }

    settings.files_ignore_sdk_folders = true;
    service.scan_sync(&settings, None);
    for rel in ignored {
        assert!(!has(rel), "{rel} should be skipped with SDK filtering on");
    }
    for rel in kept {
        assert!(has(rel), "{rel} is a project folder and must remain indexed");
    }
}

#[test]
fn symlinks_and_missing_scopes_are_handled_safely() {
    let dir = TempDir::new("symlink");
    dir.write("real.txt", "ok");
    dir.mkdir("sub");
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir.path.join("real.txt"), dir.path.join("sub/link.txt"))
        .expect("create symlink");
    #[cfg(windows)]
    std::os::windows::fs::symlink_file(dir.path.join("real.txt"), dir.path.join("sub/link.txt"))
        .expect("create symlink");

    let missing = dir.path.join("does-not-exist");
    let settings = settings_with_scopes(&[dir.path.clone(), missing.clone()]);
    let service = FileIndexService::new();
    let result = service.scan_sync(&settings, None);
    assert_eq!(result.offline_scopes, vec![missing]);
    let names: Vec<String> = service
        .snapshot()
        .records
        .iter()
        .map(|r| r.name().into_owned())
        .collect();
    assert!(names.iter().any(|name| name == "real.txt"));
    assert!(!names.iter().any(|name| name == "link.txt"));
}

#[test]
fn cache_tolerates_missing_corrupt_and_stale_files() {
    let dir = TempDir::new("cache-scope");
    let cache_dir = TempDir::new("cache-data");
    dir.write("alpha.txt", "ok");
    let cache = cache_dir.path.join("cache.json");
    let settings = settings_with_scopes(&[dir.path.clone()]);
    let service = FileIndexService::new();

    service.sync_config(&settings);
    assert!(!service.load_cache_from(&cache), "missing cache is ignored");
    assert!(service.snapshot().records.is_empty());

    fs::write(&cache, "{ not json").expect("write corrupt cache");
    assert!(!service.load_cache_from(&cache), "corrupt cache is ignored");

    let mut stale = FileIndex {
        version: CACHE_VERSION + 1,
        ..FileIndex::default()
    };
    stale.records.push(record(&dir, "alpha.txt", false));
    fs::write(&cache, serde_json::to_string(&stale).unwrap()).expect("write stale cache");
    assert!(!service.load_cache_from(&cache), "stale version is ignored");

    // A compatible cache paints immediately without scanning.
    let mut warm = FileIndex::default();
    warm.scopes = vec![dir.path.clone()];
    warm.records.push(record(&dir, "alpha.txt", false));
    fs::write(&cache, serde_json::to_string(&warm).unwrap()).expect("write warm cache");
    assert!(service.load_cache_from(&cache));
    assert_eq!(service.snapshot().records.len(), 1);

    // Changing crawl settings invalidates the warm cache.
    let mut changed = settings.clone();
    changed.files_include_hidden = true;
    service.sync_config(&changed);
    assert!(!service.load_cache_from(&cache), "changed settings stale cache");

    service.scan_sync(&changed, Some(&cache));
    let loaded = FileIndexService::new();
    loaded.sync_config(&changed);
    assert!(loaded.load_cache_from(&cache));
    assert_eq!(loaded.snapshot().records.len(), 1);
}

#[test]
fn cancellation_keeps_last_good_snapshot() {
    let dir = TempDir::new("cancel");
    dir.write("first.txt", "ok");
    let first_settings = settings_with_scopes(&[dir.path.clone()]);
    let service = FileIndexService::new();
    service.scan_sync(&first_settings, None);
    assert_eq!(service.snapshot().records.len(), 1);

    let cancelled = Arc::new(AtomicBool::new(true));
    let result = service.scan_sync_with_cancel(&first_settings, None, cancelled);
    assert!(result.cancelled);
    assert_eq!(service.snapshot().records[0].name().as_ref(), "first.txt");
}

#[test]
fn search_ranks_name_above_path_and_keeps_single_char_substring_only() {
    let dir = TempDir::new("search");
    let records = vec![
        record(&dir, "Documents/invoice.pdf", false),
        record(&dir, "Documents/notes.txt", false),
        record(&dir, "docs.txt", false),
        record(&dir, "QuarterlyReport.xlsx", false),
        record(&dir, "report.pdf", false),
    ];

    let exact = search_records(&records, "docs.txt", 10);
    assert_eq!(exact[0].name().as_ref(), "docs.txt");

    let stem = search_records(&records, "report", 10);
    assert_eq!(stem[0].name().as_ref(), "report.pdf");

    let path_tokens = search_records(&records, "docs invoice", 10);
    assert_eq!(path_tokens.len(), 1);
    assert_eq!(path_tokens[0].name().as_ref(), "invoice.pdf");

    // Single-character queries stay substring-only and order by match offset.
    let single = search_records(&records, "c", 10);
    assert_eq!(single[0].name().as_ref(), "docs.txt");

    let capped = search_records(&records, "o", 2);
    assert_eq!(capped.len(), 2);
}

#[test]
fn fuzzy_tiers_order_exact_prefix_word_start_substring_subsequence() {
    let dir = TempDir::new("tiers");
    let records = vec![
        record(&dir, "VictoryIsSweet", false),
        record(&dir, "PreviewVisualStudioCode", false),
        record(&dir, "My Visual Studio Code", false),
        record(&dir, "Visual Studio Code", false),
        record(&dir, "Vis", false),
    ];
    let results: Vec<String> = search_records(&records, "vis", 10)
        .into_iter()
        .map(|record| record.name().into_owned())
        .collect();
    assert_eq!(
        results,
        vec![
            "Vis",
            "Visual Studio Code",
            "My Visual Studio Code",
            "PreviewVisualStudioCode",
            "VictoryIsSweet",
        ]
    );
}

#[test]
fn sqlite_search_matches_full_paths_abbreviations_and_short_substrings() {
    let dir = TempDir::new("sqlite-search");
    dir.write("Documents/quarterly-invoice.pdf", "pdf");
    dir.write("Downloads/VisualStudioCode.txt", "code");
    dir.write("notes.txt", "notes");
    let settings = settings_with_scopes(&[dir.path.clone()]);
    let service = FileIndexService::new();
    service.scan_sync(&settings, None);

    let search = |query: &str, limit: usize| -> Vec<String> {
        let generation = service.request_search(query, limit);
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let output = service.search_output();
            if output.generation == generation && output.complete {
                return output
                    .records
                    .iter()
                    .map(|record| record.name().into_owned())
                    .collect();
            }
            assert!(Instant::now() < deadline, "search timed out for {query}");
            std::thread::sleep(Duration::from_millis(2));
        }
    };

    // Terms can match the full path: "docs" finds Documents and "invoice" the file.
    let path_hit = search("docs invoice", 10);
    assert_eq!(path_hit, vec!["quarterly-invoice.pdf"]);

    // Trigram FTS across the full path finds a separator-insensitive term.
    let substring = search("invoice", 10);
    assert_eq!(substring, vec!["quarterly-invoice.pdf"]);

    // Camel-case acronym skeleton matches Vicinae-style abbreviations through FTS.
    let acronym = search("vsc", 10);
    assert_eq!(acronym, vec!["VisualStudioCode.txt"]);

    // Single-character queries use the streaming substring fallback.
    let single = search("n", 10);
    assert!(single.iter().any(|name| name == "notes.txt"));
    assert!(single.iter().any(|name| name == "quarterly-invoice.pdf"));

    // Arbitrary non-contiguous subsequences still work via the streaming fallback.
    let fuzzy = search("invc", 10);
    assert_eq!(fuzzy, vec!["quarterly-invoice.pdf"]);
}

#[test]
fn sqlite_catalog_persists_across_service_reload_without_rescan() {
    let data = TempDir::new("sqlite-persist-data");
    let scope = TempDir::new("sqlite-persist-scope");
    scope.write("alpha.txt", "alpha");
    let mut settings = settings_with_scopes(&[scope.path.clone()]);
    settings.files_ignore_sdk_folders = true;
    let db_path = data.path.join("files_index.db");

    let service = FileIndexService::new();
    service.sync_config(&settings);
    let result = service.scan_sync(&settings, Some(&db_path));
    assert!(!result.cancelled);
    assert!(db_path.exists());
    let header = fs::read(&db_path).expect("read sqlite catalog");
    assert!(header.starts_with(b"SQLite format 3\0"));

    let loaded = FileIndexService::new();
    loaded.sync_config(&settings);
    assert!(loaded.load_cache_from(&db_path), "warm SQLite catalog loads");
    assert_eq!(loaded.status().records, 1);
    assert_eq!(loaded.snapshot().records[0].name().as_ref(), "alpha.txt");
    let generation = loaded.request_search("alpha", 10);
    let output = loaded.search_output();
    assert_eq!(output.generation, generation);
    assert_eq!(output.records.len(), 1);
}

#[test]
fn sqlite_service_indexes_past_the_old_cap_without_truncation() {
    let dir = TempDir::new("sqlite-cap");
    let root = dir.path.clone();
    let read_root = root.clone();
    let total = 65_600usize;
    let fake_read = Arc::new(move |path: &Path, emit: &mut dyn FnMut(DirItem) -> bool| {
        if path != read_root.as_path() {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        for index in 0..total {
            let name = format!("bulk-{index:06}.txt");
            if !emit(DirItem {
                path: read_root.join(&name),
                name,
                is_dir: false,
                is_symlink: false,
                hidden: false,
                placeholder: false,
                meta: Some(crate::platform::FileMeta {
                    is_dir: false,
                    size_bytes: Some(1),
                    created: None,
                    modified: None,
                }),
            }) {
                break;
            }
        }
        Ok(())
    });
    let service = FileIndexService::new().with_read_dir(fake_read);
    let settings = settings_with_scopes(&[root]);
    let result = service.scan_sync(&settings, None);
    assert!(!result.cancelled);
    assert!(!result.truncated);
    let status = service.status();
    assert_eq!(status.records, total);
    assert!(!status.truncated);

    let generation = service.request_search("bulk-065599", 5);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let output = service.search_output();
        if output.generation == generation && output.complete {
            assert_eq!(output.records.len(), 1);
            assert_eq!(output.records[0].name().as_ref(), "bulk-065599.txt");
            break;
        }
        assert!(Instant::now() < deadline, "large sqlite search did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn recent_files_are_bounded_deduped_and_persisted() {
    let dir = TempDir::new("recent");
    let file = dir.path.join("recent.json");
    let mut recent = RecentFiles::default();
    for i in 0..(RecentFiles::LIMIT + 5) {
        recent.record(&dir.path.join(format!("file-{i}.txt")));
    }
    recent.record(&dir.path.join("file-10.txt"));
    assert_eq!(recent.paths().len(), RecentFiles::LIMIT);
    assert_eq!(recent.paths()[0], dir.path.join("file-10.txt"));

    recent.save(&file).expect("save recent");
    let loaded = RecentFiles::load(&file);
    assert_eq!(loaded.paths(), recent.paths());

    fs::write(&file, "bad json").expect("corrupt recent");
    assert!(RecentFiles::load(&file).paths().is_empty());
}

#[test]
fn recent_files_dedupe_files_and_folders_on_load_and_save() {
    let dir = TempDir::new("recent-dedupe");
    let file = dir.path.join("recent.json");
    let folder = dir.mkdir("Reports");
    let document = dir.write("notes.txt", "notes");

    let persisted = serde_json::json!({
        "version": RecentFiles::VERSION,
        "paths": [
            folder.join("."),
            document.clone(),
            folder.clone(),
            document.clone(),
        ],
    });
    fs::write(&file, serde_json::to_string(&persisted).expect("encode recent"))
        .expect("write duplicate recent");
    assert_eq!(
        RecentFiles::load(&file).paths(),
        &[folder.clone(), document.clone()],
        "loading keeps the newest occurrence of each file or folder"
    );

    let direct = RecentFiles {
        version: RecentFiles::VERSION,
        paths: vec![
            PathBuf::new(),
            document.clone(),
            folder.clone(),
            document.clone(),
        ],
    };
    direct.save(&file).expect("save recent");
    assert_eq!(
        RecentFiles::load(&file).paths(),
        &[document, folder],
        "saving also persists a normalized deduplicated list"
    );
}

#[test]
fn settings_load_with_and_without_file_fields_and_clamp_bounds() {
    let legacy = r#"{"clipboard_max_items": 42, "files_max_results": 1}"#;
    let mut settings: Settings = serde_json::from_str(legacy).expect("parse legacy settings");
    settings.clamp_appearance();
    assert_eq!(settings.clipboard_max_items, 42);
    assert_eq!(settings.files_max_results, 10);
    assert!(settings.files_inline_in_root);
    assert!(!settings.files_include_hidden);
    assert!(!settings.files_ignore_code_files);
    assert!(!settings.files_ignore_sdk_folders);
    assert!(settings.files_ignore_patterns.is_empty());
    assert_eq!(settings.files_scopes.len(), 1, "default scope is the home folder");

    let full = r#"{
        "files_scopes": ["/tmp/a/./b/../c", "/tmp/a/c", ""],
        "files_ignore_patterns": [" *.log ", "", "build/**"],
        "files_include_hidden": true,
        "files_ignore_code_files": true,
        "files_ignore_sdk_folders": true,
        "files_inline_in_root": false,
        "files_max_results": 999
    }"#;
    let mut settings: Settings = serde_json::from_str(full).expect("parse full settings");
    settings.clamp_appearance();
    assert_eq!(settings.files_scopes, vec![PathBuf::from("/tmp/a/c")]);
    assert_eq!(settings.files_ignore_patterns, vec!["*.log", "build/**"]);
    assert!(settings.files_include_hidden);
    assert!(settings.files_ignore_code_files);
    assert!(settings.files_ignore_sdk_folders);
    assert!(!settings.files_inline_in_root);
    assert_eq!(settings.files_max_results, 200);

    let explicit_empty: Settings = serde_json::from_str(r#"{"files_scopes": []}"#).unwrap();
    assert!(explicit_empty.files_scopes.is_empty(), "explicit empty scopes persist");

    settings.reset_files_settings();
    assert_eq!(settings.files_max_results, 50);
    assert!(settings.files_inline_in_root);
    assert!(!settings.files_include_hidden);
    assert!(!settings.files_ignore_code_files);
    assert!(!settings.files_ignore_sdk_folders);
    assert_eq!(settings.files_scopes.len(), 1);
}

#[test]
fn feature_registers_command_and_provides_primary_open_action() {
    crate::runtime::init_test_profile();
    let feature = FilesFeature::new();
    let commands = feature.commands();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].id, "files");
    assert_eq!(commands[0].title, "Search Files…");
    assert_eq!(commands[0].icon, Icon::Files);
    assert_eq!(commands[0].view, Some(CommandView::Files));

    let file = PathBuf::from("/tmp/mestlauch-sample.txt");
    let entry = Entry::new(
        format!("file:{}", glob_path(&file)),
        "mestlauch-sample.txt",
        EntryKind::File,
        Icon::FileText,
        EntryPayload::File {
            path: file.clone(),
            is_dir: false,
        },
    );
    let settings = Settings::default();
    let ctx = FeatureContext {
        settings: &settings,
        now: 0.0,
        currency: &Arc::new(std::sync::RwLock::new(CurrencyRates::default())),
    };
    assert!(entry.is_query_driven());
    assert_eq!(EntryKind::File.descriptor().label, "File");
    assert_eq!(EntryKind::File.descriptor().section_title, "Files");
    assert_eq!(EntryKind::File.descriptor().open_verb, "Open File");
    assert_eq!(EntryKind::File.descriptor().rank_priority, 4);
    assert_eq!(EntryKind::QueryResult.descriptor().rank_priority, 5);
    assert_eq!(SettingsTab::Files.title(), "Files");
    assert_eq!(SettingsTab::Files.icon(), Icon::Files);
    assert_eq!(SettingsTab::ALL.len(), 6);

    let actions: Vec<ActionSpec> = feature.actions(&entry, &ctx);
    assert!(actions[0].primary);
    assert_eq!(actions[0].command, ActionCommand::OpenFile(file.clone()));
    assert_eq!(actions[1].title, "Open File Location");
    assert_eq!(
        actions[1].command,
        ActionCommand::RevealFilePath(file.clone())
    );
    let titles: Vec<&str> = actions.iter().map(|action| action.title.as_str()).collect();
    for expected in [
        "Open File",
        "Open File Location",
        "Copy Path",
        "Copy File",
        "Rename…",
        "Save as Duplicate",
        "Preview",
        "Exclude from Index",
        "Index Files",
        "Stop Indexing",
    ] {
        assert!(titles.contains(&expected), "missing action {expected}");
    }
    assert!(actions.iter().any(|action| action.command == ActionCommand::IndexFiles));
    assert!(actions.iter().any(|action| action.command == ActionCommand::StopIndexing));
    assert_eq!(actions.len(), 11);
}

#[test]
fn exclude_pattern_is_relative_to_deepest_scope_and_ignored_by_scanner() {
    let dir = TempDir::new("exclude");
    dir.write("private/note.txt", "secret");
    dir.write("keep.txt", "ok");
    let pattern = exclude_pattern_for(&dir.path.join("private/note.txt"), &[dir.path.clone()]);
    assert_eq!(pattern, "private/note.txt");

    let mut settings = settings_with_scopes(&[dir.path.clone()]);
    settings.files_ignore_patterns.push(pattern);
    let service = FileIndexService::new();
    service.scan_sync(&settings, None);
    let names: Vec<String> = service
        .snapshot()
        .records
        .iter()
        .map(|r| r.name().into_owned())
        .collect();
    assert!(!names.iter().any(|name| name == "note.txt"));
    assert!(names.iter().any(|name| name == "keep.txt"));
}

#[test]
fn inline_root_entries_are_bounded_ordered_and_never_personalized() {
    crate::runtime::init_test_profile();
    let dir = TempDir::new("inline-root");
    for name in [
        "report.txt",
        "report1.txt",
        "report2.txt",
        "report3.txt",
        "report4.txt",
        "report5.txt",
        "report6.txt",
    ] {
        dir.write(name, "content");
    }
    let settings = settings_with_scopes(&[dir.path.clone()]);
    let feature = FilesFeature::new();
    feature.index().scan_sync(&settings, None);
    let ctx = FeatureContext {
        settings: &settings,
        now: 0.0,
        currency: &Arc::new(std::sync::RwLock::new(CurrencyRates::default())),
    };

    let entries = feature.entries("report", &ctx);
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "report.txt",
            "report1.txt",
            "report2.txt",
            "report3.txt",
            "report4.txt"
        ]
    );
    for entry in &entries {
        assert_eq!(entry.kind, EntryKind::File);
        assert!(entry.id.starts_with("file:"));
        assert_eq!(entry.preference_key, entry.id);
        assert!(entry.is_query_driven());
        let EntryPayload::File { path, .. } = &entry.payload else {
            panic!("inline rows must carry EntryPayload::File");
        };
        assert_eq!(entry.id, format!("file:{}", glob_path(path)));
    }
    assert!(feature.entries("", &ctx).is_empty());
    assert!(feature.entries("   ", &ctx).is_empty());
    assert!(feature.entries("zzzznomatch", &ctx).is_empty());
    assert!(
        !feature.index().started(),
        "headless tests must never implicitly scan the developer's real $HOME"
    );

    let mut disabled = settings.clone();
    disabled.files_inline_in_root = false;
    let disabled_ctx = FeatureContext {
        settings: &disabled,
        now: 0.0,
        currency: ctx.currency,
    };
    assert!(feature.entries("report", &disabled_ctx).is_empty());
}

#[test]
fn opening_a_file_records_recent_without_frecency() {
    crate::runtime::init_test_profile();
    crate::runtime::reset_test_profile();
    let mut core = AppCore::new();
    let path = PathBuf::from("/tmp/mestlauch-recent-open-fixture.txt");
    let effects = core.execute(&ActionCommand::OpenFile(path.clone()), "", 0.0);
    assert_eq!(effects, vec![Effect::ClosePalette]);
    let index = core.files_index().expect("files index service");
    assert_eq!(index.recent().first(), Some(&path));
    assert!(core.settings.frecency.visits.is_empty());
}

fn wait_until<F: Fn() -> bool>(message: &str, predicate: F) {
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline {
        if predicate() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for: {message}");
}

#[test]
fn watcher_burst_of_changes_coalesces_into_one_refresh() {
    let dir = TempDir::new("watch-burst");
    dir.write("first.txt", "first");
    let fake = FakeBackend::default();
    let service = Arc::new(
        FileIndexService::new()
            .with_debounce(Duration::from_millis(60))
            .with_watch_backend(Box::new(fake.clone())),
    );
    let settings = settings_with_scopes(&[dir.path.clone()]);
    service.ensure_started(&settings);
    wait_until("initial scan", || {
        service.revision() >= 1 && !service.is_indexing()
    });
    assert_eq!(service.snapshot().records.len(), 1);
    assert_eq!(fake.watched_roots(), vec![crate::core::path::normalize_path(&dir.path)]);

    // A burst of creates, a rename, and deletes all inside one debounce window.
    dir.write("second.txt", "second");
    fake.signal(&dir.path, SignalKind::Changed);
    dir.write("temp.txt", "temp");
    fake.signal(&dir.path, SignalKind::Changed);
    fs::rename(dir.path.join("temp.txt"), dir.path.join("renamed.txt"))
        .expect("rename fixture");
    fake.signal(&dir.path, SignalKind::Changed);
    fs::remove_file(dir.path.join("first.txt")).expect("delete fixture");
    fake.signal(&dir.path, SignalKind::Changed);

    let before = service.revision();
    wait_until("one coalesced refresh", || {
        service.revision() == before + 1 && !service.is_indexing()
    });
    std::thread::sleep(Duration::from_millis(130));
    assert_eq!(
        service.revision(),
        before + 1,
        "burst must produce exactly one refresh"
    );
    let names: Vec<String> = service
        .snapshot()
        .records
        .iter()
        .map(|record| record.name().into_owned())
        .collect();
    assert_eq!(names, vec!["renamed.txt", "second.txt"]);
}

#[test]
fn watcher_overflow_forces_full_resync_and_cancels_pending_refresh() {
    let dir = TempDir::new("watch-overflow");
    let fake = FakeBackend::default();
    let sink = Arc::new(RecordingSink::default());
    let watcher = Watcher::start(
        fake.clone(),
        sink.clone(),
        vec![dir.path.clone()],
        Duration::from_millis(150),
        Duration::from_millis(100),
    );
    wait_until("root watched", || fake.watched_roots().len() == 1);

    fake.signal(&dir.path, SignalKind::Changed);
    fake.signal(&dir.path, SignalKind::Changed);
    fake.signal(&dir.path, SignalKind::Overflow);
    wait_until("immediate resync", || !sink.events().is_empty());
    assert_eq!(sink.events(), vec![RefreshKind::Resync]);
    std::thread::sleep(Duration::from_millis(220));
    assert_eq!(
        sink.events(),
        vec![RefreshKind::Resync],
        "overflow replaces the pending debounced refresh"
    );
    drop(watcher);

    // Overflow also resyncs the index service itself.
    let service = Arc::new(
        FileIndexService::new()
            .with_debounce(Duration::from_millis(30))
            .with_watch_backend(Box::new(fake.clone())),
    );
    let settings = settings_with_scopes(&[dir.path.clone()]);
    service.ensure_started(&settings);
    wait_until("initial empty scan", || {
        service.revision() >= 1 && !service.is_indexing()
    });
    dir.write("late.txt", "late");
    let before = service.revision();
    fake.signal(&dir.path, SignalKind::Overflow);
    wait_until("resync picks up missed change", || {
        service.revision() == before + 1 && !service.is_indexing()
    });
    assert_eq!(service.snapshot().records.len(), 1);
    assert_eq!(service.snapshot().records[0].name().as_ref(), "late.txt");
}

#[test]
fn watcher_disconnected_root_resyncs_on_reconnect() {
    let dir = TempDir::new("watch-reconnect");
    let fake = FakeBackend::default();
    let sink = Arc::new(RecordingSink::default());
    let watcher = Watcher::start(
        fake.clone(),
        sink.clone(),
        vec![dir.path.clone()],
        Duration::from_millis(30),
        Duration::from_millis(40),
    );
    wait_until("root watched", || fake.watched_roots().len() == 1);

    fake.set_unavailable(&dir.path, true);
    fake.signal(&dir.path, SignalKind::Disconnected);
    wait_until("disconnect resync", || !sink.events().is_empty());
    assert_eq!(sink.events(), vec![RefreshKind::Resync]);
    assert!(fake.watched_roots().is_empty());

    // No explicit Reconnected signal: the reconnect probe reattaches and
    // requests a full resync.
    fake.set_unavailable(&dir.path, false);
    wait_until("reconnect probe resync", || sink.events().len() == 2);
    assert_eq!(sink.events()[1], RefreshKind::Resync);
    assert_eq!(fake.watched_roots().len(), 1);
    drop(watcher);

    // A missing scope root is reported offline and indexed when it reappears.
    let scope = TempDir::new("detachable");
    let external = dir.path.join("usb-mount");
    let service = Arc::new(
        FileIndexService::new()
            .with_debounce(Duration::from_millis(20))
            .with_watch_backend(Box::new(fake.clone())),
    );
    let settings = settings_with_scopes(&[scope.path.clone(), external.clone()]);
    service.ensure_started(&settings);
    wait_until("initial scan with offline scope", || {
        service.revision() >= 1 && !service.is_indexing()
    });
    assert!(service
        .status()
        .offline_scopes
        .iter()
        .any(|root| root == &external));

    fs::create_dir_all(&external).expect("attach external mount");
    fs::write(external.join("from-usb.txt"), "usb").expect("write on external mount");
    let before = service.revision();
    wait_until("external mount rescanned", || {
        service.revision() > before && !service.is_indexing()
    });
    assert!(service
        .snapshot()
        .records
        .iter()
        .any(|record| record.name().as_ref() == "from-usb.txt"));
    assert!(service.status().offline_scopes.is_empty());
}

#[test]
fn live_settings_changes_reindex_and_update_watched_roots_without_restart() {
    let first = TempDir::new("live-first");
    let second = TempDir::new("live-second");
    first.write("keep.txt", "keep");
    first.write("skip.txt", "skip");
    let fake = FakeBackend::default();
    let service = Arc::new(
        FileIndexService::new()
            .with_debounce(Duration::from_millis(30))
            .with_watch_backend(Box::new(fake.clone())),
    );
    let mut settings = settings_with_scopes(&[first.path.clone()]);
    service.ensure_started(&settings);
    wait_until("initial live scan", || {
        service.revision() >= 1 && !service.is_indexing()
    });
    let status = service.status();
    assert!(status.started && status.watcher_active);
    assert_eq!(status.records, 2);
    assert_eq!(fake.watched_roots().len(), 1);

    settings.files_ignore_patterns.push("skip.txt".into());
    settings.files_scopes.push(second.path.clone());
    let before = service.revision();
    assert!(service.apply_settings(&settings), "crawl settings changed");
    wait_until("reindex after settings change", || {
        service.revision() == before + 1 && !service.is_indexing()
    });
    wait_until("new scope watched", || fake.watched_roots().len() == 2);
    let names: Vec<String> = service
        .snapshot()
        .records
        .iter()
        .map(|record| record.name().into_owned())
        .collect();
    assert_eq!(names, vec!["keep.txt"]);
    assert!(!service.apply_settings(&settings), "no redundant reindex");
}

fn synthetic_search_service(
    count: usize,
    pace: Duration,
) -> (TempDir, FileIndexService, Settings) {
    let dir = TempDir::new("synthetic-search");
    let scopes = vec![PathBuf::from("/virtual/mestlauch")];
    let settings = settings_with_scopes(&scopes);
    let mut records = Vec::with_capacity(count);
    for index in 0..count {
        records.push(FileRecord::from_path(
            PathBuf::from(format!("/virtual/mestlauch/report-{index:06}.txt")),
            crate::platform::FileMeta {
                is_dir: false,
                size_bytes: Some(1),
                created: None,
                modified: None,
            },
            false,
        ));
    }
    records.sort_by(|a, b| a.key().cmp(&b.key()));
    let cache = FileIndex {
        version: CACHE_VERSION,
        records,
        scopes,
        offline_scopes: Vec::new(),
        scanned_at: Some(1),
        include_hidden: false,
        ignore_code_files: false,
        ignore_sdk_folders: false,
        ignore_patterns: Vec::new(),
        truncated: false,
    };
    let cache_path = dir.path.join("cache.json");
    fs::write(&cache_path, serde_json::to_string(&cache).unwrap()).expect("write synthetic cache");
    let service = FileIndexService::new().with_search_pace(pace);
    service.sync_config(&settings);
    assert!(service.load_cache_from(&cache_path));
    (dir, service, settings)
}

#[test]
fn snapshot_compat_view_reads_the_whole_catalog_from_sqlite() {
    let (_dir, service, _settings) = synthetic_search_service(1_000, Duration::ZERO);
    let first = service.snapshot_arc();
    let second = service.snapshot_arc();
    assert_eq!(first.records.len(), 1_000);
    assert_eq!(second.records.len(), 1_000);
    assert!(!Arc::ptr_eq(&first, &second), "catalog is hydrated on demand, not retained");
}

#[test]
fn large_search_returns_immediately_and_finishes_on_the_background_worker() {
    let (_dir, service, _settings) = synthetic_search_service(6_000, Duration::ZERO);
    let started = Instant::now();
    let generation = service.request_search("report", 20);
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(100),
        "search request blocked the caller for {elapsed:?}"
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let output = service.search_output();
        if output.generation == generation && output.complete {
            assert_eq!(output.records.len(), 20);
            let names: Vec<String> = output
                .records
                .iter()
                .map(|record| record.name().into_owned())
                .collect();
            assert_eq!(names[0], "report-000000.txt");
            assert_eq!(names[19], "report-000019.txt");
            break;
        }
        assert!(Instant::now() < deadline, "background search did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!service.is_searching());
}

#[test]
fn newer_search_cancels_stale_stream_and_stale_results_never_publish() {
    let (_dir, service, _settings) =
        synthetic_search_service(5_000, Duration::from_millis(8));
    let stale_generation = service.request_search("report", 10);
    let current_generation = service.request_search("alpha", 10);
    assert_ne!(stale_generation, current_generation);

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let output = service.search_output();
        if output.generation == current_generation && output.complete {
            assert_eq!(output.query, "alpha");
            assert!(output.records.is_empty());
            break;
        }
        assert!(Instant::now() < deadline, "current search did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
    std::thread::sleep(Duration::from_millis(40));
    let output = service.search_output();
    assert_eq!(output.generation, current_generation);
    assert_eq!(output.query, "alpha");
    assert!(output.complete);
}

#[test]
fn stop_indexing_cancels_in_flight_scan_and_keeps_last_good_snapshot() {
    let dir = TempDir::new("stop-scan");
    dir.write("first.txt", "first");
    let settings = settings_with_scopes(&[dir.path.clone()]);
    let (entered_tx, entered_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let release_rx = Mutex::new(release_rx);
    let service = Arc::new(
        FileIndexService::new()
            .with_read_dir(Arc::new(move |path: &Path, emit: &mut dyn FnMut(DirItem) -> bool| {
                let _ = entered_tx.send(());
                let _ = release_rx
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .recv_timeout(Duration::from_secs(3));
                read_dir_items(path, emit)
            })),
    );
    service.scan_sync(&settings, None);
    let revision = service.revision();
    assert_eq!(service.snapshot().records.len(), 1);

    dir.write("second.txt", "second");
    let cache = dir.path.join("should-not-write-cache.json");
    service.start_scan_with_cache(cache.clone(), false);
    entered_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("scan entered read_dir");
    service.cancel();
    drop(release_tx);
    wait_until("cancelled scan finishes", || !service.is_indexing());

    assert_eq!(service.revision(), revision, "cancelled scan did not publish");
    assert_eq!(service.snapshot().records.len(), 1);
    assert_eq!(service.snapshot().records[0].name().as_ref(), "first.txt");
    assert!(!cache.exists(), "cancelled scan did not write cache");
}
