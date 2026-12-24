use std::sync::Arc;
use std::time::Instant;

use gpui_kit::*;

use crate::app::now_secs;
use crate::core::clipboard::{ClipboardFilter, ClipboardItem, ClipboardKind};
use crate::core::settings::ClipboardPrimaryAction;
use crate::core::{ActionCommand, Entry, EntryKind, EntryPayload};
use crate::platform;

use super::actions::sections_from_actions;
use super::{ActionLevel, ActionPanelState, ClipboardRow, PaletteView};

impl PaletteView {
    pub(super) fn open_clipboard_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.visible {
            self.show(window, cx);
        }
        self.clipboard_open = true;
        self.clipboard_filter_open = false;
        self.action_panel = None;
        self.modal = None;
        self.query.clear();
        self.clipboard_filter = ClipboardFilter::All;
        self.search_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_placeholder("Type to filter entries...", window, cx);
        });
        window.set_window_title("Clipboard History");
        self.clipboard_selected = 0;
        self.refresh_clipboard_items();
        self.focus_search(window, cx);
        cx.notify();
    }

    pub(super) fn close_clipboard_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clipboard_open = false;
        self.clipboard_filter_open = false;
        self.query.clear();
        self.search_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_placeholder("Search for apps and commands...", window, cx);
        });
        window.set_window_title("Mestlauch");
        self.selected = 0;
        self.refresh_results();
        self.focus_search(window, cx);
        cx.notify();
    }

    pub(super) fn clipboard_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.clipboard_filter_open {
            self.clipboard_filter_open = false;
            cx.notify();
        } else if !self.query.is_empty() {
            self.query.clear();
            self.search_input
                .update(cx, |state, cx| state.set_value("", window, cx));
            self.clipboard_selected = 0;
            self.refresh_clipboard_items();
            cx.notify();
        } else {
            self.close_clipboard_view(window, cx);
        }
    }

    pub(super) fn capture_clipboard_now(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.core.settings.clipboard_enabled {
            return;
        }
        if self
            .clipboard_suppress_until
            .map(|until| Instant::now() < until)
            .unwrap_or(false)
        {
            return;
        }
        let ignore_confidential = self.core.settings.clipboard_ignore_confidential;
        let payload = match platform::read_clipboard(ignore_confidential) {
            Ok(Some(payload)) => payload,
            Ok(None) => return,
            Err(error) => {
                eprintln!("mestlauch: failed to read clipboard: {error}");
                return;
            }
        };
        let source_app = platform::foreground_app_name();
        let now = now_secs();
        if self.core.capture_clipboard(payload, source_app, now) {
            if self.clipboard_open {
                self.refresh_clipboard_items();
            }
            cx.notify();
        }
    }

    pub(super) fn refresh_clipboard_items(&mut self) {
        let selected_id = self
            .clipboard_items
            .get(self.clipboard_selected)
            .map(|item| item.id.clone());
        self.clipboard_items = self
            .core
            .clipboard
            .filtered(&self.query, self.clipboard_filter);
        if let Some(id) = selected_id {
            if let Some(index) = self
                .clipboard_items
                .iter()
                .position(|item| item.id == id)
            {
                self.clipboard_selected = index;
            } else if self.clipboard_items.is_empty() {
                self.clipboard_selected = 0;
            } else if self.clipboard_selected >= self.clipboard_items.len() {
                self.clipboard_selected = self.clipboard_items.len() - 1;
            }
        } else if self.clipboard_items.is_empty() {
            self.clipboard_selected = 0;
        } else if self.clipboard_selected >= self.clipboard_items.len() {
            self.clipboard_selected = self.clipboard_items.len() - 1;
        }
        self.clipboard_rows.clear();
        let pinned: Vec<usize> = self
            .clipboard_items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.pinned)
            .map(|(index, _)| index)
            .collect();
        let recent: Vec<usize> = self
            .clipboard_items
            .iter()
            .enumerate()
            .filter(|(_, item)| !item.pinned)
            .map(|(index, _)| index)
            .collect();
        if !pinned.is_empty() {
            self.clipboard_rows.push(ClipboardRow::Header { title: "Pinned" });
            for index in pinned {
                self.clipboard_rows.push(ClipboardRow::Item { index });
            }
        }
        if !recent.is_empty() {
            self.clipboard_rows
                .push(ClipboardRow::Header { title: "Most recent" });
            for index in recent {
                self.clipboard_rows.push(ClipboardRow::Item { index });
            }
        }
        self.load_clipboard_thumbs();
        self.load_clipboard_preview_image();
        if !self.clipboard_items.is_empty() {
            let row = self.clipboard_row_for_item(self.clipboard_selected);
            self.clipboard_scroll_handle.scroll_to_item(row);
        }
    }

    pub(super) fn clipboard_row_for_item(&self, item_index: usize) -> usize {
        self.clipboard_rows
            .iter()
            .position(|row| matches!(row, ClipboardRow::Item { index } if *index == item_index))
            .unwrap_or(0)
    }

    pub(super) fn load_clipboard_thumbs(&mut self) {
        for item in &self.clipboard_items {
            let Some(file) = item.thumb_file.as_deref() else {
                continue;
            };
            if self.clipboard_thumbs.contains_key(file) {
                continue;
            }
            if let Some(bytes) = crate::storage::load_clipboard_image(file) {
                self.clipboard_thumbs
                    .insert(file.to_string(), Arc::new(bytes));
            }
        }
    }

    pub(super) fn load_clipboard_preview_image(&mut self) {
        let Some(item) = self.clipboard_items.get(self.clipboard_selected) else {
            self.clipboard_preview_image = None;
            return;
        };
        if item.kind != ClipboardKind::Image {
            self.clipboard_preview_image = None;
            return;
        }
        if self
            .clipboard_preview_image
            .as_ref()
            .map(|(id, _)| id == &item.id)
            .unwrap_or(false)
        {
            return;
        }
        let bytes = item
            .image_file
            .as_deref()
            .and_then(crate::storage::load_clipboard_image);
        self.clipboard_preview_image = bytes.map(|bytes| (item.id.clone(), Arc::new(bytes)));
    }

    pub(super) fn clipboard_selected_item(&self) -> Option<ClipboardItem> {
        self.clipboard_items.get(self.clipboard_selected).cloned()
    }

    pub(super) fn move_clipboard_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.clipboard_items.is_empty() {
            return;
        }
        let next = (self.clipboard_selected as isize + delta)
            .clamp(0, self.clipboard_items.len() as isize - 1) as usize;
        if next != self.clipboard_selected {
            self.clipboard_selected = next;
            self.load_clipboard_preview_image();
            let row = self.clipboard_row_for_item(next);
            self.clipboard_scroll_handle.scroll_to_item(row);
            cx.notify();
        }
    }

    pub(super) fn set_clipboard_filter(&mut self, filter: ClipboardFilter, cx: &mut Context<Self>) {
        self.clipboard_filter = filter;
        self.clipboard_filter_open = false;
        self.clipboard_selected = 0;
        self.refresh_clipboard_items();
        cx.notify();
    }

    pub(super) fn toggle_clipboard_filter_dropdown(&mut self, cx: &mut Context<Self>) {
        self.clipboard_filter_open = !self.clipboard_filter_open;
        if self.clipboard_filter_open {
            self.clipboard_filter_selected = ClipboardFilter::ALL
                .iter()
                .position(|filter| *filter == self.clipboard_filter)
                .unwrap_or(0);
        }
        cx.notify();
    }

    pub(super) fn move_clipboard_filter_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let count = ClipboardFilter::ALL.len() as isize;
        let next = (self.clipboard_filter_selected as isize + delta).rem_euclid(count) as usize;
        if next != self.clipboard_filter_selected {
            self.clipboard_filter_selected = next;
            cx.notify();
        }
    }

    pub(super) fn apply_clipboard_filter_selection(&mut self, cx: &mut Context<Self>) {
        let filter = ClipboardFilter::ALL
            .get(self.clipboard_filter_selected)
            .copied()
            .unwrap_or(ClipboardFilter::All);
        self.set_clipboard_filter(filter, cx);
    }

    pub(super) fn confirm_clipboard_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        let actions = self.core.clipboard_actions_for(&item);
        let Some(primary) = actions.into_iter().find(|action| action.primary) else {
            return;
        };
        self.execute_action(primary.command, window, cx);
    }

    pub(super) fn copy_clipboard_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.execute_selected_clipboard_action(window, cx, ActionCommand::ClipboardCopy);
    }

    pub(super) fn paste_clipboard_plain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.execute_selected_clipboard_action(window, cx, ActionCommand::ClipboardPastePlain);
    }

    pub(super) fn toggle_clipboard_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.execute_selected_clipboard_action(window, cx, ActionCommand::ClipboardTogglePin);
    }

    pub(super) fn delete_clipboard_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.execute_selected_clipboard_action(window, cx, ActionCommand::ClipboardDelete);
    }

    pub(super) fn clear_clipboard_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.execute_action(ActionCommand::ClipboardClearAll, window, cx);
    }

    pub(super) fn open_clipboard_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.execute_selected_clipboard_action(window, cx, |id| ActionCommand::ClipboardRename {
            id,
            name: String::new(),
        });
    }

    fn execute_selected_clipboard_action(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(String) -> ActionCommand,
    ) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        self.execute_action(action(item.id), window, cx);
    }

    pub(super) fn open_clipboard_action_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        let actions = self.core.clipboard_actions_for(&item);
        let sections = sections_from_actions(actions);
        let thumb = item
            .thumb_file
            .as_deref()
            .and_then(|file| self.clipboard_thumbs.get(file).cloned());
        let entry = Entry::new(
            format!("clip:{}", item.id),
            item.display_title(),
            EntryKind::Command,
            item.icon(),
            EntryPayload::Command {
                command_id: String::new(),
            },
        )
        .subtitle(item.preview_text())
        .icon_png(thumb.map(|bytes| bytes.as_ref().clone()));
        self.action_panel = Some(ActionPanelState {
            entry,
            kind_label: item.kind_label().to_string(),
            levels: vec![ActionLevel {
                title: item.display_title(),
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

    pub(super) fn set_clipboard_enabled(
        &mut self,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.clipboard_enabled = enabled;
        self.core.save();
        if enabled {
            self.capture_clipboard_now(window, cx);
        }
        cx.notify();
    }

    pub(super) fn set_clipboard_retention(&mut self, days: u32, cx: &mut Context<Self>) {
        self.core.settings.clipboard_retention_days = days;
        self.core.save();
        self.prune_clipboard_now(cx);
    }

    pub(super) fn set_clipboard_max_items(&mut self, max_items: usize, cx: &mut Context<Self>) {
        self.core.settings.clipboard_max_items = max_items.clamp(10, 2000);
        self.core.save();
        self.prune_clipboard_now(cx);
    }

    pub(super) fn prune_clipboard_now(&mut self, cx: &mut Context<Self>) {
        let removed = self.core.prune_clipboard_now(now_secs());
        if removed > 0 {
            self.refresh_clipboard_items();
        }
        cx.notify();
    }

    pub(super) fn set_clipboard_capture_images(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.core.settings.clipboard_capture_images = enabled;
        self.core.save();
        cx.notify();
    }

    pub(super) fn set_clipboard_ignore_confidential(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.core.settings.clipboard_ignore_confidential = enabled;
        self.core.save();
        cx.notify();
    }

    pub(super) fn set_clipboard_prefer_plain_text(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.core.settings.clipboard_prefer_plain_text = enabled;
        self.core.save();
        cx.notify();
    }

    pub(super) fn set_clipboard_primary_action(
        &mut self,
        action: ClipboardPrimaryAction,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.clipboard_primary_action = action;
        self.core.save();
        cx.notify();
    }

    pub(super) fn add_ignored_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let app = self
            .clipboard_ignore_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if app.is_empty() {
            return;
        }
        if !self.core.settings.is_app_ignored(&app) {
            self.core.settings.clipboard_ignored_apps.push(app);
            self.core.save();
        }
        self.clipboard_ignore_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    pub(super) fn remove_ignored_app(&mut self, app: &str, cx: &mut Context<Self>) {
        self.core
            .settings
            .clipboard_ignored_apps
            .retain(|ignored| !ignored.eq_ignore_ascii_case(app));
        self.core.save();
        cx.notify();
    }

    pub(super) fn clear_clipboard_from_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.core.clear_clipboard();
        self.refresh_clipboard_items();
        self.show_toast(format!("Cleared {count} clipboard items"), window, cx);
        cx.notify();
    }
}
