use std::time::Instant;

use rune::Tx;

use crate::app::now_secs;
use crate::core::clipboard::{ClipboardFilter, ClipboardItem, ClipboardKind};
use crate::core::settings::ClipboardPrimaryAction;
use crate::core::ActionCommand;
use crate::platform;

use super::{ActionLevel, ActionPanelState, ClipboardRow, PaletteView, decode_png_to_pixels};

impl PaletteView {
    pub(super) fn open_clipboard_view(&mut self, tx: &mut Tx) {
        if !self.visible {
            self.prepare_window_show();
            self.app_handle.open();
            self.visible = true;
        }
        self.clipboard_open = true;
        self.emoji_open = false;
        self.emoji_filter_open = false;
        self.emoji_skin_open = false;
        self.files_open = false;
        self.clipboard_filter_open = false;
        self.action_panel = None;
        self.modal = None;
        self.open_select = None;
        self.query.clear();
        self.clipboard_filter = ClipboardFilter::All;
        self.search_input.replace_text("");
        tx.set_title("Clipboard History");
        self.clipboard_selected = 0;
        self.refresh_clipboard_items();
        self.sync_compact_layout(tx);
        tx.focus("search-input", false);
    }

    pub(super) fn close_clipboard_view(&mut self, tx: &mut Tx) {
        self.clipboard_open = false;
        self.clipboard_filter_open = false;
        self.query.clear();
        self.search_input.replace_text("");
        tx.set_title("Mestlauch");
        self.selected = 0;
        self.refresh_results();
        self.sync_compact_layout(tx);
        tx.focus("search-input", false);
    }

    pub(super) fn clipboard_escape(&mut self, tx: &mut Tx) {
        if self.clipboard_filter_open {
            self.clipboard_filter_open = false;
        } else if !self.query.is_empty() {
            self.query.clear();
            self.search_input.replace_text("");
            self.clipboard_selected = 0;
            self.refresh_clipboard_items();
        } else {
            self.close_clipboard_view(tx);
        }
    }

