use rune::Tx;

use crate::core::path::{normalize_path, path_key};
use crate::platform;

use super::PaletteView;

/// Parses user ignore globs separated by commas or newlines.
pub(super) fn parse_ignore_patterns(raw: &str) -> Vec<String> {
    let mut patterns = Vec::new();
    for part in raw.split([',', '\n', '\r']) {
        let pattern = part.trim();
        if !pattern.is_empty() && !patterns.iter().any(|existing| existing == pattern) {
            patterns.push(pattern.to_string());
        }
    }
    patterns
}

impl PaletteView {
    /// Persists and applies file-search settings live with no restart.
    pub(super) fn apply_files_settings(&mut self, tx: &mut Tx) {
        self.core.settings.clamp_appearance();
        if let Some(index) = self.core.files_index() {
            index.apply_settings(&self.core.settings);
        }
        self.core.save();
        if tx.window_key() != Some("settings") {
            self.refresh_results();
        }
        if self.files_open {
            self.refresh_files_rows();
        }
    }

    pub(super) fn add_files_scope(&mut self, tx: &mut Tx) {
        let path = match platform::pick_folder() {
            Ok(Some(path)) => normalize_path(&path),
            Ok(None) => return,
            Err(error) => {
                self.show_toast(error, tx);
                return;
            }
        };
        if path.as_os_str().is_empty()
            || self
                .core
                .settings
                .files_scopes
                .iter()
                .any(|existing| path_key(existing) == path_key(&path))
        {
            return;
        }
        self.core.settings.files_scopes.push(path.clone());
        self.apply_files_settings(tx);
        self.show_toast(format!("Added {}", path.display()), tx);
    }

    pub(super) fn remove_files_scope(&mut self, index: usize, tx: &mut Tx) {
        if index >= self.core.settings.files_scopes.len() {
            return;
        }
        self.core.settings.files_scopes.remove(index);
        self.apply_files_settings(tx);
    }

    pub(super) fn set_files_include_hidden(&mut self, enabled: bool, tx: &mut Tx) {
        self.core.settings.files_include_hidden = enabled;
        self.apply_files_settings(tx);
    }

    pub(super) fn set_files_ignore_code_files(&mut self, enabled: bool, tx: &mut Tx) {
        self.core.settings.files_ignore_code_files = enabled;
        self.apply_files_settings(tx);
    }

    pub(super) fn set_files_ignore_sdk_folders(&mut self, enabled: bool, tx: &mut Tx) {
        self.core.settings.files_ignore_sdk_folders = enabled;
        self.apply_files_settings(tx);
    }

    pub(super) fn set_files_inline_in_root(&mut self, enabled: bool, tx: &mut Tx) {
        self.core.settings.files_inline_in_root = enabled;
        self.apply_files_settings(tx);
    }

    pub(super) fn set_files_ignore_patterns(&mut self, raw: &str, tx: &mut Tx) {
        let patterns = parse_ignore_patterns(raw);
        self.core.settings.files_ignore_patterns = patterns.clone();
        self.files_ignore_input.replace_text(patterns.join(", "));
        self.apply_files_settings(tx);
        self.show_toast("Ignore patterns updated".to_string(), tx);
    }

    /// Parses and clamps the typed max-results value (10–200).
    pub(super) fn set_files_max_results(&mut self, raw: &str, tx: &mut Tx) -> bool {
        let Ok(value) = raw.trim().parse::<usize>() else {
            self.show_toast("Enter a number between 10 and 200".to_string(), tx);
            return false;
        };
        self.core.settings.files_max_results = value;
        self.core.settings.clamp_appearance();
        let clamped = self.core.settings.files_max_results;
        self.files_max_results_input
            .replace_text(clamped.to_string());
        self.core.save();
        if tx.window_key() != Some("settings") {
            self.refresh_results();
        }
        if self.files_open {
            self.refresh_files_rows();
        }
        if clamped != value {
            self.show_toast(format!("Max results clamped to {clamped}"), tx);
        }
        true
    }

    pub(super) fn reset_files_settings(&mut self, tx: &mut Tx) {
        self.core.settings.reset_files_settings();
        self.sync_files_settings_inputs();
        if let Some(index) = self.core.files_index() {
            // A running index reindexes the restored defaults; an unstarted
            // index stays lazy until the first file search.
            if index.started() {
                index.rescan(&self.core.settings);
            } else {
                index.apply_settings(&self.core.settings);
            }
        }
        self.core.save();
        if tx.window_key() != Some("settings") {
            self.refresh_results();
        }
        if self.files_open {
            self.refresh_files_rows();
        }
        self.show_toast("File search reset to defaults".to_string(), tx);
    }

    pub(super) fn sync_files_settings_inputs(&mut self) {
        self.files_ignore_input
            .replace_text(self.core.settings.files_ignore_patterns.join(", "));
        self.files_max_results_input
            .replace_text(self.core.settings.files_max_results.to_string());
    }
}
