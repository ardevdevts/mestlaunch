use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::app::now_secs;
use crate::core::fuzzy::match_query;
use crate::core::hotkey::HotkeyTarget;
use crate::core::{ActionCommand, ActionSpec, EntryPayload};

use super::{ActionLevel, ActionPanelState, ActionSection, ModalState, PaletteView};

impl ActionPanelState {
    pub(super) fn current_level(&self) -> &ActionLevel {
        self.levels.last().expect("action panel always has a level")
    }

    pub(super) fn filtered_sections(&self) -> Vec<ActionSection> {
        let query = self.query.trim();
        if query.is_empty() {
            return self.current_level().sections.clone();
        }
        let mut sections = Vec::new();
        for section in &self.current_level().sections {
            let actions: Vec<ActionSpec> = section
                .actions
                .iter()
                .filter(|action| match_query(query, &action.title).is_some())
                .cloned()
                .collect();
            if !actions.is_empty() {
                sections.push(ActionSection {
                    title: section.title.clone(),
                    actions,
                });
            }
        }
        sections
    }

    pub(super) fn flat_actions(&self) -> Vec<ActionSpec> {
        self.filtered_sections()
            .into_iter()
            .flat_map(|section| section.actions)
            .collect()
    }

    pub(super) fn clamp(&mut self) {
        let count = self.flat_actions().len();
        if count == 0 {
            self.selected = 0;
        } else if self.selected >= count {
            self.selected = count - 1;
        }
    }
}


pub(super) fn sections_from_actions(actions: Vec<ActionSpec>) -> Vec<ActionSection> {
    let mut sections: Vec<ActionSection> = Vec::new();
    for action in actions {
        if let Some(section) = sections
            .iter_mut()
            .find(|section| section.title == action.section)
        {
            section.actions.push(action);
        } else {
            sections.push(ActionSection {
                title: action.section.clone(),
                actions: vec![action],
            });
        }
    }
    sections
}

