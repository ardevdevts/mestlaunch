use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crate::app::{AppCore, Effect};
use crate::core::path::glob_path;
use crate::core::settings::Settings;
use crate::core::{
    ActionCommand, ActionSpec, CommandView, Entry, EntryKind, EntryPayload, Feature, FeatureContext,
    Icon, SettingsTab,
};
use crate::features::files::index::FileIndexService;
use crate::features::files::model::{CACHE_VERSION, FileIndex, FileRecord};
use crate::features::files::recent::RecentFiles;
use crate::features::files::scan::{self, DirItem, read_dir_items};
use crate::features::files::search::search_records;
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
        .map(|record| record.name.clone())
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
    let fake_read = |path: &Path| -> io::Result<Vec<DirItem>> {
        if path.file_name().is_some_and(|name| name == "denied") {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        read_dir_items(path)
    };
    let config = crate::features::files::model::IndexConfig::from_settings(&settings);
    let result = scan::scan_scopes_with(&config, &Arc::new(AtomicBool::new(false)), fake_read);
    let names: Vec<String> = result.records.iter().map(|r| r.name.clone()).collect();
    assert_eq!(names, vec!["denied", "good.txt"]);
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
        .map(|r| r.name.clone())
        .collect();
    assert_eq!(names, vec!["docs", "keep.txt", "visible.txt"]);

    settings.files_include_hidden = true;
    service.scan_sync(&settings, None);
    let names: Vec<String> = service
        .snapshot()
        .records
        .iter()
        .map(|r| r.name.clone())
        .collect();
    assert!(names.iter().any(|name| name == ".hidden-file"));
    assert!(!names.iter().any(|name| name == "app.log"));
    assert!(!names.iter().any(|name| name == "output.o"));
    assert!(!names.iter().any(|name| name == "index.js"));
    assert!(!names.iter().any(|name| name == "private.txt"));
    assert!(!names.iter().any(|name| name == "scratch.tmp"));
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
        .map(|r| r.name.clone())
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
    assert_eq!(service.snapshot().records[0].name, "first.txt");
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
    assert_eq!(exact[0].name, "docs.txt");

    let stem = search_records(&records, "report", 10);
    assert_eq!(stem[0].name, "report.pdf");

    let path_tokens = search_records(&records, "docs invoice", 10);
    assert_eq!(path_tokens.len(), 1);
    assert_eq!(path_tokens[0].name, "invoice.pdf");

    // Single-character queries stay substring-only and order by match offset.
    let single = search_records(&records, "c", 10);
    assert_eq!(single[0].name, "docs.txt");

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
        .map(|record| record.name)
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
fn settings_load_with_and_without_file_fields_and_clamp_bounds() {
    let legacy = r#"{"clipboard_max_items": 42, "files_max_results": 1}"#;
    let mut settings: Settings = serde_json::from_str(legacy).expect("parse legacy settings");
    settings.clamp_appearance();
    assert_eq!(settings.clipboard_max_items, 42);
    assert_eq!(settings.files_max_results, 10);
    assert!(settings.files_inline_in_root);
    assert!(!settings.files_include_hidden);
    assert!(settings.files_ignore_patterns.is_empty());
    assert_eq!(settings.files_scopes.len(), 1, "default scope is the home folder");

    let full = r#"{
        "files_scopes": ["/tmp/a/./b/../c", "/tmp/a/c", ""],
        "files_ignore_patterns": [" *.log ", "", "build/**"],
        "files_include_hidden": true,
        "files_inline_in_root": false,
        "files_max_results": 999
    }"#;
    let mut settings: Settings = serde_json::from_str(full).expect("parse full settings");
    settings.clamp_appearance();
    assert_eq!(settings.files_scopes, vec![PathBuf::from("/tmp/a/c")]);
    assert_eq!(settings.files_ignore_patterns, vec!["*.log", "build/**"]);
    assert!(settings.files_include_hidden);
    assert!(!settings.files_inline_in_root);
    assert_eq!(settings.files_max_results, 200);

    let explicit_empty: Settings = serde_json::from_str(r#"{"files_scopes": []}"#).unwrap();
    assert!(explicit_empty.files_scopes.is_empty(), "explicit empty scopes persist");

    settings.reset_files_settings();
    assert_eq!(settings.files_max_results, 50);
    assert!(settings.files_inline_in_root);
    assert!(!settings.files_include_hidden);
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
    assert_eq!(actions.len(), 3);
    assert!(actions[0].primary);
    assert_eq!(actions[0].command, ActionCommand::OpenFile(file.clone()));
    assert_eq!(actions[1].title, "Index Files");
    assert_eq!(actions[1].command, ActionCommand::IndexFiles);
    assert_eq!(actions[2].title, "Stop Indexing");
    assert_eq!(actions[2].command, ActionCommand::StopIndexing);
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
        .map(|r| r.name.clone())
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
