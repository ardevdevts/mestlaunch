use std::borrow::Cow;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::path::{normalize_path, path_key};
use crate::core::settings::Settings;
use crate::platform::FileMeta;

/// Bumped when the legacy JSON cache record shape changes.
pub const CACHE_VERSION: u32 = 2;
/// Refuse to parse an oversized legacy JSON cache instead of risking a large
/// startup spike. SQLite indexes are opened in place and never parsed as JSON.
pub const MAX_CACHE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileRecord {
    /// Normalized full path, also the identity of an ephemeral file row.
    pub path: PathBuf,
    pub is_dir: bool,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    #[serde(default)]
    pub created: Option<u64>,
    #[serde(default)]
    pub modified: Option<u64>,
    #[serde(default)]
    pub removable: bool,
}

impl FileRecord {
    pub fn from_path(path: PathBuf, meta: FileMeta, removable: bool) -> Self {
        let path = normalize_path(&path);
        Self {
            path,
            is_dir: meta.is_dir,
            size_bytes: meta.size_bytes,
            created: meta.created,
            modified: meta.modified,
            removable,
        }
    }

    pub fn name(&self) -> Cow<'_, str> {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or(Cow::Borrowed(""))
    }

    pub fn stem(&self) -> Cow<'_, str> {
        self.path
            .file_stem()
            .map(|stem| stem.to_string_lossy())
            .unwrap_or_else(|| self.name())
    }

    pub fn parent(&self) -> &Path {
        self.path.parent().unwrap_or_else(|| Path::new(""))
    }

    pub fn extension(&self) -> Option<Cow<'_, str>> {
        self.path
            .extension()
            .map(|extension| extension.to_string_lossy())
            .filter(|extension| !extension.is_empty())
    }

    pub fn key(&self) -> String {
        path_key(&self.path)
    }

    /// Approximate bytes owned by this record: the struct plus its path
    /// allocation. SQLite indexes do not keep these resident; this is only
    /// used by diagnostics and legacy-cache tests.
    #[allow(dead_code)]
    pub fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Self>().saturating_add(self.path.capacity())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileIndex {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub records: Vec<FileRecord>,
    #[serde(default)]
    pub scopes: Vec<PathBuf>,
    #[serde(default)]
    pub offline_scopes: Vec<PathBuf>,
    #[serde(default)]
    pub scanned_at: Option<u64>,
    #[serde(default)]
    pub include_hidden: bool,
    #[serde(default)]
    pub ignore_code_files: bool,
    #[serde(default)]
    pub ignore_sdk_folders: bool,
    #[serde(default)]
    pub ignore_patterns: Vec<String>,
    #[serde(default)]
    pub truncated: bool,
}

impl Default for FileIndex {
    fn default() -> Self {
        Self {
            version: CACHE_VERSION,
            records: Vec::new(),
            scopes: Vec::new(),
            offline_scopes: Vec::new(),
            scanned_at: None,
            include_hidden: false,
            ignore_code_files: false,
            ignore_sdk_folders: false,
            ignore_patterns: Vec::new(),
            truncated: false,
        }
    }
}

impl FileIndex {
    /// A legacy JSON snapshot is usable only when its version and crawl
    /// settings still match. Live indexes are stored in SQLite.
    pub fn is_compatible(&self, config: &IndexConfig) -> bool {
        self.version == CACHE_VERSION
            && self.include_hidden == config.include_hidden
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexConfig {
    pub scopes: Vec<PathBuf>,
    pub ignore_patterns: Vec<String>,
    pub include_hidden: bool,
    pub ignore_code_files: bool,
    pub ignore_sdk_folders: bool,
}

impl IndexConfig {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            scopes: settings.files_scopes.clone(),
            ignore_patterns: settings.files_ignore_patterns.clone(),
            include_hidden: settings.files_include_hidden,
            ignore_code_files: settings.files_ignore_code_files,
            ignore_sdk_folders: settings.files_ignore_sdk_folders,
        }
    }
}