    pub(super) fn capture_clipboard_now(&mut self, _tx: &mut Tx) {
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
        if platform::consume_self_write(&payload) {
            return;
        }
        let source_app = platform::foreground_app_name();
        let now = now_secs();
        if self.core.capture_clipboard(payload, source_app, now) && self.clipboard_open {
            self.refresh_clipboard_items();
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
            self.clipboard_rows
                .push(ClipboardRow::Header { title: "Pinned" });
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
    }

    pub(super) fn load_clipboard_thumbs(&mut self) {
        let files: Vec<String> = self
            .clipboard_items
            .iter()
            .filter_map(|item| item.thumb_file.clone())
            .collect();
        for file in files {
            if self.clipboard_thumbs.contains_key(&file) {
                continue;
            }
            if let Some(bytes) = crate::storage::load_clipboard_image(&file) {
                if let Some(pixels) = decode_png_to_pixels(&bytes) {
                    self.clipboard_thumbs.insert(file, pixels);
                }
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
        let pixels = item
            .image_file
            .as_deref()
            .and_then(crate::storage::load_clipboard_image)
            .and_then(|bytes| decode_png_to_pixels(&bytes));
        self.clipboard_preview_image = pixels.map(|pixels| (item.id.clone(), pixels));
    }

    pub(super) fn clipboard_selected_item(&self) -> Option<ClipboardItem> {
        self.clipboard_items.get(self.clipboard_selected).cloned()
    }

    pub(super) fn move_clipboard_selection(&mut self, delta: isize, tx: &mut Tx) {
        if self.clipboard_items.is_empty() {
            return;
        }
        let next = (self.clipboard_selected as isize + delta)
            .clamp(0, self.clipboard_items.len() as isize - 1) as usize;
        if next != self.clipboard_selected {
            self.clipboard_selected = next;
            self.load_clipboard_preview_image();
            tx.scroll_into_view(format!("clipboard-row-{next}"));
        }
    }

    pub(super) fn set_clipboard_filter(&mut self, filter: ClipboardFilter) {
        self.clipboard_filter = filter;
        self.clipboard_filter_open = false;
        self.clipboard_selected = 0;
        self.refresh_clipboard_items();
    }

    pub(super) fn toggle_clipboard_filter_dropdown(&mut self) {
        self.clipboard_filter_open = !self.clipboard_filter_open;
        if self.clipboard_filter_open {
            self.clipboard_filter_selected = ClipboardFilter::ALL
                .iter()
                .position(|filter| *filter == self.clipboard_filter)
                .unwrap_or(0);
        }
    }

    pub(super) fn move_clipboard_filter_selection(&mut self, delta: isize) {
        let count = ClipboardFilter::ALL.len() as isize;
        let next = (self.clipboard_filter_selected as isize + delta).rem_euclid(count) as usize;
        self.clipboard_filter_selected = next;
    }

    pub(super) fn apply_clipboard_filter_selection(&mut self) {
        let filter = ClipboardFilter::ALL
            .get(self.clipboard_filter_selected)
            .copied()
            .unwrap_or(ClipboardFilter::All);
        self.set_clipboard_filter(filter);
    }

    pub(super) fn confirm_clipboard_selection(&mut self, tx: &mut Tx) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        let actions = self.core.clipboard_actions_for(&item);
        let Some(primary) = actions.into_iter().find(|action| action.primary) else {
            return;
        };
        self.execute_action(primary.command, tx);
    }

    pub(super) fn copy_clipboard_selection(&mut self, tx: &mut Tx) {
        self.execute_selected_clipboard_action(tx, ActionCommand::ClipboardCopy);
    }

    pub(super) fn paste_clipboard_plain(&mut self, tx: &mut Tx) {
        self.execute_selected_clipboard_action(tx, ActionCommand::ClipboardPastePlain);
    }

    pub(super) fn toggle_clipboard_pin(&mut self, tx: &mut Tx) {
        self.execute_selected_clipboard_action(tx, ActionCommand::ClipboardTogglePin);
    }

    pub(super) fn delete_clipboard_selection(&mut self, tx: &mut Tx) {
        self.execute_selected_clipboard_action(tx, ActionCommand::ClipboardDelete);
    }

    pub(super) fn clear_clipboard_history(&mut self, tx: &mut Tx) {
        self.execute_action(ActionCommand::ClipboardClearAll, tx);
    }

    pub(super) fn open_clipboard_rename(&mut self, tx: &mut Tx) {
        self.execute_selected_clipboard_action(tx, |id| ActionCommand::ClipboardRename {
            id,
            name: String::new(),
        });
    }

    fn execute_selected_clipboard_action(
        &mut self,
        tx: &mut Tx,
        action: impl FnOnce(String) -> ActionCommand,
    ) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        self.execute_action(action(item.id), tx);
    }

    pub(super) fn open_clipboard_action_panel(&mut self, tx: &mut Tx) {
        let Some(item) = self.clipboard_selected_item() else {
            return;
        };
        let actions = self.core.clipboard_actions_for(&item);
        self.action_panel = Some(ActionPanelState {
            levels: vec![ActionLevel {
                title: item.display_title(),
                actions,
            }],
            selected: 0,
            query: String::new(),
        });
        self.action_search_input.replace_text("");
        tx.focus_when_shown("action-search-input", false);
    }

    pub(super) fn set_clipboard_enabled(&mut self, enabled: bool, tx: &mut Tx) {
        self.core.settings.clipboard_enabled = enabled;
        self.core.save();
        if enabled {
            self.capture_clipboard_now(tx);
        }
    }

    pub(super) fn set_clipboard_retention(&mut self, days: u32) {
        self.core.settings.clipboard_retention_days = days;
        self.core.save();
        self.prune_clipboard_now();
    }

    pub(super) fn set_clipboard_max_items(&mut self, max_items: usize) {
        self.core.settings.clipboard_max_items = max_items.clamp(10, 2000);
        self.core.save();
        self.prune_clipboard_now();
    }

    pub(super) fn prune_clipboard_now(&mut self) {
        let removed = self.core.prune_clipboard_now(now_secs());
        if removed > 0 {
            self.refresh_clipboard_items();
        }
    }

    pub(super) fn set_clipboard_capture_images(&mut self, enabled: bool) {
        self.core.settings.clipboard_capture_images = enabled;
        self.core.save();
    }

    pub(super) fn set_clipboard_ignore_confidential(&mut self, enabled: bool) {
        self.core.settings.clipboard_ignore_confidential = enabled;
        self.core.save();
    }

    pub(super) fn set_clipboard_prefer_plain_text(&mut self, enabled: bool) {
        self.core.settings.clipboard_prefer_plain_text = enabled;
        self.core.save();
    }

    pub(super) fn set_clipboard_primary_action(&mut self, action: ClipboardPrimaryAction) {
        self.core.settings.clipboard_primary_action = action;
        self.core.save();
    }

    pub(super) fn add_ignored_app(&mut self) {
        let app = self.clipboard_ignore_input.text.trim().to_string();
        if app.is_empty() {
            return;
        }
        if !self.core.settings.is_app_ignored(&app) {
            self.core.settings.clipboard_ignored_apps.push(app);
            self.core.save();
        }
        self.clipboard_ignore_input.replace_text("");
    }

    pub(super) fn remove_ignored_app(&mut self, app: &str) {
        self.core
            .settings
            .clipboard_ignored_apps
            .retain(|ignored| !ignored.eq_ignore_ascii_case(app));
        self.core.save();
    }

    pub(super) fn clear_clipboard_from_settings(&mut self, tx: &mut Tx) {
        let count = self.core.clear_clipboard();
        self.refresh_clipboard_items();
        self.show_toast(format!("Cleared {count} clipboard items"), tx);
    }
}
