use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rune::Tx;

use crate::app::now_secs;
use crate::core::path::{glob_path, normalize_path, path_key};
use crate::core::settings::Settings;
use crate::core::{Entry, EntryKind, EntryPayload, Icon};
use crate::features::files::model::FileRecord;
use crate::features::files::search;

use super::{ActionLevel, ActionPanelState, FileDetail, FileRow, PaletteView};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FilesEmptyState {
    NoScopes,
    Indexing,
    NoResults,
}

impl PaletteView {
    pub(super) fn open_files_view(&mut self, tx: &mut Tx) {
        if !self.visible {
            self.prepare_window_show();
            self.app_handle.open();
            self.visible = true;
        }
        self.files_open = true;
        self.action_panel = None;
        self.modal = None;
        self.open_select = None;
        self.query.clear();
        self.search_input.replace_text("");
        self.files_rows.clear();
        self.files_selected = 0;
        tx.set_title("Files");
        // Lazy start on first open. Headless view tests never scan the real $HOME.
        if !cfg!(test) {
            self.ensure_files_index_started();
        }
        self.refresh_files_rows();
        if self.files_indexing {
            tx.wake_after(Duration::from_millis(150));
        }
        self.sync_compact_layout(tx);
        tx.focus("search-input", false);
    }

    pub(super) fn close_files_view(&mut self, tx: &mut Tx) {
        self.files_open = false;
        self.action_panel = None;
        self.query.clear();
        self.search_input.replace_text("");
        tx.set_title("Mestlauch");
        self.selected = 0;
        self.refresh_results();
        self.sync_compact_layout(tx);
        tx.focus("search-input", false);
    }

    pub(super) fn files_escape(&mut self, tx: &mut Tx) {
        if !self.query.is_empty() {
            self.set_files_query(String::new());
        } else {
            self.close_files_view(tx);
        }
    }

    pub(super) fn files_empty_state(&self) -> Option<FilesEmptyState> {
        if !self.files_rows.is_empty() {
            return None;
        }
        Some(if self.core.settings.files_scopes.is_empty() {
            FilesEmptyState::NoScopes
        } else if self.files_indexing {
            FilesEmptyState::Indexing
        } else {
            FilesEmptyState::NoResults
        })
    }

    pub(super) fn set_files_query(&mut self, value: String) {
        self.query = value;
        self.search_input.replace_text(self.query.clone());
        self.files_rows.clear();
        self.files_selected = 0;
        self.refresh_files_rows();
    }

    /// Lazy start of the file index using the current settings. Called on first
    /// Files view open; guarded by `cfg!(test)` at that call site so headless
    /// view tests never scan the developer's real home folder.
    pub(super) fn ensure_files_index_started(&self) {
        self.ensure_files_index_started_with(&self.core.settings);
    }

    /// Explicit settings variant for tests with isolated temp-dir scopes and
    /// for future live settings changes (PER-91).
    pub(super) fn ensure_files_index_started_with(&self, settings: &Settings) {
        let Some(index) = self.core.files_index() else {
            return;
        };
        index.ensure_started(settings);
        if index.apply_settings(settings) {
            return;
        }
        // Disconnected external scopes are rescanned when the view opens.
        if index
            .config()
            .scopes
            .iter()
            .any(|scope| !crate::platform::is_indexable_location(scope))
        {
            index.rescan(settings);
        }
    }

    pub(super) fn refresh_files_rows(&mut self) {
        let selected_key = self
            .files_rows
            .get(self.files_selected)
            .map(FileRow::key);
        let previous_index = self.files_selected;
        let Some(index) = self.core.files_index() else {
            self.files_rows.clear();
            self.files_selected = 0;
            self.files_detail = None;
            self.files_indexing = false;
            return;
        };
        self.files_indexing = index.is_indexing();
        self.files_index_revision = index.revision();
        let snapshot = index.snapshot();
        let query = self.query.trim();
        let rows: Vec<FileRow> = if query.is_empty() {
            index
                .recent()
                .into_iter()
                .map(|path| {
                    let normalized = normalize_path(&path);
                    let key = path_key(&normalized);
                    let record = snapshot
                        .records
                        .iter()
                        .find(|record| record.key() == key)
                        .cloned();
                    file_row(normalized, record)
                })
                .collect()
        } else {
            search::search_records(
                &snapshot.records,
                query,
                self.core.settings.files_max_results,
            )
            .into_iter()
            .map(|record| file_row(record.path.clone(), Some(record)))
            .collect()
        };
        self.files_rows = rows;
        if self.files_rows.is_empty() {
            self.files_selected = 0;
        } else if let Some(key) = selected_key {
            if let Some(found) = self.files_rows.iter().position(|row| row.key() == key) {
                self.files_selected = found;
            } else {
                // The selected path disappeared; fall to the neighboring row.
                self.files_selected = previous_index.min(self.files_rows.len() - 1);
            }
        } else {
            self.files_selected = previous_index.min(self.files_rows.len() - 1);
        }
        self.refresh_files_detail();
    }

