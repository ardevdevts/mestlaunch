use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};

use crate::core::path::{glob_path, normalize_path};
use crate::features::files::model::{FileRecord, IndexConfig};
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

/// Source-code, configuration, data, database, and compiled-artifact extensions
/// skipped when "Ignore Code & Data Files" is enabled. Matching is
/// case-insensitive and applies to files only, never directories.
pub const CODE_DATA_EXTENSIONS: &[&str] = &[
    // Source code and markup/style languages.
    "c", "h", "cc", "cpp", "cxx", "c++", "hh", "hpp", "hxx", "h++", "ino", "cs", "csx", "java",
    "kt", "kts", "scala", "sc", "groovy", "gradle", "go", "rs", "zig", "nim", "d", "v", "js",
    "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts", "tsbuildinfo", "vue", "svelte", "astro", "py",
    "pyi", "pyw", "pyc", "pyo", "rb", "erb", "php", "pl", "pm", "lua", "r", "jl", "swift", "m",
    "mm", "dart", "ex", "exs", "erl", "hrl", "hs", "lhs", "clj", "cljs", "cljc", "edn", "fs",
    "fsx", "ml", "mli", "purs", "elm", "coffee", "wasm", "wat", "sh", "bash", "zsh", "fish", "ksh",
    "csh", "ps1", "psm1", "bat", "cmd", "vbs", "html", "htm", "xhtml", "css", "scss", "sass",
    "less", "styl", "jinja", "j2", "hbs", "ejs", "pug", "haml", "twig", "mustache", "sql", "psql",
    "ddl", "dml", "prql", "proto", "thrift", "graphql", "gql", "avsc", "capnp", "sol", "asm", "s",
    "nasm", "pas", "pp", "vb", "bas", "f", "f90", "for", "cob", "ada", "adb", "ads", "lisp", "scm",
    "rkt", "tcl", "awk", "sed",
    // Config, schema, notebooks, and structured data.
    "json", "jsonc", "json5", "jsonl", "ndjson", "geojson", "topojson", "ipynb", "yaml", "yml",
    "toml", "ini", "cfg", "conf", "config", "properties", "env", "xml", "xsd", "xsl", "xslt",
    "plist", "hcl", "tf", "tfvars", "tfstate", "nomad", "cue", "dhall", "reg", "lock", "lockb",
    "sum", "mod", "dockerignore", "gitignore", "gitattributes", "editorconfig", "eslintrc",
    "prettierrc", "babelrc", "npmrc", "yarnrc", "browserslistrc", "csv", "tsv", "parquet", "avro",
    "orc", "arrow", "feather", "pkl", "pickle", "npy", "npz", "h5", "hdf5", "mat", "rds", "rdata",
    // Databases and database files.
    "db", "db3", "s3db", "sqlite", "sqlite3", "sqlitedb", "mdb", "accdb", "ldb", "realm", "dump",
    // Compiled/generated artifacts and source maps.
    "o", "obj", "a", "lib", "so", "dll", "dylib", "class", "pdb", "il", "bc", "map",
];

