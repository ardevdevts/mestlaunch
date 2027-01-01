use std::borrow::Cow;

use rune::Tx;

use crate::core::ActionCommand;
use crate::core::settings::EmojiSkinTone;
use crate::features::emoji::{
    ALL_EMOJIS, EMOJI_CATEGORIES, EmojiFilter, emoji_matches, find_emoji_by_shortcode,
    search_catalog,
};
use crate::ui;

use super::{ActionLevel, ActionPanelState, EmojiItem, EmojiSection, PaletteView};

pub(super) const EMOJI_TARGET_CELL_WIDTH: f32 = 98.0;
pub(super) const EMOJI_GRID_GAP: f32 = 6.0;
pub(super) const EMOJI_GRID_PADDING: f32 = 12.0;
pub(super) const EMOJI_CELL_HEIGHT: f32 = 78.0;
pub(super) const EMOJI_SECTION_HEADER_HEIGHT: f32 = 32.0;

#[derive(Clone, Copy, Debug)]
pub(super) enum EmojiGridRow {
    SectionHeader { title: &'static str, len: usize },
    Cells { start: usize, count: usize },
}

pub(super) fn emoji_columns_for_width(window_width: f32) -> usize {
    let available = (window_width - ui::sp(EMOJI_GRID_PADDING * 2.0)).max(1.0);
    let target = ui::sp(EMOJI_TARGET_CELL_WIDTH);
    let gap = ui::sp(EMOJI_GRID_GAP);
    (((available + gap) / (target + gap)).floor() as usize).clamp(4, 10)
}

fn query_is_empty(query: &str) -> bool {
    let trimmed = query.trim();
    trimmed.is_empty() || trimmed == ":"
}

impl PaletteView {
    pub(super) fn open_emoji_view(&mut self, tx: &mut Tx) {
        if !self.visible {
            self.prepare_window_show();
            let foreground = crate::platform::foreground_window();
            if crate::platform::foreground_app_name().is_some() {
                self.previous_foreground = foreground;
            }
            self.app_handle.open();
            self.visible = true;
        }
        self.emoji_open = true;
        self.clipboard_open = false;
        self.release_clipboard_preview();
        self.clipboard_filter_open = false;
        self.files_open = false;
        self.emoji_filter_open = false;
        self.emoji_skin_open = false;
        self.action_panel = None;
        self.modal = None;
        self.open_select = None;
        self.query.clear();
        self.search_input.replace_text("");
        self.emoji_filter = EmojiFilter::All;
        self.emoji_filter_selected = 0;
        self.emoji_selected = 0;
        tx.set_title("Emoji Picker");
        self.refresh_emoji_items();
        self.sync_compact_layout(tx);
        tx.focus("search-input", false);
    }

    pub(super) fn close_emoji_view(&mut self, tx: &mut Tx) {
        self.emoji_open = false;
        self.emoji_filter_open = false;
        self.emoji_skin_open = false;
        self.query.clear();
        self.search_input.replace_text("");
        tx.set_title("Mestlauch");
        self.selected = 0;
        self.refresh_results();
        self.sync_compact_layout(tx);
        tx.focus("search-input", false);
    }

    pub(super) fn emoji_escape(&mut self, tx: &mut Tx) {
        if self.emoji_filter_open {
            self.emoji_filter_open = false;
        } else if self.emoji_skin_open {
            self.emoji_skin_open = false;
        } else if !self.query.is_empty() {
            self.query.clear();
            self.search_input.replace_text("");
            self.emoji_selected = 0;
            self.refresh_emoji_items();
            self.scroll_emoji_to_top(tx);
        } else {
            self.close_emoji_view(tx);
        }
    }

    pub(super) fn emoji_columns(&self) -> usize {
        emoji_columns_for_width(ui::sp(self.core.settings.window_width))
    }

    pub(super) fn emoji_grid_rows(&self) -> Vec<EmojiGridRow> {
        let columns = self.emoji_columns().max(1);
        let mut rows = Vec::new();
        for section in &self.emoji_sections {
            let end = (section.start + section.len).min(self.emoji_items.len());
            if section.start >= end {
                continue;
            }
            let len = end - section.start;
            rows.push(EmojiGridRow::SectionHeader {
                title: section.title,
                len,
            });
            let mut offset = section.start;
            while offset < end {
                let count = (end - offset).min(columns);
                rows.push(EmojiGridRow::Cells {
                    start: offset,
                    count,
                });
                offset += count;
            }
        }
        rows
    }

    pub(super) fn scroll_emoji_selection_into_view(&self, tx: &mut Tx) {
        let columns = self.emoji_columns().max(1);
        let mut next_row = 0usize;
        for section in &self.emoji_sections {
            let end = (section.start + section.len).min(self.emoji_items.len());
            if section.start >= end {
                continue;
            }
            let len = end - section.start;
            next_row += 1; // section header row
            if self.emoji_selected >= section.start && self.emoji_selected < end {
                let offset = self.emoji_selected - section.start;
                let row = next_row + offset / columns;
                tx.scroll_into_view(format!("emoji-row-{row}"));
                return;
            }
            next_row += len.div_ceil(columns);
        }
    }

