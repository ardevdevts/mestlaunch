use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::path::{normalize_path, path_key};

/// Bounded list of recently opened or used files and folders, most recent first.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RecentFiles {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub paths: Vec<PathBuf>,
}

impl RecentFiles {
    pub const LIMIT: usize = 50;
    pub const VERSION: u32 = 1;

    pub fn record(&mut self, path: &Path) {
        let normalized = normalize_path(path);
        if normalized.as_os_str().is_empty() {
            return;
        }
        let key = path_key(&normalized);
        self.paths.retain(|existing| path_key(existing) != key);
        self.paths.insert(0, normalized);
        self.paths.truncate(Self::LIMIT);
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    /// Normalizes, removes empties and duplicates (keeping the first, most
    /// recent occurrence), and bounds the list.
    fn sanitize(paths: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut sanitized: Vec<PathBuf> = Vec::with_capacity(paths.len().min(Self::LIMIT));
        for path in paths {
            let normalized = normalize_path(&path);
            if normalized.as_os_str().is_empty() {
                continue;
            }
            let key = path_key(&normalized);
            if sanitized.iter().any(|existing| path_key(existing) == key) {
                continue;
            }
            sanitized.push(normalized);
            if sanitized.len() >= Self::LIMIT {
                break;
            }
        }
        sanitized
    }

    pub fn load(path: &Path) -> Self {
        let Ok(contents) = fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str::<Self>(&contents) {
            Ok(mut recent) if recent.version == Self::VERSION => {
                recent.paths = Self::sanitize(std::mem::take(&mut recent.paths));
                recent
            }
            Ok(_) => Self::default(),
            Err(error) => {
                eprintln!(
                    "mestlauch: ignoring invalid recent files at {}: {error}",
                    path.display()
                );
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let value = Self {
            version: Self::VERSION,
            paths: Self::sanitize(self.paths.clone()),
        };
        crate::storage::write_json_atomic_at(path, &value)
    }
}