/// Unambiguous SDK/toolkit directory names skipped everywhere when "Ignore SDK
/// Folders" is enabled. Ambiguous names such as `Android` and `java` are handled
/// separately so project folders like `src/main/java` are never dropped.
const SDK_DIR_NAMES: &[&str] = &[
    "android sdk",
    "android-sdk",
    "android_sdk",
    "androidsdk",
    "android studio",
    "android-studio",
    "androidstudio",
    "android ndk",
    "android-ndk",
    "android_ndk",
    "androidndk",
    "ndk",
    "flutter",
    "flutter sdk",
    "flutter-sdk",
    "flutter_sdk",
    "dart-sdk",
    "dart_sdk",
    "dartsdk",
    "jdk",
    "jre",
    "openjdk",
    "jvm",
    "graalvm",
    "sdk",
    "sdks",
    ".pub-cache",
    ".gradle",
    ".jdks",
    ".sdkman",
    ".nvm",
    ".nodenv",
    ".volta",
    ".fnm",
    ".pyenv",
    ".conda",
    "anaconda",
    "anaconda3",
    "miniconda",
    "miniconda3",
    "miniforge",
    "miniforge3",
    "mambaforge",
    "dotnet",
    ".dotnet",
    "dotnet-sdk",
    "dotnet_sdk",
    ".nuget",
    "unity",
    "unityhub",
    "unity hub",
    "godot",
    "godot_mono",
    "xcode",
    ".rustup",
    ".cargo",
    ".bun",
    ".deno",
    ".yarn",
    ".pnpm-store",
    "emsdk",
    "wasi-sdk",
    "wasi_sdk",
    "mingw64",
    "mingw32",
    "msys64",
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

/// Outcome of a streaming crawl. `records` is intentionally absent: the live
/// index writes straight into SQLite without retaining every record in RAM.
#[derive(Debug, Default)]
pub struct CrawlOutcome {
    pub offline_scopes: Vec<PathBuf>,
    pub cancelled: bool,
}

/// Crawls configured scopes with per-directory fault isolation, cooperative
/// cancellation, and a streaming record sink. There is no record-count or
/// retained-memory cap: configured scopes are indexed to completion.
pub fn crawl_scopes_with<F, E>(
    config: &IndexConfig,
    cancel: &AtomicBool,
    mut read_dir: F,
    mut emit_record: E,
) -> Result<CrawlOutcome, String>
where
    F: FnMut(&Path, &mut dyn FnMut(DirItem) -> bool) -> io::Result<()>,
    E: FnMut(FileRecord) -> Result<(), String>,
{
    let rules = IgnoreRules::new(
        &config.ignore_patterns,
        config.ignore_code_files,
        config.ignore_sdk_folders,
    );
    let mut offline_scopes = Vec::new();
    let mut roots: Vec<(PathBuf, bool)> = Vec::new();

    for scope in &config.scopes {
        if cancel.load(Ordering::Relaxed) {
            return Ok(CrawlOutcome {
                offline_scopes,
                cancelled: true,
            });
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
            return Ok(CrawlOutcome {
                offline_scopes,
                cancelled: true,
            });
        }
        let (scope, removable) = &roots[root_index];
        let mut stop = false;
        let mut cancelled = false;
        let mut emit_error: Option<String> = None;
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
            if let Err(error) = emit_record(record) {
                emit_error = Some(error);
                stop = true;
                return false;
            }
            if item.is_dir {
                stack.push((item.path, root_index));
            }
            true
        });
        if cancelled {
            return Ok(CrawlOutcome {
                offline_scopes,
                cancelled: true,
            });
        }
        if let Some(error) = emit_error {
            return Err(error);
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

    Ok(CrawlOutcome {
        offline_scopes,
        cancelled: false,
    })
}

/// Collecting crawl retained for pure tests and small fixture callers. The live
/// index service uses [`crawl_scopes_with`] to stream directly into SQLite.
pub fn scan_scopes_with<F>(config: &IndexConfig, cancel: &AtomicBool, read_dir: F) -> ScanResult
where
    F: FnMut(&Path, &mut dyn FnMut(DirItem) -> bool) -> io::Result<()>,
{
    let mut records = Vec::new();
    let outcome = match crawl_scopes_with(config, cancel, read_dir, |record| {
        records.push(record);
        Ok(())
    }) {
        Ok(outcome) => outcome,
        Err(error) => {
            eprintln!("mestlauch: file index crawl failed: {error}");
            return ScanResult::default();
        }
    };
    if outcome.cancelled {
        return ScanResult {
            cancelled: true,
            ..ScanResult::default()
        };
    }
    records.sort_by(|a, b| compare_index_paths(&a.path, &b.path));
    records.dedup_by(|a, b| paths_equal(&a.path, &b.path));
    ScanResult {
        records,
        offline_scopes: outcome.offline_scopes,
        cancelled: false,
        truncated: false,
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
    ignore_code_files: bool,
    ignore_sdk_folders: bool,
}

impl IgnoreRules {
    fn new(user_patterns: &[String], ignore_code_files: bool, ignore_sdk_folders: bool) -> Self {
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
            ignore_code_files,
            ignore_sdk_folders,
        }
    }

    fn is_ignored(&self, full: &str, relative: &str, name: &str, is_dir: bool) -> bool {
        if is_dir {
            if self.noise_names.iter().any(|noise| name.eq_ignore_ascii_case(noise)) {
                return true;
            }
            if self.ignore_sdk_folders && is_sdk_directory(name, relative) {
                return true;
            }
        }
        if !is_dir && self.ignore_code_files && has_code_data_extension(name) {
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

fn has_code_data_extension(name: &str) -> bool {
    let Some((_, extension)) = name.rsplit_once('.') else {
        return false;
    };
    if extension.is_empty() {
        return false;
    }
    let extension = extension.to_ascii_lowercase();
    CODE_DATA_EXTENSIONS.contains(&extension.as_str())
}

/// Returns true for installed SDK/toolkit trees while keeping ambiguous names
/// (`Android`, `java`, `dart`, ...) restricted to top-level scope folders.
fn is_sdk_directory(name: &str, relative: &str) -> bool {
    let base = name.to_ascii_lowercase();
    if SDK_DIR_NAMES.contains(&base.as_str()) {
        return true;
    }
    if sdk_versioned_name(&base) {
        return true;
    }
    let depth = relative
        .split('/')
        .filter(|component| !component.is_empty())
        .count();
    depth == 1 && base == "android"
        || (depth <= 2
            && matches!(
                base.as_str(),
                "java"
                    | "dart"
                    | "python"
                    | "python3"
                    | "node"
                    | "nodejs"
                    | "cmake"
                    | "go"
                    | "qt"
                    | "ruby"
                    | "perl"
            ))
}

fn sdk_versioned_name(base: &str) -> bool {
    let numeric_suffix = |prefix: &str| {
        base.strip_prefix(prefix).is_some_and(|rest| {
            rest.chars()
                .next()
                .is_some_and(|ch| ch.is_ascii_digit() || ch == '-' || ch == '.' || ch == '_')
        })
    };
    numeric_suffix("jdk")
        || numeric_suffix("jre")
        || numeric_suffix("openjdk")
        || numeric_suffix("java-")
        || numeric_suffix("zulu-")
        || numeric_suffix("temurin-")
        || numeric_suffix("corretto-")
        || numeric_suffix("liberica-")
        || numeric_suffix("semeru-")
        || numeric_suffix("graalvm")
        || numeric_suffix("amazon-corretto-")
        || numeric_suffix("microsoft-jdk-")
        || numeric_suffix("node-v")
        || numeric_suffix("python3.")
        || numeric_suffix("python3-")
        || numeric_suffix("go1.")
        || numeric_suffix("dart-sdk")
        || numeric_suffix("android-sdk")
        || numeric_suffix("android_sdk")
        || numeric_suffix("flutter-linux")
        || numeric_suffix("flutter_windows")
        || numeric_suffix("flutter-macos")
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