    fn refresh_files_detail(&mut self) {
        self.files_detail = self.files_rows.get(self.files_selected).map(|row| {
            let kind = if row.is_dir {
                "Folder".to_string()
            } else {
                row.record
                    .as_ref()
                    .and_then(|record| record.extension.as_deref())
                    .or_else(|| row.path.extension().and_then(|ext| ext.to_str()))
                    .filter(|ext| !ext.is_empty())
                    .map(|ext| format!("{} File", ext.to_uppercase()))
                    .unwrap_or_else(|| "File".to_string())
            };
            FileDetail {
                path: row.path.clone(),
                name: row.entry.name.clone(),
                kind,
                size: row.record.as_ref().and_then(|record| record.size_bytes),
                created: row.record.as_ref().and_then(|record| record.created),
                modified: row.record.as_ref().and_then(|record| record.modified),
            }
        });
    }

    pub(super) fn set_files_selection(&mut self, index: usize, tx: &mut Tx) {
        if index >= self.files_rows.len() {
            return;
        }
        self.files_selected = index;
        self.refresh_files_detail();
        tx.scroll_into_view(format!("files-row-{index}"));
    }

    pub(super) fn move_files_selection(&mut self, delta: isize, tx: &mut Tx) {
        if self.files_rows.is_empty() {
            return;
        }
        let next = (self.files_selected as isize + delta)
            .clamp(0, self.files_rows.len() as isize - 1) as usize;
        if next != self.files_selected {
            self.set_files_selection(next, tx);
        }
    }

    pub(super) fn confirm_files_selection(&mut self, tx: &mut Tx) {
        let Some(entry) = self
            .files_rows
            .get(self.files_selected)
            .map(|row| row.entry.clone())
        else {
            return;
        };
        let now = now_secs();
        let Some(primary) = self
            .core
            .actions_for(&entry, now)
            .into_iter()
            .find(|action| action.primary)
        else {
            return;
        };
        self.execute_action(primary.command, tx);
    }

    pub(super) fn open_files_action_panel(&mut self, tx: &mut Tx) {
        let Some(entry) = self
            .files_rows
            .get(self.files_selected)
            .map(|row| row.entry.clone())
        else {
            return;
        };
        let actions = self.core.actions_for(&entry, now_secs());
        self.action_panel = Some(ActionPanelState {
            levels: vec![ActionLevel {
                title: entry.name.clone(),
                actions,
            }],
            selected: 0,
            query: String::new(),
        });
        self.action_search_input.replace_text("");
        tx.focus_when_shown("action-search-input", false);
    }

    /// Lazy icon cache lookup. PER-88 populates `files_icons` from OS icon
    /// extraction for visible rows and replaces the glyph fallback.
    pub(super) fn files_row_icon_bytes(&self, path: &Path) -> Option<Arc<Vec<u8>>> {
        self.files_icons.get(path).cloned()
    }
}

fn file_row(path: PathBuf, record: Option<FileRecord>) -> FileRow {
    let (name, parent, is_dir, extension) = match &record {
        Some(record) => (
            record.name.clone(),
            record.parent.clone(),
            record.is_dir,
            record.extension.clone(),
        ),
        None => (
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string()),
            path.parent().map(normalize_path).unwrap_or_default(),
            false,
            path.extension()
                .map(|ext| ext.to_string_lossy().into_owned())
                .filter(|ext| !ext.is_empty()),
        ),
    };
    let subtitle = parent
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| glob_path(&parent));
    let icon = glyph_icon(is_dir, extension.as_deref());
    let preference_key = format!("file:{}", glob_path(&path));
    let entry = Entry::new(
        preference_key.clone(),
        name,
        EntryKind::File,
        icon,
        EntryPayload::File {
            path: path.clone(),
            is_dir,
        },
    )
    .subtitle(subtitle)
    .preference_key(preference_key);
    FileRow {
        path,
        entry,
        is_dir,
        record,
    }
}

/// Placeholder glyph until PER-88 loads real OS icons into `files_icons`.
pub(super) fn glyph_icon(is_dir: bool, extension: Option<&str>) -> Icon {
    if is_dir {
        return Icon::Folder;
    }
    match extension.map(str::to_ascii_lowercase).as_deref() {
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico") => Icon::Image,
        Some("txt" | "md" | "rs" | "py" | "js" | "ts" | "json" | "toml" | "pdf" | "csv") => {
            Icon::FileText
        }
        _ => Icon::Files,
    }
}