impl PaletteView {
    pub(super) fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.flat_entries.is_empty() {
            return;
        }
        let next = (self.selected as isize + delta)
            .clamp(0, self.flat_entries.len() as isize - 1) as usize;
        if next != self.selected {
            self.selected = next;
            self.scroll_to_selected();
            cx.notify();
        }
    }

    pub(super) fn toggle_favorite_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                self.apply_effects(effects, window, cx);
            }
        }
    }

    pub(super) fn reveal_selected_application(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                self.apply_effects(effects, window, cx);
            }
        }
    }

    pub(super) fn set_search_query(
        &mut self,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.query = value.clone();
        self.search_input.update(cx, |state, cx| {
            state.set_value(value, window, cx);
            state.focus(window, cx);
        });
        self.selected = 0;
        self.action_panel = None;
        self.refresh_results();
        self.sync_compact_layout(window, cx);
        cx.notify();
    }

    pub(super) fn open_calculator_history(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.action_panel = None;
        self.modal = Some(ModalState::CalculatorHistory { selected: 0 });
        self.sync_compact_layout(window, cx);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    pub(super) fn close_calculator_history(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.modal = None;
        self.sync_compact_layout(window, cx);
        self.focus_search(window, cx);
        cx.notify();
    }

    pub(super) fn move_calculator_history_selection(
        &mut self,
        delta: isize,
        cx: &mut Context<Self>,
    ) {
        let count = self.core.calculator_history.entries.len();
        let Some(ModalState::CalculatorHistory { selected }) = self.modal.as_mut() else {
            return;
        };
        if count == 0 {
            *selected = 0;
        } else {
            *selected = (*selected as isize + delta).clamp(0, count as isize - 1) as usize;
        }
        cx.notify();
    }

    pub(super) fn confirm_calculator_history(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        self.apply_effects(effects, window, cx);
        self.focus_search(window, cx);
        cx.notify();
    }

    pub(super) fn put_calculator_history_in_search(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        self.apply_effects(effects, window, cx);
        cx.notify();
    }

    pub(super) fn clear_calculator_history(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.clear_calculator_history();
        if let Some(ModalState::CalculatorHistory { selected }) = self.modal.as_mut() {
            *selected = 0;
        }
        self.show_toast("History cleared".to_string(), window, cx);
        cx.notify();
    }

    pub(super) fn delete_calculator_history_entry(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
            self.show_toast("Removed from history".to_string(), window, cx);
        }
        cx.notify();
    }

    fn selected_calculator(
        &self,
    ) -> Option<(String, String, String, Option<String>, bool)> {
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

    pub(super) fn calculator_put_in_search(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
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
            window,
            cx,
        );
        true
    }

    pub(super) fn calculator_copy_calculation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((expression, answer, raw, _, _)) = self.selected_calculator() else {
            return false;
        };
        self.execute_action(
            ActionCommand::CalculatorCopyCalculation {
                expression,
                answer,
                raw,
            },
            window,
            cx,
        );
        true
    }

    pub(super) fn calculator_copy_unformatted(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((expression, answer, raw, _, _)) = self.selected_calculator() else {
            return false;
        };
        self.execute_action(
            ActionCommand::CalculatorCopyUnformatted {
                expression,
                answer,
                raw,
            },
            window,
            cx,
        );
        true
    }

    pub(super) fn confirm_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        self.execute_action(primary.command, window, cx);
    }

    pub(super) fn move_action_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let next = {
            let Some(panel) = self.action_panel.as_mut() else {
                return;
            };
            let count = panel.flat_actions().len();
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
        let child_index = self.action_child_index(next);
        self.action_scroll_handle.scroll_to_item(child_index);
        cx.notify();
    }

    pub(super) fn action_child_index(&self, action_index: usize) -> usize {
        let Some(panel) = self.action_panel.as_ref() else {
            return 0;
        };
        let mut child_index = 0usize;
        let mut seen_actions = 0usize;
        for (section_index, section) in panel.filtered_sections().into_iter().enumerate() {
            if section_index > 0 {
                child_index += 1;
            }
            for _ in section.actions {
                if seen_actions == action_index {
                    return child_index;
                }
                seen_actions += 1;
                child_index += 1;
            }
        }
        child_index
    }

    pub(super) fn open_action_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self
            .flat_entries
            .get(self.selected)
            .map(|ranked| ranked.entry.clone())
        else {
            return;
        };
        let now = now_secs();
        let actions = self.core.actions_for(&entry, now);
        let sections = sections_from_actions(actions);
        self.action_panel = Some(ActionPanelState {
            levels: vec![ActionLevel {
                title: entry.name.clone(),
                sections,
            }],
            selected: 0,
            query: String::new(),
        });
        self.action_search_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.action_search_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    pub(super) fn close_action_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.action_panel = None;
        self.focus_search(window, cx);
        cx.notify();
    }

    pub(super) fn action_panel_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = self.action_panel.as_mut() else {
            return;
        };
        if panel.levels.len() > 1 {
            panel.levels.pop();
            panel.selected = 0;
            panel.query.clear();
            self.action_search_input
                .update(cx, |state, cx| state.set_value("", window, cx));
            self.action_search_input
                .update(cx, |state, cx| state.focus(window, cx));
            cx.notify();
        } else {
            self.close_action_panel(window, cx);
        }
    }

    pub(super) fn confirm_action_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let action = {
            let Some(panel) = self.action_panel.as_mut() else {
                return;
            };
            let actions = panel.flat_actions();
            let Some(action) = actions.get(panel.selected).cloned() else {
                return;
            };
            if !action.children.is_empty() {
                let sections = sections_from_actions(action.children);
                panel.levels.push(ActionLevel {
                    title: action.title.clone(),
                    sections,
                });
                panel.selected = 0;
                panel.query.clear();
                self.action_search_input
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.action_search_input
                    .update(cx, |state, cx| state.focus(window, cx));
                cx.notify();
                return;
            }
            action
        };
        self.execute_action(action.command, window, cx);
        if self.clipboard_open && self.modal.is_none() {
            self.action_panel = None;
            self.focus_search(window, cx);
            cx.notify();
        }
    }

    pub(super) fn execute_action(
        &mut self,
        action: ActionCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
                cx.notify();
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
                self.alias_input
                    .update(cx, |state, cx| state.set_value(existing, window, cx));
                self.alias_input
                    .update(cx, |state, cx| state.focus(window, cx));
                self.modal = Some(ModalState::AliasInput {
                    preference_key,
                    title,
                });
                cx.notify();
            }
            ActionCommand::CalculatorShowHistory => {
                self.open_calculator_history(window, cx);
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
                self.clipboard_rename_input
                    .update(cx, |state, cx| state.set_value(existing, window, cx));
                self.clipboard_rename_input
                    .update(cx, |state, cx| state.focus(window, cx));
                self.modal = Some(ModalState::ClipboardRename { id, title });
                cx.notify();
            }
            other => {
                if matches!(
                    other,
                    ActionCommand::ClipboardPaste(_)
                        | ActionCommand::ClipboardCopy(_)
                        | ActionCommand::ClipboardPastePlain(_)
                ) {
                    self.clipboard_suppress_until =
                        Some(Instant::now() + Duration::from_millis(600));
                }
                let now = now_secs();
                let effects = self.core.execute(&other, &self.query, now);
                self.apply_effects(effects, window, cx);
            }
        }
    }

    pub(super) fn open_launcher_hotkey_recorder(&mut self, cx: &mut Context<Self>) {
        self.modal = Some(ModalState::HotkeyRecorder {
            target: HotkeyTarget::ToggleLauncher,
            title: "Open Launcher".to_string(),
            conflict: None,
        });
        cx.notify();
    }
}
