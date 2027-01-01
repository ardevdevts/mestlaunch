use std::time::{Duration, Instant};

use rune::Tx;

use crate::app::now_secs;
use crate::core::fuzzy::match_query;
use crate::core::hotkey::HotkeyTarget;
use crate::core::{ActionCommand, ActionSpec, EntryPayload};

use super::{ActionLevel, ActionPanelState, ModalState, PaletteView};

impl ActionPanelState {
    pub(super) fn current_level(&self) -> &ActionLevel {
        self.levels.last().expect("action panel always has a level")
    }

    pub(super) fn filtered_actions(&self) -> Vec<ActionSpec> {
        let query = self.query.trim();
        if query.is_empty() {
            return self.current_level().actions.clone();
        }
        self.current_level()
            .actions
            .iter()
            .filter(|action| match_query(query, &action.title).is_some())
            .cloned()
            .collect()
    }

    pub(super) fn clamp(&mut self) {
        let count = self.filtered_actions().len();
        if count == 0 {
            self.selected = 0;
        } else if self.selected >= count {
            self.selected = count - 1;
        }
    }
}

impl PaletteView {
    pub(super) fn move_selection(&mut self, delta: isize, tx: &mut Tx) {
        if self.flat_entries.is_empty() {
            return;
        }
        let next = (self.selected as isize + delta)
            .clamp(0, self.flat_entries.len() as isize - 1) as usize;
        if next != self.selected {
            self.selected = next;
            self.scroll_selected_into_view(tx);
        }
    }

    pub(super) fn toggle_favorite_selection(&mut self, tx: &mut Tx) {
        if let Some(entry) = self
            .flat_entries
            .get(self.selected)
            .map(|ranked| ranked.entry.clone())
        {
            if !entry.is_query_driven() {
                let action = ActionCommand::ToggleFavorite {
                    preference_key: entry.preference_key,
                };
                let now = now_secs();
                let effects = self.core.execute(&action, &self.query, now);
                self.apply_effects(effects, tx);
            }
        }
    }

    pub(super) fn reveal_selected_application(&mut self, tx: &mut Tx) {
        if let Some(entry) = self
            .flat_entries
            .get(self.selected)
            .map(|ranked| ranked.entry.clone())
        {
            if let EntryPayload::Application { path } = entry.payload {
                let now = now_secs();
                let effects = self
                    .core
                    .execute(&ActionCommand::RevealPath(path), &self.query, now);
                self.apply_effects(effects, tx);
            }
        }
    }

    pub(super) fn set_search_query(&mut self, value: String, tx: &mut Tx) {
        self.search_input.replace_text(value.clone());
        self.query = value;
        self.selected = 0;
        self.action_panel = None;
        self.refresh_results();
        self.sync_compact_layout(tx);
        tx.focus("search-input", false);
    }

    pub(super) fn open_calculator_history(&mut self, tx: &mut Tx) {
        self.action_panel = None;
        self.modal = Some(ModalState::CalculatorHistory { selected: 0 });
        self.sync_compact_layout(tx);
    }

    pub(super) fn close_calculator_history(&mut self, tx: &mut Tx) {
        self.modal = None;
        self.sync_compact_layout(tx);
        tx.focus("search-input", false);
    }

    pub(super) fn move_calculator_history_selection(&mut self, delta: isize) {
        let count = self.core.calculator_history.entries.len();
        let Some(ModalState::CalculatorHistory { selected }) = self.modal.as_mut() else {
            return;
        };
        if count == 0 {
            *selected = 0;
        } else {
            *selected = (*selected as isize + delta).clamp(0, count as isize - 1) as usize;
        }
    }

    pub(super) fn confirm_calculator_history(&mut self, tx: &mut Tx) {
        let Some(ModalState::CalculatorHistory { selected }) = self.modal.clone() else {
            return;
        };
        let Some(entry) = self.core.calculator_history.entries.get(selected).cloned() else {
            return;
        };
        self.modal = None;
        let now = now_secs();
        let effects = self.core.execute(
            &ActionCommand::CalculatorCopy {
                expression: entry.expression,
                answer: entry.answer,
                raw: entry.raw,
            },
            &self.query,
            now,
        );
        self.apply_effects(effects, tx);
        tx.focus("search-input", false);
    }

