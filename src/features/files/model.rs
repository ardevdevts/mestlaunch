use std::borrow::Cow;
use std::mem::size_of;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::path::{normalize_path, path_key};
use crate::core::settings::Settings;
use crate::platform::FileMeta;

/// Bumped when the persisted record/table shape or index bounds change.
pub const CACHE_VERSION: u32 = 2;
/// Hard upper bound on retained file records for one index snapshot.
pub const MAX_INDEX_RECORDS: usize = 65_536;
/// Approximate retained memory budget for the record list, excluding container
/// spare capacity and platform allocator overhead.
pub const MAX_INDEX_BYTES: usize = 8 * 1024 * 1024;
/// Refuse to parse an oversized or legacy cache instead of risking a large
/// startup spike before the compatibility check can reject it.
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
    /// allocation. Derived names/stems/parents are not retained separately.
    pub fn retained_bytes(&self) -> usize {
        size_of::<Self>().saturating_add(self.path.capacity())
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
            ignore_patterns: Vec::new(),
            truncated: false,
        }
    }
}

impl FileIndex {
    /// A cached snapshot is usable only when its version and crawl settings
    /// still match; otherwise it may contain excluded or removed rows.
    pub fn is_compatible(&self, config: &IndexConfig) -> bool {
        self.version == CACHE_VERSION
            && self.within_budget()
            && self.include_hidden == config.include_hidden
            && self.ignore_patterns == config.ignore_patterns
            && self.scopes.len() == config.scopes.len()
            && self
                .scopes
                .iter()
                .zip(&config.scopes)
                .all(|(cached, wanted)| path_key(cached) == path_key(wanted))
    }

    pub fn within_budget(&self) -> bool {
        self.records.len() <= MAX_INDEX_RECORDS
            && self.estimated_bytes() <= MAX_INDEX_BYTES
    }

    pub fn estimated_bytes(&self) -> usize {
        self.records.iter().fold(0usize, |total, record| {
            total.saturating_add(record.retained_bytes())
        })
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
