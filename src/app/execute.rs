use crate::core::{ActionCommand, Entry, EntryPayload};
use crate::features::files::exclude_pattern_for;
use crate::features::web_search;
use crate::platform;

use super::clipboard::cleanup_clipboard_files;
use super::{AppCore, Effect};

impl AppCore {
    pub fn execute(&mut self, action: &ActionCommand, query: &str, now: f64) -> Vec<Effect> {
        match action {
            ActionCommand::OpenEntry(entry_id) => {
                let Some(entry) = self.entry_by_id(entry_id) else {
                    return vec![Effect::Toast("Entry is no longer available".to_string())];
                };
                self.record_open(&entry, query, now);
                match entry.payload.clone() {
                    EntryPayload::Application { path } => match platform::open_path(&path) {
                        Ok(()) => vec![Effect::ClosePalette],
                        Err(error) => vec![Effect::Toast(error)],
                    },
                    EntryPayload::Command { command_id } => {
                        self.run_command(&command_id, query, now)
                    }
                    EntryPayload::SystemAction { action } => {
                        match platform::run_system_action(action) {
                            Ok(()) => vec![Effect::ClosePalette],
                            Err(error) => vec![Effect::Toast(error)],
                        }
                    }
                    EntryPayload::File { path, .. } => {
                        self.execute(&ActionCommand::OpenFile(path), query, now)
                    }
                    EntryPayload::QueryResult { action } => self.execute(&action, query, now),
                    EntryPayload::Calculator {
                        expression,
                        answer,
                        raw,
                        ..
                    } => self.execute(
                        &ActionCommand::CalculatorCopy {
                            expression,
                            answer,
                            raw,
                        },
                        query,
                        now,
                    ),
                }
            }
            ActionCommand::RunCommand(command_id) => self.run_command(command_id, query, now),
            ActionCommand::OpenApplication(path) => match platform::open_path(path) {
                Ok(()) => vec![Effect::ClosePalette],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::RevealPath(path) => match platform::reveal_path(path) {
                Ok(()) => vec![Effect::Toast(format!(
                    "Opened in {}",
                    platform::file_manager_name()
                ))],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::OpenUrl(url) => match platform::open_url(url) {
                Ok(()) => vec![Effect::ClosePalette],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::WebSearch(query) => {
                match platform::open_url(&web_search::search_url(query)) {
                    Ok(()) => vec![Effect::ClosePalette],
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::CopyText(text) => match platform::copy_to_clipboard(text) {
                Ok(()) => vec![Effect::Toast("Copied to clipboard".to_string())],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::SystemAction(kind) => match platform::run_system_action(*kind) {
                Ok(()) => vec![Effect::ClosePalette],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::SetAlias { .. } | ActionCommand::SetHotkey { .. } => Vec::new(),
            ActionCommand::ClearAlias { preference_key } => {
                self.settings.aliases.remove(preference_key);
                self.save();
                vec![Effect::Toast("Alias removed".to_string())]
            }
            ActionCommand::ClearHotkey { preference_key } => {
                self.settings.entry_hotkeys.remove(preference_key);
                self.save();
                vec![
                    Effect::RefreshHotkeys,
                    Effect::Toast("Hotkey removed".to_string()),
                ]
            }
            ActionCommand::ToggleFavorite { preference_key } => {
                self.settings.toggle_favorite(preference_key);
                let favorite = self.settings.is_favorite(preference_key);
                self.save();
                vec![Effect::Toast(if favorite {
                    "Added to Favorites".to_string()
                } else {
                    "Removed from Favorites".to_string()
                })]
            }
            ActionCommand::ToggleDisabled { preference_key } => {
                self.settings.toggle_disabled(preference_key);
                let disabled = self.settings.disabled_entries.contains(preference_key);
                self.save();
                vec![
                    Effect::RefreshHotkeys,
                    Effect::Toast(if disabled {
                        "Disabled".to_string()
                    } else {
                        "Enabled".to_string()
                    }),
                ]
            }
            ActionCommand::ResetRanking { preference_key } => {
                self.settings.frecency.reset(preference_key);
                self.save();
                vec![Effect::Toast("Ranking reset".to_string())]
            }
            ActionCommand::RefreshApplications => {
                for feature in &mut self.features {
                    feature.refresh();
                }
                vec![
                    Effect::RefreshEntries,
                    Effect::Toast("Applications refreshed".to_string()),
                ]
            }
            ActionCommand::ClipboardPaste(id) => {
                let Some(item) = self.clipboard.get(id).cloned() else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                let plain = self.settings.clipboard_prefer_plain_text;
                let Some(payload) = self.clipboard_payload_for(&item, plain) else {
                    return vec![Effect::Toast(
                        "Could not restore clipboard item".to_string(),
                    )];
                };
                match platform::write_clipboard(&payload) {
                    Ok(()) => {
                        self.bump_clipboard_item(id, now, false);
                        vec![Effect::PasteIntoPrevious]
                    }
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::ClipboardCopy(id) => {
                let Some(item) = self.clipboard.get(id).cloned() else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                let Some(payload) = self.clipboard_payload_for(&item, false) else {
                    return vec![Effect::Toast(
                        "Could not restore clipboard item".to_string(),
                    )];
                };
                match platform::write_clipboard(&payload) {
                    Ok(()) => {
                        self.bump_clipboard_item(id, now, true);
                        vec![Effect::Toast("Copied to clipboard".to_string())]
                    }
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::ClipboardPastePlain(id) => {
                let Some(item) = self.clipboard.get(id).cloned() else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                let Some(payload) = self.clipboard_payload_for(&item, true) else {
                    return vec![Effect::Toast(
                        "Could not restore clipboard item".to_string(),
                    )];
                };
                match platform::write_clipboard(&payload) {
                    Ok(()) => {
                        self.bump_clipboard_item(id, now, false);
                        vec![Effect::PasteIntoPrevious]
                    }
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::ClipboardTogglePin(id) => {
                let Some(pinned) = self.clipboard.toggle_pin(id) else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                self.save_clipboard();
                vec![
                    Effect::RefreshClipboard,
                    Effect::Toast(if pinned {
                        "Pinned".to_string()
                    } else {
                        "Unpinned".to_string()
                    }),
                ]
            }
            ActionCommand::ClipboardDelete(id) => {
                let Some(item) = self.clipboard.remove(id) else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                cleanup_clipboard_files(&item);
                self.save_clipboard();
                vec![
                    Effect::RefreshClipboard,
                    Effect::Toast("Deleted".to_string()),
                ]
            }
            ActionCommand::ClipboardDeleteOlder { minutes } => {
                let cutoff = now - (*minutes as f64) * 60.0;
                let removed = self.clipboard.delete_older_than(cutoff);
                for item in &removed {
                    cleanup_clipboard_files(item);
                }
                self.save_clipboard();
                vec![
                    Effect::RefreshClipboard,
                    Effect::Toast(format!("Deleted {} entries", removed.len())),
                ]
            }
            ActionCommand::ClipboardClearAll => {
                let removed = self.clipboard.clear();
                for item in &removed {
                    cleanup_clipboard_files(item);
                }
                self.save_clipboard();
                vec![
                    Effect::RefreshClipboard,
                    Effect::Toast("Clipboard history cleared".to_string()),
                ]
            }
            ActionCommand::ClipboardSaveToFile(id) => {
                let Some(item) = self.clipboard.get(id).cloned() else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                match self.export_clipboard_item(&item) {
                    Ok(path) => vec![Effect::Toast(format!("Saved to {}", path.display()))],
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::ClipboardRename { id, name } => {
                if self.clipboard.rename(id, name) {
                    self.save_clipboard();
                    vec![
                        Effect::RefreshClipboard,
                        Effect::Toast("Renamed".to_string()),
                    ]
                } else {
                    vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )]
                }
            }
            ActionCommand::ClipboardOpenLink(url) => match platform::open_url(url) {
                Ok(()) => vec![Effect::ClosePalette],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::ClipboardRevealFile(path) => {
                match platform::reveal_path(std::path::Path::new(path)) {
                    Ok(()) => vec![Effect::Toast(format!(
                        "Opened in {}",
                        platform::file_manager_name()
                    ))],
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::CalculatorCopy {
                expression,
                answer,
                raw,
            } => {
                self.record_calculation(expression, answer, raw);
                match platform::copy_to_clipboard(answer) {
                    Ok(()) => vec![Effect::Toast("Copied to clipboard".to_string())],
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::CalculatorPutInSearch {
                expression,
                answer,
                raw,
            } => {
                self.record_calculation(expression, answer, raw);
                vec![Effect::SetQuery(answer.clone())]
            }
            ActionCommand::CalculatorCopyCalculation {
                expression,
                answer,
                raw,
            } => {
                self.record_calculation(expression, answer, raw);
                let text = format!("{expression} = {answer}");
                match platform::copy_to_clipboard(&text) {
                    Ok(()) => vec![Effect::Toast("Copied calculation".to_string())],
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::CalculatorCopyUnformatted {
                expression,
                answer,
                raw,
            } => {
                self.record_calculation(expression, answer, raw);
                match platform::copy_to_clipboard(raw) {
                    Ok(()) => vec![Effect::Toast("Copied unformatted answer".to_string())],
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::CalculatorSwapUnits { query } => vec![Effect::SetQuery(query.clone())],
            ActionCommand::CalculatorShowHistory => vec![Effect::OpenCalculatorHistory],
            ActionCommand::CalculatorRefreshCurrencies => {
                if crate::runtime::is_agent() {
                    vec![Effect::Toast(
                        "Currency refresh is disabled in agent mode".to_string(),
                    )]
                } else {
                    self.refresh_currency_rates();
                    vec![Effect::Toast("Refreshing currency rates…".to_string())]
                }
            }
            ActionCommand::OpenFile(path) => match platform::open_path(path) {
                Ok(()) => {
                    if let Some(index) = self.files_index() {
                        index.record_recent_open(path);
                    }
                    vec![Effect::ClosePalette]
                }
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::ExcludeFromIndex(path) => {
                let pattern = exclude_pattern_for(path, &self.settings.files_scopes);
                if !self.settings.files_ignore_patterns.contains(&pattern) {
                    self.settings.files_ignore_patterns.push(pattern);
                }
                self.save();
                if let Some(index) = self.files_index() {
                    index.rescan(&self.settings);
                }
                vec![
                    Effect::RefreshEntries,
                    Effect::Toast("Excluded from index".to_string()),
                ]
            }
            ActionCommand::IndexFiles => {
                if let Some(index) = self.files_index() {
                    index.rescan(&self.settings);
                    vec![
                        Effect::RefreshEntries,
                        Effect::Toast("Indexing files…".to_string()),
                    ]
                } else {
                    Vec::new()
                }
            }
            ActionCommand::StopIndexing => {
                if let Some(index) = self.files_index() {
                    index.cancel();
                    vec![Effect::Toast("Indexing stopped".to_string())]
                } else {
                    Vec::new()
                }
            }
            ActionCommand::ResetFileSearch => {
                self.settings.reset_files_settings();
                self.save();
                if let Some(index) = self.files_index() {
                    index.rescan(&self.settings);
                }
                vec![
                    Effect::RefreshEntries,
                    Effect::Toast("File search reset to defaults".to_string()),
                ]
            }
            // Remaining file actions and modals are implemented in PER-89.
            ActionCommand::CopyFile(_)
            | ActionCommand::OpenInTerminal(_)
            | ActionCommand::RunAsAdmin(_)
            | ActionCommand::RenameFile { .. }
            | ActionCommand::RecyclePath(_)
            | ActionCommand::DuplicateFile(_)
            | ActionCommand::PreviewFile(_) => Vec::new(),
            ActionCommand::PopToRoot => Vec::new(),
            ActionCommand::Quit => vec![Effect::Quit],
        }
    }

    fn run_command(&mut self, command_id: &str, query: &str, now: f64) -> Vec<Effect> {
        let Some(command) = self.command_by_id(command_id) else {
            return vec![Effect::Toast("Command is no longer available".to_string())];
        };
        if let Some(view) = command.view {
            return vec![Effect::OpenView(view)];
        }
        if let Some(action) = command.action {
            return self.execute(&action, query, now);
        }
        Vec::new()
    }

    fn record_open(&mut self, entry: &Entry, query: &str, now: f64) {
        if entry.is_query_driven() {
            return;
        }
        self.settings
            .frecency
            .record(&entry.preference_key, query, now);
        self.save();
    }
}