    pub(super) fn scroll_emoji_to_top(&self, tx: &mut Tx) {
        if !self.emoji_grid_rows().is_empty() {
            tx.scroll_into_view("emoji-row-0");
        }
    }

    fn build_emoji_items(&self) -> (Vec<EmojiItem>, Vec<EmojiSection>) {
        let skin = self.core.settings.emoji_skin_tone;
        let query = self.query.trim().to_string();
        let mut items = Vec::new();
        let mut sections = Vec::new();
        let push_def = |items: &mut Vec<EmojiItem>, def_index: usize| {
            let def = &ALL_EMOJIS[def_index];
            items.push(EmojiItem {
                def_index,
                glyph: Cow::Borrowed(def.glyph(skin)),
                recent: false,
            });
        };

        match self.emoji_filter {
            EmojiFilter::Recent => {
                let mut recent = Vec::new();
                for entry in &self.core.emoji_history.entries {
                    let Some((def_index, def)) = find_emoji_by_shortcode(&entry.shortcode) else {
                        continue;
                    };
                    if !emoji_matches(def, &query) {
                        continue;
                    }
                    recent.push(EmojiItem {
                        def_index,
                        glyph: Cow::Owned(entry.glyph.clone()),
                        recent: true,
                    });
                }
                if !recent.is_empty() {
                    sections.push(EmojiSection {
                        title: "Recently Used",
                        start: 0,
                        len: recent.len(),
                    });
                }
                items = recent;
            }
            EmojiFilter::Category(category) => {
                let indices = search_catalog(&query, Some(category));
                for def_index in indices {
                    push_def(&mut items, def_index);
                }
                if !items.is_empty() {
                    sections.push(EmojiSection {
                        title: category.title(),
                        start: 0,
                        len: items.len(),
                    });
                }
            }
            EmojiFilter::All => {
                if query_is_empty(&query) {
                    let recent: Vec<EmojiItem> = self
                        .core
                        .emoji_history
                        .entries
                        .iter()
                        .filter_map(|entry| {
                            let (def_index, _) = find_emoji_by_shortcode(&entry.shortcode)?;
                            Some(EmojiItem {
                                def_index,
                                glyph: Cow::Owned(entry.glyph.clone()),
                                recent: true,
                            })
                        })
                        .collect();
                    if !recent.is_empty() {
                        sections.push(EmojiSection {
                            title: "Recently Used",
                            start: 0,
                            len: recent.len(),
                        });
                        items.extend(recent);
                    }
                    for category in EMOJI_CATEGORIES {
                        let start = items.len();
                        for (def_index, def) in ALL_EMOJIS.iter().enumerate() {
                            if def.category == category {
                                push_def(&mut items, def_index);
                            }
                        }
                        let len = items.len() - start;
                        if len > 0 {
                            sections.push(EmojiSection {
                                title: category.title(),
                                start,
                                len,
                            });
                        }
                    }
                } else {
                    let indices = search_catalog(&query, None);
                    let start = items.len();
                    for def_index in indices {
                        push_def(&mut items, def_index);
                    }
                    let len = items.len() - start;
                    if len > 0 {
                        sections.push(EmojiSection {
                            title: "Results",
                            start,
                            len,
                        });
                    }
                }
            }
        }
        (items, sections)
    }

    fn clamp_emoji_selection(&mut self) {
        if self.emoji_items.is_empty() {
            self.emoji_selected = 0;
        } else if self.emoji_selected >= self.emoji_items.len() {
            self.emoji_selected = self.emoji_items.len() - 1;
        }
    }

    pub(super) fn refresh_emoji_items(&mut self) {
        let (items, sections) = self.build_emoji_items();
        self.emoji_items = items;
        self.emoji_sections = sections;
        self.clamp_emoji_selection();
    }

    pub(super) fn refresh_emoji_items_preserving_selection(&mut self) {
        let previous = self
            .emoji_items
            .get(self.emoji_selected)
            .map(|item| item.def().shortcode.to_string());
        let (items, sections) = self.build_emoji_items();
        self.emoji_items = items;
        self.emoji_sections = sections;
        if let Some(shortcode) = previous {
            if let Some(index) = self
                .emoji_items
                .iter()
                .position(|item| item.def().shortcode == shortcode)
            {
                self.emoji_selected = index;
                return;
            }
        }
        self.clamp_emoji_selection();
    }

    pub(super) fn update_emoji_query(&mut self) {
        self.emoji_selected = 0;
        self.refresh_emoji_items();
    }

    pub(super) fn emoji_selected_item(&self) -> Option<EmojiItem> {
        self.emoji_items.get(self.emoji_selected).cloned()
    }

    pub(super) fn move_emoji_selection(&mut self, delta: isize, tx: &mut Tx) {
        let len = self.emoji_items.len();
        if len == 0 {
            return;
        }
        let next = (self.emoji_selected as isize + delta).clamp(0, len as isize - 1) as usize;
        if next != self.emoji_selected {
            self.emoji_selected = next;
            self.scroll_emoji_selection_into_view(tx);
        }
    }

