use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};

use crate::core::path::{glob_path, normalize_path};
use crate::features::files::model::{
    FileRecord, IndexConfig, MAX_INDEX_BYTES, MAX_INDEX_RECORDS,
};
use crate::platform::{self, FileMeta, VolumeKind};

/// Directories excluded everywhere, regardless of the Include Hidden toggle.
const NOISE_DIRS: &[&str] = &[
    ".cache",
    ".git",
    ".idea",
    ".next",
    ".npm",
    ".nuxt",
    ".pytest_cache",
    ".rustup",
    ".tox",
    ".Trash",
    ".venv",
    ".vscode",
    "$RECYCLE.BIN",
    "AppData",
    "CMakeFiles",
    "DerivedData",
    "Pods",
    "System Volume Information",
    "Trash",
    "__pycache__",
    "build",
    "coverage",
    "dist",
    "node_modules",
    "target",
    "venv",
];

/// Relative paths excluded everywhere in addition to `NOISE_DIRS`.
const NOISE_PATHS: &[&str] = &[
    ".cargo/registry/**",
    ".dart_tool/**",
    ".gradle/**",
    ".local/share/Trash/**",
    ".local/share/flatpak/**",
    ".mypy_cache/**",
    ".var/app/**",
    "Library/Caches/**",
];

/// Filename patterns excluded everywhere.
const NOISE_FILES: &[&str] = &[
    "*.bak",
    "*.swp",
    "*.swo",
    "*.temp",
    "*.tmp",
    ".DS_Store",
    "Thumbs.db",
    "desktop.ini",
    "ehthumbs.db",
];

#[derive(Clone, Debug)]
pub struct DirItem {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub hidden: bool,
    pub placeholder: bool,
    pub meta: Option<FileMeta>,
}

#[derive(Debug, Default)]
pub struct ScanResult {
    pub records: Vec<FileRecord>,
    pub offline_scopes: Vec<PathBuf>,
    pub cancelled: bool,
    pub truncated: bool,
}

/// Streams directory entries to `emit`; returning `false` stops reading
/// immediately so a huge flat folder never has to be collected in memory.
pub fn read_dir_items(
    dir: &Path,
    emit: &mut dyn FnMut(DirItem) -> bool,
) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => continue,
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = platform::file_metadata(&path);
        let is_dir = meta
            .map(|meta| meta.is_dir)
            .unwrap_or_else(|| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false));
        let is_symlink = platform::is_symlink(&path);
        let hidden = platform::is_hidden_or_system(&path);
        let placeholder = platform::is_cloud_placeholder(&path);
        if !emit(DirItem {
            path,
            name,
            is_dir,
            is_symlink,
            hidden,
            placeholder,
            meta,
        }) {
            break;
        }
    }
    Ok(())
}

/// Crawls configured scopes with per-directory fault isolation and cooperative
/// cancellation. `read_dir` is injectable so tests can simulate denied folders.
pub fn scan_scopes_with<F>(config: &IndexConfig, cancel: &AtomicBool, mut read_dir: F) -> ScanResult
where
    F: FnMut(&Path, &mut dyn FnMut(DirItem) -> bool) -> io::Result<()>,
{
    let rules = IgnoreRules::new(&config.ignore_patterns);
    let mut records = Vec::new();
    let mut offline_scopes = Vec::new();
    let mut retained_bytes = 0usize;
    let mut truncated = false;
    let mut roots: Vec<(PathBuf, bool)> = Vec::new();

    for scope in &config.scopes {
        if cancel.load(Ordering::Relaxed) {
            return ScanResult {
                cancelled: true,
                ..ScanResult::default()
            };
        }
        let scope = normalize_path(scope);
        let removable = platform::classify_mount(&scope) == VolumeKind::Removable;
        if !scope.is_absolute()
            || platform::is_symlink(&scope)
            || !platform::is_indexable_location(&scope)
        {
            offline_scopes.push(scope);
            continue;
        }
        if !roots.iter().any(|(existing, _)| paths_equal(existing, &scope)) {
            roots.push((scope, removable));
        }
    }
    let mut stack: Vec<(PathBuf, usize)> = roots
        .iter()
        .enumerate()
        .map(|(index, (scope, _))| (scope.clone(), index))
        .collect();

    'crawl: while let Some((dir, root_index)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return ScanResult {
                cancelled: true,
                ..ScanResult::default()
            };
        }
        let (scope, removable) = &roots[root_index];
        let mut stop = false;
        let mut cancelled = false;
        let outcome = read_dir(&dir, &mut |item| {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                stop = true;
                return false;
            }
            if item.is_symlink || item.placeholder {
                return true;
            }
            if !config.include_hidden && item.hidden {
                return true;
            }
            let full = glob_path(&item.path);
            let relative = item
                .path
                .strip_prefix(scope)
                .map(glob_path)
                .unwrap_or_else(|_| item.name.clone());
            if rules.is_ignored(&full, &relative, &item.name, item.is_dir) {
                return true;
            }
            let meta = item.meta.unwrap_or(FileMeta {
                is_dir: item.is_dir,
                ..FileMeta::default()
            });
            let record = FileRecord::from_path(item.path.clone(), meta, *removable);
            let record_bytes = record.retained_bytes();
            if records.len() >= MAX_INDEX_RECORDS
                || retained_bytes.saturating_add(record_bytes) > MAX_INDEX_BYTES
            {
                truncated = true;
                stop = true;
                return false;
            }
            retained_bytes = retained_bytes.saturating_add(record_bytes);
            records.push(record);
            if item.is_dir {
                stack.push((item.path, root_index));
            }
            true
        });
        if cancelled {
            return ScanResult {
                cancelled: true,
                ..ScanResult::default()
            };
        }
        if let Err(error) = outcome {
            eprintln!(
                "mestlauch: skipping unreadable folder {}: {error}",
                dir.display()
            );
        }
        if stop {
            break 'crawl;
        }
    }

    // Deduplicate overlapping/nested scopes after the crawl instead of keeping
    // a second full-path key for every record while scanning.
    records.sort_by(|a, b| compare_index_paths(&a.path, &b.path));
    records.dedup_by(|a, b| paths_equal(&a.path, &b.path));
    ScanResult {
        records,
        offline_scopes,
        cancelled: false,
        truncated,
    }
}

