use std::sync::mpsc;

use crate::core::file_actions::validate_file_name;
use crate::core::{ActionCommand, Entry, EntryPayload};
use crate::features::files::exclude_pattern_for;
use crate::features::web_search;
use crate::platform;

use super::clipboard::cleanup_clipboard_files;
use super::{AppCore, Effect, FileMutationResult};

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
            ActionCommand::RevealFilePath(path) => match platform::reveal_path(path) {
                Ok(()) => {
                    self.record_recent_use(path);
                    vec![
                        Effect::RefreshEntries,
                        Effect::Toast(format!("Opened in {}", platform::file_manager_name())),
                    ]
                }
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
                self.settings.cleared_hotkeys.insert(preference_key.clone());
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
            ActionCommand::EmojiPaste { glyph, shortcode } => {
                match platform::copy_to_clipboard(glyph) {
                    Ok(()) => {
                        self.record_emoji_use(shortcode, glyph);
                        vec![Effect::RefreshEmoji, Effect::PasteIntoPrevious]
                    }
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::EmojiCopy { glyph, shortcode } => {
                match platform::copy_to_clipboard(glyph) {
                    Ok(()) => {
                        self.record_emoji_use(shortcode, glyph);
                        vec![
                            Effect::RefreshEmoji,
                            Effect::Toast("Copied emoji to clipboard".to_string()),
                        ]
                    }
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::EmojiSetSkinTone(tone) => {
                self.settings.emoji_skin_tone = *tone;
                self.save();
                vec![
                    Effect::RefreshEmoji,
                    Effect::Toast(format!("Skin tone: {}", tone.label())),
                ]
            }
            ActionCommand::EmojiClearRecent => {
                self.clear_emoji_history();
                vec![
                    Effect::RefreshEmoji,
                    Effect::Toast("Cleared recently used emoji".to_string()),
                ]
            }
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
                    self.record_recent_use(path);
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
                    if index.started() {
                        index.rescan(&self.settings);
                    } else {
                        index.apply_settings(&self.settings);
                    }
                }
                vec![
                    Effect::RefreshEntries,
                    Effect::Toast("File search reset to defaults".to_string()),
                ]
            }
            ActionCommand::CopyFile(path) => match platform::copy_file_to_clipboard(path) {
                Ok(()) => vec![Effect::Toast("Copied file to clipboard".to_string())],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::OpenInTerminal(path) => match platform::open_in_terminal(path) {
                Ok(()) => {
                    self.record_recent_use(path);
                    vec![
                        Effect::RefreshEntries,
                        Effect::Toast("Opened in Terminal".to_string()),
                    ]
                }
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::RunAsAdmin(path) => match platform::run_as_admin(path) {
                Ok(()) => {
                    self.record_recent_use(path);
                    vec![
                        Effect::RefreshEntries,
                        Effect::Toast("Launched as administrator".to_string()),
                    ]
                }
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::RenameFile { path, new_name } => {
                if let Err(error) = validate_file_name(new_name, cfg!(windows)) {
                    return vec![Effect::Toast(error)];
                }
                if let Some(parent) = path.parent() {
                    let target = parent.join(new_name);
                    if &target != path && target.exists() {
                        return vec![Effect::Toast(format!("'{new_name}' already exists"))];
                    }
                }
                let old = path.clone();
                let new_name = new_name.to_string();
                let sender = self.file_action_tx.clone();
                self.spawn_file_mutation(sender, move || match platform::rename_file(&old, &new_name) {
                    Ok(target) => FileMutationResult::Renamed { from: old, to: target },
                    Err(error) => FileMutationResult::Failed(error),
                })
            }
            ActionCommand::RecyclePath(path) => {
                let target = path.clone();
                let sender = self.file_action_tx.clone();
                self.spawn_file_mutation(sender, move || match platform::recycle_path(&target) {
                    Ok(()) => FileMutationResult::Recycled(target),
                    Err(error) => FileMutationResult::Failed(error),
                })
            }
            ActionCommand::DuplicateFile(path) => {
                let source = path.clone();
                let sender = self.file_action_tx.clone();
                self.spawn_file_mutation(sender, move || match platform::duplicate_file(&source) {
                    Ok(target) => FileMutationResult::Duplicated {
                        source: source.clone(),
                        target,
                    },
                    Err(error) => FileMutationResult::Failed(error),
                })
            }
            ActionCommand::PreviewFile(path) => match platform::preview_file(path) {
                Ok(()) => {
                    self.record_recent_use(path);
                    vec![Effect::ClosePalette]
                }
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::PopToRoot => Vec::new(),
            ActionCommand::Quit => vec![Effect::Quit],
        }
    }

    /// Runs a disk mutation off the UI thread and reports the result back
    /// through the channel drained in `PaletteView::poll`. If no channel or
    /// worker is available, executes inline so the action is never silently lost.
    fn spawn_file_mutation(
        &self,
        sender: Option<mpsc::Sender<FileMutationResult>>,
        job: impl FnOnce() -> FileMutationResult + Send + 'static,
    ) -> Vec<Effect> {
        let Some(sender) = sender else {
            eprintln!("mestlauch: file action channel is not connected");
            return vec![Effect::Toast("Could not run file action".to_string())];
        };
        if std::thread::Builder::new()
            .name("mestlauch-files-action".into())
            .spawn(move || {
                let _ = sender.send(job());
            })
            .is_err()
        {
            eprintln!("mestlauch: could not start file action worker");
            return vec![Effect::Toast("Could not run file action".to_string())];
        }
        Vec::new()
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

    fn record_recent_use(&self, path: &std::path::Path) {
        if let Some(index) = self.files_index() {
            index.record_recent_open(path);
        }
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
