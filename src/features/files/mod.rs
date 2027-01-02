use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::core::path::{glob_path, normalize_path};
use crate::core::settings::Settings;
use crate::core::{
    ActionCommand, ActionSpec, Command, CommandView, Entry, EntryKind, EntryPayload, Feature,
    FeatureContext, Icon,
};

mod db;
pub mod index;
pub mod model;
pub mod recent;
pub mod scan;
pub mod search;
mod search_worker;
pub use search_worker::FileSearchOutput;
pub mod watch;

#[cfg(test)]
mod tests;

use index::FileIndexService;
use model::FileRecord;

/// Maximum number of inline file rows in Root Search (spec §6.3).
pub const INLINE_ROOT_LIMIT: usize = 5;

pub struct FilesFeature {
    index: Arc<FileIndexService>,
}

impl Default for FilesFeature {
    fn default() -> Self {
        Self::new()
    }
}

impl FilesFeature {
    pub fn new() -> Self {
        Self {
            index: Arc::new(FileIndexService::new()),
        }
    }

    pub fn index(&self) -> &Arc<FileIndexService> {
        &self.index
    }

    /// Lazy start on the first non-empty Root Search query when inline results
    /// are enabled; later crawl-setting changes schedule a fresh scan.
    fn ensure_index_started(&self, settings: &Settings) {
        if !self.index.started() {
            self.index.ensure_started(settings);
        } else {
            self.index.apply_settings(settings);
        }
    }
}

impl Feature for FilesFeature {
    fn commands(&self) -> Vec<Command> {
        vec![
            Command::new("files", "Search Files…", Icon::Files)
                .subtitle("Find files and folders")
                .keywords(&["file search", "files", "find", "open file", "explorer"])
                .view(CommandView::Files),
        ]
    }

    fn entries(&self, query: &str, ctx: &FeatureContext) -> Vec<Entry> {
        let query = query.trim();
        if query.is_empty() || !ctx.settings.files_inline_in_root {
            if self.index.is_searching() {
                self.index.cancel_search();
            }
            return Vec::new();
        }
        // Headless tests prime the index with isolated temp-dir scopes via
        // `PaletteView::ensure_files_index_started_with` (or `scan_sync`), so
        // typing a root query never scans the developer's real $HOME under test.
        if !cfg!(test) {
            self.ensure_index_started(ctx.settings);
        }
        let revision = self.index.revision();
        self.index.request_search(query, INLINE_ROOT_LIMIT);
        let output = self.index.search_output();
        if output.index_revision != revision {
            return Vec::new();
        }
        if output.query == query {
            return output
                .records
                .iter()
                .take(INLINE_ROOT_LIMIT)
                .map(file_entry)
                .collect();
        }
        if output.records.is_empty() {
            return Vec::new();
        }
        // Bridge the frame(s) while the new query searches in the background:
        // filter the small previous result set synchronously so narrowing the
        // query does not make the Files section blink out and back in.
        search::search_records(&output.records, query, INLINE_ROOT_LIMIT)
            .iter()
            .map(file_entry)
            .collect()
    }

    fn actions(&self, entry: &Entry, _ctx: &FeatureContext) -> Vec<ActionSpec> {
        let EntryPayload::File { path, is_dir } = &entry.payload else {
            return Vec::new();
        };
        let mut actions = vec![
            ActionSpec::new(
                entry.kind.descriptor().open_verb,
                ActionCommand::OpenFile(path.clone()),
            )
            .shortcut("Enter")
            .icon(entry.icon)
            .primary(),
            ActionSpec::new(
                "Open File Location",
                ActionCommand::RevealFilePath(path.clone()),
            )
            .icon(Icon::FolderOpen),
            ActionSpec::new(
                "Copy Path",
                ActionCommand::CopyText(path.display().to_string()),
            )
            .icon(Icon::Link),
            ActionSpec::new("Copy File", ActionCommand::CopyFile(path.clone())).icon(Icon::Copy),
        ];
        if *is_dir {
            actions.push(
                ActionSpec::new("Open in Terminal", ActionCommand::OpenInTerminal(path.clone()))
                    .icon(Icon::Terminal),
            );
        }
        if !*is_dir && crate::platform::is_executable_file(path) {
            actions.push(
                ActionSpec::new("Run as Admin", ActionCommand::RunAsAdmin(path.clone()))
                    .icon(Icon::Rocket),
            );
        }
        actions.extend([
            ActionSpec::new(
                "Rename…",
                ActionCommand::RenameFile {
                    path: path.clone(),
                    new_name: String::new(),
                },
            )
            .icon(Icon::Pencil),
            ActionSpec::new(
                if cfg!(windows) {
                    "Move to Recycle Bin"
                } else {
                    "Move to Trash"
                },
                ActionCommand::RecyclePath(path.clone()),
            )
            .icon(Icon::Trash)
            .dangerous(),
            ActionSpec::new("Save as Duplicate", ActionCommand::DuplicateFile(path.clone()))
                .icon(Icon::Files),
            ActionSpec::new("Preview", ActionCommand::PreviewFile(path.clone())).icon(Icon::Eye),
            ActionSpec::new("Exclude from Index", ActionCommand::ExcludeFromIndex(path.clone()))
                .icon(Icon::EyeOff),
            ActionSpec::new("Index Files", ActionCommand::IndexFiles).icon(Icon::RefreshCw),
            ActionSpec::new("Stop Indexing", ActionCommand::StopIndexing).icon(Icon::X),
        ]);
        actions
    }

    fn refresh(&mut self) {
        self.index.refresh();
    }
}

fn file_entry(record: &FileRecord) -> Entry {
    let path = glob_path(&record.path);
    let parent = record.parent();
    let subtitle = parent
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| glob_path(parent));
    let extension = record.extension();
    let icon = Icon::file_glyph_icon(record.is_dir, extension.as_deref());
    Entry::new(
        format!("file:{path}"),
        record.name().into_owned(),
        EntryKind::File,
        icon,
        EntryPayload::File {
            path: record.path.clone(),
            is_dir: record.is_dir,
        },
    )
    .subtitle(subtitle)
    .preference_key(format!("file:{path}"))
}

/// Pattern to append to `files_ignore_patterns` for Exclude from Index (PER-89).
///
/// Uses the path relative to its deepest configured scope when possible so the
/// pattern survives the scope moving, and falls back to the absolute path.
pub fn exclude_pattern_for(path: &Path, scopes: &[PathBuf]) -> String {
    let path = normalize_path(path);
    let relative = scopes
        .iter()
        .filter_map(|scope| {
            let scope = normalize_path(scope);
            path.strip_prefix(&scope)
                .ok()
                .map(|rel| (scope.components().count(), rel))
        })
        .max_by_key(|(depth, _)| *depth)
        .map(|(_, rel)| rel);
    globset::escape(&glob_path(relative.unwrap_or(&path)))
}