    pub(super) fn put_calculator_history_in_search(&mut self, tx: &mut Tx) {
        let Some(ModalState::CalculatorHistory { selected }) = self.modal.clone() else {
            return;
        };
        let Some(entry) = self.core.calculator_history.entries.get(selected).cloned() else {
            return;
        };
        self.modal = None;
        let now = now_secs();
        let effects = self.core.execute(
            &ActionCommand::CalculatorPutInSearch {
                expression: entry.expression,
                answer: entry.answer,
                raw: entry.raw,
            },
            &self.query,
            now,
        );
        self.apply_effects(effects, tx);
    }

    pub(super) fn clear_calculator_history(&mut self, tx: &mut Tx) {
        self.core.clear_calculator_history();
        if let Some(ModalState::CalculatorHistory { selected }) = self.modal.as_mut() {
            *selected = 0;
        }
        self.show_toast("History cleared".to_string(), tx);
    }

    pub(super) fn delete_calculator_history_entry(&mut self, tx: &mut Tx) {
        let Some(ModalState::CalculatorHistory { selected }) = self.modal.clone() else {
            return;
        };
        if self.core.remove_calculator_history(selected) {
            let count = self.core.calculator_history.entries.len();
            if let Some(ModalState::CalculatorHistory { selected }) = self.modal.as_mut() {
                if count == 0 {
                    *selected = 0;
                } else if *selected >= count {
                    *selected = count - 1;
                }
            }
            self.show_toast("Removed from history".to_string(), tx);
        }
    }

    fn selected_calculator(&self) -> Option<(String, String, String, Option<String>, bool)> {
        let entry = self.flat_entries.get(self.selected)?.entry.clone();
        match entry.payload {
            EntryPayload::Calculator {
                expression,
                answer,
                raw,
                swap_query,
                can_chain,
            } => Some((expression, answer, raw, swap_query, can_chain)),
            _ => None,
        }
    }

    pub(super) fn calculator_put_in_search(&mut self, tx: &mut Tx) -> bool {
        let Some((expression, answer, raw, _, can_chain)) = self.selected_calculator() else {
            return false;
        };
        if !can_chain {
            return false;
        }
        self.execute_action(
            ActionCommand::CalculatorPutInSearch {
                expression,
                answer,
                raw,
            },
            tx,
        );
        true
    }

    pub(super) fn calculator_copy_calculation(&mut self, tx: &mut Tx) -> bool {
        let Some((expression, answer, raw, _, _)) = self.selected_calculator() else {
            return false;
        };
        self.execute_action(
            ActionCommand::CalculatorCopyCalculation {
                expression,
                answer,
                raw,
            },
            tx,
        );
        true
    }

    pub(super) fn calculator_copy_unformatted(&mut self, tx: &mut Tx) -> bool {
        let Some((expression, answer, raw, _, _)) = self.selected_calculator() else {
            return false;
        };
        self.execute_action(
            ActionCommand::CalculatorCopyUnformatted {
                expression,
                answer,
                raw,
            },
            tx,
        );
        true
    }

    pub(super) fn confirm_selected(&mut self, tx: &mut Tx) {
        let Some(entry) = self
            .flat_entries
            .get(self.selected)
            .map(|ranked| ranked.entry.clone())
        else {
            return;
        };
        let now = now_secs();
        let actions = self.core.actions_for(&entry, now);
        let Some(primary) = actions.into_iter().find(|action| action.primary) else {
            return;
        };
        self.execute_action(primary.command, tx);
    }

    pub(super) fn move_action_selection(&mut self, delta: isize, tx: &mut Tx) {
        let next = {
            let Some(panel) = self.action_panel.as_mut() else {
                return;
            };
            let count = panel.filtered_actions().len();
            if count == 0 {
                return;
            }
            let next = (panel.selected as isize + delta).clamp(0, count as isize - 1) as usize;
            if next == panel.selected {
                return;
            }
            panel.selected = next;
            next
        };
        tx.scroll_into_view(format!("action-row-{next}"));
    }

