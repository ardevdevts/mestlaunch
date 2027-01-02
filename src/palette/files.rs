use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rune::Tx;

use crate::app::{Effect, now_secs};
use crate::core::file_actions::validate_file_name;
use crate::core::path::{glob_path, normalize_path};
use crate::core::settings::Settings;
use crate::core::{Entry, EntryKind, EntryPayload, Icon};
use crate::features::files::index::FileIndexService;
use crate::features::files::model::FileRecord;
use crate::features::files::search;
use crate::features::files::FileSearchOutput;

use super::{
    ActionLevel, ActionPanelState, FileDetail, FileRow, IconJob, PaletteView,
    FILE_ICON_CACHE_LIMIT, FILE_ICON_FAILED_LIMIT, FILE_ICON_QUEUE_LIMIT,
};

/// Only visible rows around the selection get OS icon extraction (PER-88).
const VISIBLE_ICON_BEFORE: usize = 6;
const VISIBLE_ICON_LIMIT: usize = 24;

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
        self.clipboard_open = false;
        self.release_clipboard_preview();
        self.clipboard_filter_open = false;
        self.emoji_open = false;
        self.emoji_filter_open = false;
        self.emoji_skin_open = false;
        self.action_panel = None;
        self.modal = None;
        self.open_select = None;
        self.query.clear();
        self.search_input.replace_text("");
        self.files_rows.clear();
        self.files_selected = 0;
        self.files_detail = None;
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
        self.files_rows.clear();
        self.files_selected = 0;
        self.files_detail = None;
        if let Some(index) = self.core.files_index() {
            index.cancel_search();
            self.files_search_seen_revision = index.search_revision();
        }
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
        // Keep the current rows/detail painted until the background search has
        // fresh results, so each keystroke updates in place instead of flashing
        // an empty list for a frame.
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
        self.refresh_files_rows_with(&[]);
    }

    fn refresh_files_rows_with(&mut self, extra_records: &[FileRecord]) {
        let selected_key = self
            .files_rows
            .get(self.files_selected)
            .map(FileRow::key);
        let previous_index = self.files_selected;
        let pending = self.pending_files_selection.clone();
        let Some(index) = self.core.files_index().cloned() else {
            self.files_rows.clear();
            self.files_selected = 0;
            self.files_detail = None;
            self.files_indexing = false;
            return;
        };
        self.files_indexing = index.is_indexing();
        self.files_index_revision = index.revision();
        let query = self.query.trim().to_string();
        if query.is_empty() {
            index.cancel_search();
            self.files_search_seen_revision = index.search_revision();
            let rows = self.recent_file_rows(&index);
            self.replace_files_rows(rows, selected_key, previous_index, pending);
            return;
        }
        let limit = self.core.settings.files_max_results;
        index.request_search(&query, limit);
        self.files_search_seen_revision = index.search_revision();
        let rows = if extra_records.is_empty() {
            let Some(output) = self.matching_search_output(&index, &query, limit) else {
                // Keep the current list in place until the background search
                // has new results to stream in.
                return;
            };
            self.file_rows_from_output(output, limit)
        } else {
            let mut records: Vec<FileRecord> = self
                .matching_search_output(&index, &query, limit)
                .map(|output| output.records.iter().take(limit).cloned().collect())
                .unwrap_or_default();
            records.extend(extra_records.iter().cloned());
            search::search_records(&records, &query, limit)
                .into_iter()
                .map(|record| file_row(record.path.clone(), Some(record)))
                .collect()
        };
        self.replace_files_rows(rows, selected_key, previous_index, pending);
    }

    fn recent_file_rows(&self, index: &FileIndexService) -> Vec<FileRow> {
        let recent: Vec<PathBuf> = index
            .recent()
            .into_iter()
            .map(|path| normalize_path(&path))
            .collect();
        let records = index.records_for_paths(&recent);
        recent
            .into_iter()
            .zip(records)
            .map(|(path, record)| {
                // Recent entries can outlive the index (scope removed, external
                // drive offline, or the scope root itself). Fall back to disk
                // metadata so folders still render and act as folders.
                let record = record.or_else(|| {
                    crate::platform::file_metadata(&path)
                        .map(|meta| FileRecord::from_path(path.clone(), meta, false))
                });
                file_row(path, record)
            })
            .collect()
    }

    pub(super) fn matching_search_output(
        &self,
        index: &FileIndexService,
        query: &str,
        limit: usize,
    ) -> Option<FileSearchOutput> {
        let output = index.search_output();
        if output.query == query
            && output.index_revision == self.files_index_revision
            && output.limit >= limit
        {
            Some(output)
        } else {
            None
        }
    }

    fn file_rows_from_output(&self, output: FileSearchOutput, limit: usize) -> Vec<FileRow> {
        output
            .records
            .iter()
            .take(limit)
            .map(|record| file_row(record.path.clone(), Some(record.clone())))
            .collect()
    }

    pub(super) fn apply_files_rows_from_output(&mut self, output: FileSearchOutput) {
        let selected_key = self
            .files_rows
            .get(self.files_selected)
            .map(FileRow::key);
        let previous_index = self.files_selected;
        let pending = self.pending_files_selection.clone();
        let limit = self.core.settings.files_max_results;
        let rows = self.file_rows_from_output(output, limit);
        self.replace_files_rows(rows, selected_key, previous_index, pending);
    }

    fn replace_files_rows(
        &mut self,
        mut rows: Vec<FileRow>,
        selected_key: Option<String>,
        previous_index: usize,
        pending: Option<PathBuf>,
    ) {
        for row in &mut rows {
            if row.entry.icon_png.is_none()
                && let Some(png) = self.files_icons.get(&row.path)
            {
                row.entry.icon_png = Some(png.clone());
            }
        }
        self.files_rows = rows;
        if let Some(target) = pending
            .as_ref()
            .and_then(|pending| self.files_rows.iter().position(|row| &row.path == pending))
        {
            self.files_selected = target;
            self.pending_files_selection = None;
        } else if self.files_rows.is_empty() {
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
        let entries: Vec<Entry> = self
            .files_rows
            .iter()
            .map(|row| row.entry.clone())
            .collect();
        self.cache_entry_icons(&entries);
        self.refresh_files_detail();
        self.request_visible_file_icons();
    }

    /// Applies completed off-UI-thread file mutations in place so successful
    /// updates are visible immediately while the watcher reindexes in the
    /// background; failures only ever toast and leave rows untouched.
    pub(super) fn apply_file_mutation_effect(&mut self, effect: Effect, tx: &mut Tx) {
        match effect {
            Effect::FileRenamed { from, to } => self.apply_file_renamed(from, to),
            Effect::FileRecycled(path) => {
                if let Some(index) = self
                    .files_rows
                    .iter()
                    .position(|row| row.path == path)
                {
                    self.files_rows.remove(index);
                    self.files_selected = self
                        .files_selected
                        .min(self.files_rows.len().saturating_sub(1));
                    self.refresh_files_detail();
                    self.request_visible_file_icons();
                }
            }
            Effect::FileDuplicated(target) => {
                let is_dir = target.is_dir();
                let meta = crate::platform::file_metadata(&target).unwrap_or(crate::platform::FileMeta {
                    is_dir,
                    size_bytes: None,
                    created: None,
                    modified: None,
                });
                let record = FileRecord::from_path(target.clone(), meta, false);
                self.pending_files_selection = Some(target);
                self.refresh_files_rows_with(&[record]);
            }
            _ => return,
        }
        self.refresh_results();
        self.sync_compact_layout(tx);
    }

    fn apply_file_renamed(&mut self, from: PathBuf, to: PathBuf) {
        let Some(name) = to
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| validate_file_name(name, cfg!(windows)).is_ok())
        else {
            return;
        };
        let selected = self.files_selected;
        if let Some(row) = self
            .files_rows
            .get_mut(selected)
            .filter(|row| row.path == from)
        {
            let id = format!("file:{}", glob_path(&to));
            row.path = to.clone();
            row.entry.id = id.clone();
            row.entry.preference_key = id;
            row.entry.name = name.clone();
            row.entry.payload = EntryPayload::File {
                path: to.clone(),
                is_dir: row.is_dir,
            };
            if let Some(record) = row.record.as_mut() {
                record.path = to.clone();
            }
            if let Some(png) = self.files_icons.remove(&from) {
                self.files_icons_order.retain(|path| path != &from);
                self.cache_file_icon(to.clone(), png);
            }
        }
        self.pending_files_selection = Some(to.clone());
        self.refresh_files_detail();
        self.request_file_icon(&to, self.files_rows.get(selected).is_some_and(|row| row.is_dir));
        self.request_visible_file_icons();
    }

    fn refresh_files_detail(&mut self) {
        self.files_detail = self.files_rows.get(self.files_selected).map(|row| {
            let extension = row
                .record
                .as_ref()
                .and_then(|record| record.extension())
                .map(|ext| ext.into_owned())
                .or_else(|| row.path.extension().and_then(|ext| ext.to_str()).map(str::to_owned))
                .filter(|ext| !ext.is_empty())
                .map(|ext| ext.to_ascii_lowercase());
            let kind = file_kind_label(row.is_dir, extension.as_deref());
            let size = if row.is_dir {
                None
            } else {
                row.record.as_ref().and_then(|record| record.size_bytes)
            };
            FileDetail {
                path: row.path.clone(),
                name: row.entry.name.clone(),
                kind,
                is_dir: row.is_dir,
                extension,
                size,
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
        self.request_visible_file_icons();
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

    /// Cached PNG bytes for a file row, populated by the background icon worker.
    pub(super) fn files_row_icon_bytes(&self, path: &Path) -> Option<Arc<Vec<u8>>> {
        self.files_icons.get(path).cloned()
    }

    /// Queues OS icon extraction for the rows around the selection only.
    pub(super) fn request_visible_file_icons(&mut self) {
        if self.files_rows.is_empty() {
            return;
        }
        let start = self.files_selected.saturating_sub(VISIBLE_ICON_BEFORE);
        let end = (start + VISIBLE_ICON_LIMIT).min(self.files_rows.len());
        for index in start..end {
            let (path, is_dir) = {
                let row = &self.files_rows[index];
                (row.path.clone(), row.is_dir)
            };
            self.request_file_icon(&path, is_dir);
        }
    }

    /// Queues OS icon extraction for inline Root Search file rows (capped by
    /// `FilesFeature::entries` at 5).
    pub(super) fn request_inline_file_icons(&mut self) {
        let paths: Vec<(PathBuf, bool)> = self
            .flat_entries
            .iter()
            .filter_map(|ranked| match &ranked.entry.payload {
                EntryPayload::File { path, is_dir } => Some((path.clone(), *is_dir)),
                _ => None,
            })
            .collect();
        for (path, is_dir) in paths {
            self.request_file_icon(&path, is_dir);
        }
    }

    fn request_file_icon(&mut self, path: &Path, is_dir: bool) {
        if self.files_icons.contains_key(path)
            || self.files_icon_failed.contains(path)
            || self.files_icon_tx.is_none()
        {
            return;
        }
        let Ok(mut state) = self.files_icon_state.lock() else {
            return;
        };
        if state.queued.contains(path) || state.queued.len() >= FILE_ICON_QUEUE_LIMIT {
            return;
        }
        let Some(tx) = &self.files_icon_tx else {
            return;
        };
        if tx
            .send(IconJob::File {
                path: path.to_path_buf(),
                is_dir,
            })
            .is_err()
        {
            return;
        }
        state.queued.insert(path.to_path_buf());
    }

    /// Applies completed icon results on the UI thread; never extracts icons here.
    pub(super) fn drain_file_icon_results(&mut self) -> bool {
        let completed = {
            let Ok(mut state) = self.files_icon_state.lock() else {
                return false;
            };
            for index in 0..state.completed.len() {
                let path = state.completed[index].0.clone();
                state.queued.remove(&path);
            }
            std::mem::take(&mut state.completed)
        };
        if completed.is_empty() {
            return false;
        }
        for (path, icon) in completed {
            match icon {
                Some(png) => {
                    if self.files_icon_failed.remove(&path) {
                        self.files_icon_failed_order.retain(|failed| failed != &path);
                    }
                    self.attach_file_icon(&path, &png);
                    self.cache_file_icon(path, png);
                }
                None => {
                    self.mark_file_icon_failed(path);
                }
            }
        }
        true
    }

    fn cache_file_icon(&mut self, path: PathBuf, png: Arc<Vec<u8>>) {
        if self.files_icons.insert(path.clone(), png).is_none() {
            self.files_icons_order.push_back(path);
            while self.files_icons.len() > FILE_ICON_CACHE_LIMIT {
                let Some(oldest) = self.files_icons_order.pop_front() else {
                    break;
                };
                self.files_icons.remove(&oldest);
            }
        }
    }

    fn mark_file_icon_failed(&mut self, path: PathBuf) {
        if self.files_icon_failed.insert(path.clone()) {
            self.files_icon_failed_order.push_back(path);
            while self.files_icon_failed.len() > FILE_ICON_FAILED_LIMIT {
                let Some(oldest) = self.files_icon_failed_order.pop_front() else {
                    break;
                };
                self.files_icon_failed.remove(&oldest);
            }
        }
    }

    fn attach_file_icon(&mut self, path: &Path, png: &Arc<Vec<u8>>) {
        let mut matched: Vec<Entry> = Vec::new();
        for row in &mut self.files_rows {
            if row.path == path {
                row.entry.icon_png = Some(png.clone());
                matched.push(row.entry.clone());
            }
        }
        for ranked in &mut self.flat_entries {
            if matches!(&ranked.entry.payload, EntryPayload::File { path: p, .. } if p == path) {
                ranked.entry.icon_png = Some(png.clone());
                matched.push(ranked.entry.clone());
            }
        }
        if !matched.is_empty() {
            self.cache_entry_icons(&matched);
        }
    }
}

/// Inline validation for the Rename modal, run before touching disk.
pub(super) fn validate_rename_input(path: &Path, name: &str) -> Result<(), String> {
    validate_file_name(name, cfg!(windows))?;
    let Some(parent) = path.parent() else {
        return Err("Cannot rename a root path".to_string());
    };
    let target = parent.join(name);
    if &target != path && target.exists() {
        return Err(format!("'{name}' already exists"));
    }
    Ok(())
}

/// Human-readable kind label for the Files detail pane (spec §6.7).
fn file_kind_label(is_dir: bool, extension: Option<&str>) -> String {
    if is_dir {
        return "Folder".to_string();
    }
    match extension {
        Some("pdf") => "PDF Document".to_string(),
        Some("png") => "PNG Image".to_string(),
        Some("jpg" | "jpeg") => "JPEG Image".to_string(),
        Some("gif") => "GIF Image".to_string(),
        Some("webp") => "WebP Image".to_string(),
        Some("svg") => "SVG Image".to_string(),
        Some("bmp") => "Bitmap Image".to_string(),
        Some("ico") => "Icon".to_string(),
        Some("zip" | "tar" | "gz" | "tgz" | "xz" | "7z" | "rar") => "Archive".to_string(),
        Some("mp3" | "wav" | "flac" | "ogg" | "m4a") => "Audio File".to_string(),
        Some("mp4" | "mkv" | "webm" | "avi" | "mov") => "Video File".to_string(),
        Some("exe" | "appimage" | "deb" | "rpm") => "Application".to_string(),
        Some(ext) if !ext.is_empty() => format!("{} File", ext.to_uppercase()),
        _ => "File".to_string(),
    }
}

fn file_row(path: PathBuf, record: Option<FileRecord>) -> FileRow {
    let (name, parent, is_dir, extension) = match &record {
        Some(record) => (
            record.name().into_owned(),
            record.parent().to_path_buf(),
            record.is_dir,
            record.extension().map(|ext| ext.into_owned()),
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
    let icon = Icon::file_glyph_icon(is_dir, extension.as_deref());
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