fn compare_index_paths(a: &Path, b: &Path) -> std::cmp::Ordering {
    #[cfg(windows)]
    {
        crate::core::path::path_key(a)
            .cmp(&crate::core::path::path_key(b))
            .then_with(|| a.cmp(b))
    }
    #[cfg(not(windows))]
    {
        a.cmp(b)
    }
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        crate::core::path::path_key(a) == crate::core::path::path_key(b)
    }
    #[cfg(not(windows))]
    {
        a == b
    }
}

pub fn scan_scopes(config: &IndexConfig, cancel: &AtomicBool) -> ScanResult {
    scan_scopes_with(config, cancel, read_dir_items)
}

pub(crate) fn is_noise_dir_name(name: &str) -> bool {
    NOISE_DIRS.contains(&name)
}

struct IgnoreRules {
    noise_names: Vec<&'static str>,
    noise_globs: GlobSet,
    user_globs: GlobSet,
}

impl IgnoreRules {
    fn new(user_patterns: &[String]) -> Self {
        let mut noise = GlobSetBuilder::new();
        for pattern in NOISE_PATHS.iter().chain(NOISE_FILES) {
            compile_into(&mut noise, pattern);
        }
        let mut user = GlobSetBuilder::new();
        for pattern in user_patterns {
            let normalized = normalize_pattern(pattern);
            compile_into(&mut user, &normalized);
            if !normalized.starts_with("**/") {
                compile_into(&mut user, &format!("**/{normalized}"));
            }
            if !normalized.ends_with("/**") {
                compile_into(&mut user, &format!("{normalized}/**"));
            }
        }
        Self {
            noise_names: NOISE_DIRS.to_vec(),
            noise_globs: noise.build().unwrap_or_else(|_| GlobSet::default()),
            user_globs: user.build().unwrap_or_else(|_| GlobSet::default()),
        }
    }

    fn is_ignored(&self, full: &str, relative: &str, name: &str, is_dir: bool) -> bool {
        if is_dir && self.noise_names.iter().any(|noise| name.eq_ignore_ascii_case(noise)) {
            return true;
        }
        self.noise_globs.is_match(full)
            || self.noise_globs.is_match(relative)
            || self.noise_globs.is_match(name)
            || self.user_globs.is_match(full)
            || self.user_globs.is_match(relative)
            || self.user_globs.is_match(name)
    }
}

fn normalize_pattern(pattern: &str) -> String {
    let mut value = pattern.trim().replace('\\', "/");
    while let Some(rest) = value.strip_prefix("./") {
        value = rest.to_string();
    }
    value.trim_start_matches('/').trim_end_matches('/').to_string()
}

fn compile_into(builder: &mut GlobSetBuilder, pattern: &str) {
    if pattern.is_empty() {
        return;
    }
    let glob = GlobBuilder::new(pattern)
        .case_insensitive(cfg!(windows))
        .literal_separator(false)
        .build();
    match glob {
        Ok(glob) => {
            builder.add(glob);
        }
        Err(error) => {
            eprintln!("mestlauch: ignoring invalid file ignore pattern '{pattern}': {error}");
        }
    }
}