    pub(super) fn open_action_panel(&mut self, tx: &mut Tx) {
        let Some(entry) = self
            .flat_entries
            .get(self.selected)
            .map(|ranked| ranked.entry.clone())
        else {
            return;
        };
        let now = now_secs();
        let actions = self.core.actions_for(&entry, now);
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

    pub(super) fn close_action_panel(&mut self, tx: &mut Tx) {
        self.action_panel = None;
        tx.focus("search-input", false);
    }

    pub(super) fn action_panel_back(&mut self, tx: &mut Tx) {
        let Some(panel) = self.action_panel.as_mut() else {
            return;
        };
        if panel.levels.len() > 1 {
            panel.levels.pop();
            panel.selected = 0;
            panel.query.clear();
            self.action_search_input.replace_text("");
            tx.focus("action-search-input", false);
        } else {
            self.close_action_panel(tx);
        }
    }

    pub(super) fn confirm_action_panel(&mut self, tx: &mut Tx) {
        let action = {
            let Some(panel) = self.action_panel.as_mut() else {
                return;
            };
            let actions = panel.filtered_actions();
            let Some(action) = actions.get(panel.selected).cloned() else {
                return;
            };
            if !action.children.is_empty() {
                panel.levels.push(ActionLevel {
                    title: action.title.clone(),
                    actions: action.children,
                });
                panel.selected = 0;
                panel.query.clear();
                self.action_search_input.replace_text("");
                tx.focus("action-search-input", false);
                return;
            }
            action
        };
        self.execute_action(action.command, tx);
        if (self.clipboard_open || self.emoji_open || self.files_open) && self.modal.is_none() {
            self.action_panel = None;
            tx.focus("search-input", false);
        }
    }

    pub(super) fn execute_action(&mut self, action: ActionCommand, tx: &mut Tx) {
        match action {
            ActionCommand::SetHotkey {
                preference_key,
                title,
            } => {
                self.action_panel = None;
                self.modal = Some(ModalState::HotkeyRecorder {
                    target: HotkeyTarget::OpenEntry(preference_key),
                    title,
                    conflict: None,
                });
            }
            ActionCommand::SetAlias {
                preference_key,
                title,
            } => {
                self.action_panel = None;
                let existing = self
                    .core
                    .settings
                    .aliases
                    .get(&preference_key)
                    .cloned()
                    .unwrap_or_default();
                self.alias_input.replace_text(existing);
                self.modal = Some(ModalState::AliasInput {
                    preference_key,
                    title,
                });
                tx.focus_when_shown("alias-input", false);
            }
            ActionCommand::CalculatorShowHistory => {
                self.open_calculator_history(tx);
            }
            ActionCommand::ClipboardRename { id, name } if name.is_empty() => {
                self.action_panel = None;
                let title = self
                    .core
                    .clipboard
                    .get(&id)
                    .map(|item| item.display_title())
                    .unwrap_or_default();
                let existing = self
                    .core
                    .clipboard
                    .get(&id)
                    .and_then(|item| item.custom_name.clone())
                    .unwrap_or_default();
                self.clipboard_rename_input.replace_text(existing);
                self.modal = Some(ModalState::ClipboardRename { id, title });
                tx.focus_when_shown("clipboard-rename-input", false);
            }
            ActionCommand::RenameFile { path, new_name } if new_name.is_empty() => {
                let title = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                self.action_panel = None;
                self.file_rename_input.replace_text(title.clone());
                self.modal = Some(ModalState::FileRename {
                    path,
                    title,
                    error: None,
                });
                tx.focus_when_shown("file-rename-input", false);
            }
            ActionCommand::RecyclePath(path) => {
                let title = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                self.action_panel = None;
                self.modal = Some(ModalState::RecycleConfirm { path, title });
                tx.focus("search-input", false);
            }
            other => {
                if matches!(
                    other,
                    ActionCommand::ClipboardPaste(_)
                        | ActionCommand::ClipboardCopy(_)
                        | ActionCommand::ClipboardPastePlain(_)
                        | ActionCommand::EmojiPaste { .. }
                        | ActionCommand::EmojiCopy { .. }
                ) {
                    self.clipboard_suppress_until =
                        Some(Instant::now() + Duration::from_millis(600));
                }
                let now = now_secs();
                let effects = self.core.execute(&other, &self.query, now);
                self.apply_effects(effects, tx);
            }
        }
    }

    pub(super) fn open_launcher_hotkey_recorder(&mut self) {
        self.modal = Some(ModalState::HotkeyRecorder {
            target: HotkeyTarget::ToggleLauncher,
            title: "Open Launcher".to_string(),
            conflict: None,
        });
    }
}