    pub(super) fn move_emoji_selection_vertical(&mut self, delta: isize, tx: &mut Tx) {
        let len = self.emoji_items.len();
        if len == 0 {
            return;
        }
        let columns = self.emoji_columns().max(1);
        let current = self.emoji_selected.min(len - 1);
        let section_index = self
            .emoji_sections
            .iter()
            .position(|section| current >= section.start && current < section.start + section.len);
        let next = if delta > 0 {
            if let Some(index) = section_index {
                let section = &self.emoji_sections[index];
                let offset = current - section.start;
                if offset + columns < section.len {
                    Some(current + columns)
                } else {
                    self.emoji_sections
                        .get(index + 1)
                        .map(|next_section| next_section.start)
                }
            } else {
                Some((current + columns).min(len - 1))
            }
        } else if let Some(index) = section_index {
            let section = &self.emoji_sections[index];
            let offset = current - section.start;
            if offset >= columns {
                Some(current - columns)
            } else if index > 0 {
                let previous = &self.emoji_sections[index - 1];
                // Stay in the same visual column when the previous section has one.
                let wanted_column = offset % columns;
                let row_count = previous.len.div_ceil(columns);
                let row_start = previous.start + (row_count - 1) * columns;
                Some((row_start + wanted_column).min(previous.start + previous.len - 1))
            } else {
                None
            }
        } else {
            Some(current.saturating_sub(columns))
        };
        let Some(next) = next else {
            return;
        };
        if next != self.emoji_selected && next < len {
            self.emoji_selected = next;
            self.scroll_emoji_selection_into_view(tx);
        }
    }

    pub(super) fn confirm_emoji_selection(&mut self, tx: &mut Tx) {
        let Some(item) = self.emoji_selected_item() else {
            return;
        };
        let actions = self.core.emoji_actions_for(item.def(), &item.glyph);
        let Some(primary) = actions.into_iter().find(|action| action.primary) else {
            return;
        };
        self.execute_action(primary.command, tx);
    }

    pub(super) fn copy_emoji_selection(&mut self, tx: &mut Tx) {
        let Some(item) = self.emoji_selected_item() else {
            return;
        };
        self.execute_action(
            ActionCommand::EmojiCopy {
                glyph: item.glyph.to_string(),
                shortcode: item.def().shortcode.to_string(),
            },
            tx,
        );
    }

    pub(super) fn open_emoji_action_panel(&mut self, tx: &mut Tx) {
        let Some(item) = self.emoji_selected_item() else {
            return;
        };
        let actions = self.core.emoji_actions_for(item.def(), &item.glyph);
        self.action_panel = Some(ActionPanelState {
            levels: vec![ActionLevel {
                title: format!("{} {}", item.glyph, item.def().name),
                actions,
            }],
            selected: 0,
            query: String::new(),
        });
        self.action_search_input.replace_text("");
        tx.focus_when_shown("action-search-input", false);
    }

    pub(super) fn set_emoji_filter(&mut self, filter: EmojiFilter) {
        self.emoji_filter = filter;
        self.emoji_filter_open = false;
        self.emoji_selected = 0;
        self.refresh_emoji_items();
    }

    pub(super) fn toggle_emoji_filter_dropdown(&mut self) {
        self.emoji_filter_open = !self.emoji_filter_open;
        if self.emoji_filter_open {
            self.emoji_skin_open = false;
            self.emoji_filter_selected = EmojiFilter::ALL
                .iter()
                .position(|filter| *filter == self.emoji_filter)
                .unwrap_or(0);
        }
    }

    pub(super) fn move_emoji_filter_selection(&mut self, delta: isize) {
        let count = EmojiFilter::ALL.len() as isize;
        let next = (self.emoji_filter_selected as isize + delta).rem_euclid(count) as usize;
        self.emoji_filter_selected = next;
    }

    pub(super) fn apply_emoji_filter_selection(&mut self) {
        let filter = EmojiFilter::ALL
            .get(self.emoji_filter_selected)
            .copied()
            .unwrap_or(EmojiFilter::All);
        self.set_emoji_filter(filter);
    }

    pub(super) fn toggle_emoji_skin_dropdown(&mut self) {
        self.emoji_skin_open = !self.emoji_skin_open;
        if self.emoji_skin_open {
            self.emoji_filter_open = false;
            self.emoji_skin_selected = EmojiSkinTone::ALL
                .iter()
                .position(|tone| *tone == self.core.settings.emoji_skin_tone)
                .unwrap_or(0);
        }
    }

    pub(super) fn move_emoji_skin_selection(&mut self, delta: isize) {
        let count = EmojiSkinTone::ALL.len() as isize;
        let next = (self.emoji_skin_selected as isize + delta).rem_euclid(count) as usize;
        self.emoji_skin_selected = next;
    }

    pub(super) fn apply_emoji_skin_selection(&mut self, tx: &mut Tx) {
        let tone = EmojiSkinTone::ALL
            .get(self.emoji_skin_selected)
            .copied()
            .unwrap_or_default();
        self.emoji_skin_open = false;
        self.execute_action(ActionCommand::EmojiSetSkinTone(tone), tx);
    }
}
