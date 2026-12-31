use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::core::path::{normalize_path, path_key};
use crate::core::settings::Settings;
use crate::platform::FileMeta;

pub const CACHE_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileRecord {
    /// Normalized full path, also the identity of an ephemeral file row.
    pub path: PathBuf,
    pub name: String,
    pub stem: String,
    pub parent: PathBuf,
    pub is_dir: bool,
    #[serde(default)]
    pub extension: Option<String>,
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
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let extension = path
            .extension()
            .map(|ext| ext.to_string_lossy().into_owned())
            .filter(|ext| !ext.is_empty());
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.clone());
        let parent = path.parent().map(normalize_path).unwrap_or_default();
        Self {
            path,
            name,
            stem,
            parent,
            is_dir: meta.is_dir,
            extension,
            size_bytes: meta.size_bytes,
            created: meta.created,
            modified: meta.modified,
            removable,
        }
    }

    pub fn key(&self) -> String {
        path_key(&self.path)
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
    pub ignore_patterns: Vec<String>,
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
            ignore_patterns: Vec::new(),
        }
    }
}

impl FileIndex {
    /// A cached snapshot is usable only when its version and crawl settings
    /// still match; otherwise it may contain excluded or removed rows.
    pub fn is_compatible(&self, config: &IndexConfig) -> bool {
        self.version == CACHE_VERSION
            && self.include_hidden == config.include_hidden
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
}

impl IndexConfig {
    pub fn from_settings(settings: &Settings) -> Self {
        Self {
            scopes: settings.files_scopes.clone(),
            ignore_patterns: settings.files_ignore_patterns.clone(),
            include_hidden: settings.files_include_hidden,
        }
    }
}
