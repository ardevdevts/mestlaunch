use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::hotkey::HotkeyTarget;
use crate::core::{EntryPayload, Icon as CoreIcon};
use crate::ui::{FOOTER_HEIGHT, PaletteTheme, RADIUS_LG, RADIUS_MD, RADIUS_SM, ROW_HEIGHT, sp};

use super::super::{ModalState, PaletteRow, PaletteView};
use super::widgets::{
    action_icon, action_panel_header_icon, action_section_icon, entry_icon, inline_core_icon,
    inline_icon, kbd_chip, panel_icon, search_box, section_header_icon,
};

impl PaletteView {
    pub(super) fn render_results(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        if self.rows.is_empty() {
            return v_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap_2()
                .p_4()
                .child(inline_icon(IconName::Search, theme.subtle))
                .child(
                    Label::new("No results")
                        .text_sm()
                        .text_color(theme.muted),
                )
                .into_any_element();
        }
        let mut children: Vec<AnyElement> = Vec::new();
        for row in &self.rows {
            match row {
                PaletteRow::Header { title } => {
                    children.push(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .pt_3()
                            .pb_2()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .child(section_header_icon(title, &theme))
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(theme.muted)
                                    .child(*title),
                            )
                            .into_any_element(),
                    );
                }
                PaletteRow::Entry { entry_index } => {
                    children.push(self.render_entry_row(*entry_index, cx));
                }
            }
        }
        div()
            .id("results-list")
            .flex()
            .flex_col()
            .px_3()
            .pb(sp(FOOTER_HEIGHT))
            .gap_1()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .children(children)
            .test_support()
            .into_any_element()
    }

    pub(super) fn render_entry_row(&self, entry_index: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(ranked) = self.flat_entries.get(entry_index) else {
            return div().into_any_element();
        };
        let entry = &ranked.entry;
        let selected = entry_index == self.selected;
        let theme = PaletteTheme::dark();
        if let EntryPayload::Calculator {
            expression, answer, ..
        } = &entry.payload
        {
            return div()
                .id(("entry-row", entry_index))
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .h(sp(ROW_HEIGHT))
                .px_2()
                .whitespace_nowrap()
                .flex_shrink_0()
                .rounded(sp(RADIUS_MD))
                .cursor_pointer()
                .when(selected, |this| this.bg(theme.row_selected))
                .hover(|style| style.bg(theme.row_hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.selected = entry_index;
                    this.confirm_selected(window, cx);
                }))
                .child(entry_icon(entry, &theme))
                .child(
                    Label::new(expression.clone())
                        .text_sm()
                        .text_color(theme.muted)
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                )
                .child(
                    Label::new(answer.clone())
                        .text_sm()
                        .font_semibold()
                        .text_color(theme.foreground)
                        .whitespace_nowrap()
                        .flex_shrink_0(),
                )
                .test_support()
                .into_any_element();
        }
        let alias = self
            .core
            .settings
            .aliases
            .get(&entry.preference_key)
            .cloned();
        let hotkey = self
            .core
            .settings
            .entry_hotkeys
            .get(&entry.preference_key)
            .map(|hotkey| hotkey.display());
        let favorite = self.core.settings.is_favorite(&entry.preference_key);

        let mut row = div()
            .id(("entry-row", entry_index))
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .h(sp(ROW_HEIGHT))
            .px_2()
            .whitespace_nowrap()
            .flex_shrink_0()
            .rounded(sp(RADIUS_MD))
            .cursor_pointer()
            .when(selected, |this| this.bg(theme.row_selected))
            .hover(|style| style.bg(theme.row_hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.selected = entry_index;
                this.confirm_selected(window, cx);
            }))
            .child(entry_icon(entry, &theme))
            .child(
                Label::new(entry.name.clone())
                    .text_sm()
                    .text_color(theme.foreground)
                    .flex_1()
                    .min_w_0()
                    .truncate(),
            );

        if favorite {
            row = row.child(inline_icon(IconName::Star, theme.warning));
        }
        if let Some(alias) = alias {
            row = row.child(
                div()
                    .px_2()
                    .py_1()
                    .rounded(sp(RADIUS_SM))
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .bg(theme.accent_soft)
                    .text_xs()
                    .text_color(theme.accent)
                    .child(alias),
            );
        }
        if let Some(hotkey) = hotkey {
            row = row.child(kbd_chip(hotkey, &theme));
        }
        row = row.child(
            Label::new(entry.kind.descriptor().label)
                .text_xs()
                .text_color(theme.subtle)
                .whitespace_nowrap()
                .flex_shrink_0(),
        );
        row.test_support().into_any_element()
    }

    pub(super) fn render_action_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(panel) = self.action_panel.as_ref() else {
            return div().into_any_element();
        };
        let theme = PaletteTheme::dark();
        let sections = panel.filtered_sections();
        let mut action_index = 0usize;
        let mut children: Vec<AnyElement> = Vec::new();
        for section in sections {
            children.push(
                h_flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .pt_2()
                    .pb_2()
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .child(inline_core_icon(
                        action_section_icon(&section.title),
                        theme.muted,
                    ))
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(theme.muted)
                            .child(section.title),
                    )
                    .into_any_element(),
            );
            for action in section.actions {
                let index = action_index;
                action_index += 1;
                let selected = index == panel.selected;
                let has_children = !action.children.is_empty();
                let danger = action.dangerous;
                let selected_bg = if danger {
                    theme.danger_soft
                } else {
                    theme.row_selected
                };
                let hover_bg = if danger {
                    theme.danger_soft
                } else {
                    theme.row_hover
                };
                let title_color = if danger {
                    theme.danger
                } else {
                    theme.foreground
                };
                children.push(
                    div()
                        .id(("action-row", index))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .h(sp(ROW_HEIGHT))
                        .px_2()
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .rounded(sp(RADIUS_MD))
                        .cursor_pointer()
                        .when(selected, |this| this.bg(selected_bg))
                        .hover(|style| style.bg(hover_bg))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some(panel) = this.action_panel.as_mut() {
                                panel.selected = index;
                            }
                            this.confirm_action_panel(window, cx);
                        }))
                        .child(action_icon(action.icon, danger, &theme))
                        .child(
                            Label::new(action.title.clone())
                                .text_sm()
                                .text_color(title_color)
                                .flex_1()
                                .min_w_0()
                                .truncate(),
                        )
                        .when_some(action.shortcut.clone(), |this, shortcut| {
                            this.child(kbd_chip(shortcut, &theme))
                        })
                        .when(has_children, |this| {
                            this.child(inline_icon(IconName::ChevronRight, theme.muted))
                        })
                        .test_support()
                        .into_any_element(),
                );
            }
        }
        if action_index == 0 {
            children.push(
                div()
                    .p_4()
                    .text_sm()
                    .text_color(theme.muted)
                    .child("No matching actions")
                    .into_any_element(),
            );
        }

        div()
            .absolute()
            .right_4()
            .bottom(sp(64.))
            .w(sp(320.))
            .max_h(sp(360.))
            .flex()
            .flex_col()
            .rounded(sp(RADIUS_LG))
            .bg(theme.panel_bg)
            .border_1()
            .border_color(theme.window_border)
            .shadow_lg()
            .overflow_hidden()
            .child(
                v_flex()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(theme.window_border)
                    .child(
                        h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                h_flex()
                                    .items_center()
                                    .gap_2()
                                    .flex_1()
                                    .min_w_0()
                                    .child(action_panel_header_icon(&panel.entry, &theme))
                                    .child(
                                        Label::new(panel.current_level().title.clone())
                                            .text_sm()
                                            .font_semibold()
                                            .text_color(theme.foreground)
                                            .flex_1()
                                            .min_w_0(),
                                    ),
                            )
                            .child(
                                Label::new(panel.kind_label.clone())
                                    .text_xs()
                                    .text_color(theme.muted),
                            ),
                    )
                    .child(search_box(&self.action_search_input, &theme)),
            )
            .child(
                div()
                    .id("action-list")
                    .flex()
                    .flex_col()
                    .p_1()
                    .gap_1()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.action_scroll_handle)
                    .children(children)
                    .test_support(),
            )
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_3()
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(theme.window_border)
                    .text_xs()
                    .text_color(theme.muted)
                    .child("Enter to run")
                    .child("Esc to close"),
            )
            .into_any_element()
    }

    pub(in crate::palette) fn render_modal(&self, modal: ModalState, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let card = match modal {
            ModalState::HotkeyRecorder {
                target,
                title,
                conflict,
            } => {
                let current = match &target {
                    HotkeyTarget::ToggleLauncher => {
                        Some(self.core.settings.launcher_hotkey.display())
                    }
                    HotkeyTarget::OpenEntry(key) => self
                        .core
                        .settings
                        .entry_hotkeys
                        .get(key)
                        .map(|hotkey| hotkey.display()),
                    HotkeyTarget::RunCommand(id) => self
                        .core
                        .settings
                        .entry_hotkeys
                        .get(&format!("cmd:{id}"))
                        .map(|hotkey| hotkey.display()),
                };
                v_flex()
                    .gap_3()
                    .p_4()
                    .w(sp(420.))
                    .rounded(sp(RADIUS_LG))
                    .bg(theme.panel_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .shadow_lg()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_3()
                            .child(panel_icon(CoreIcon::Keyboard, &theme))
                            .child(
                                Label::new(title)
                                    .text_lg()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate(),
                            ),
                    )
                    .child(
                        Label::new("Press keys to assign a hotkey")
                            .text_sm()
                            .text_color(theme.muted),
                    )
                    .when_some(current, |this, current| {
                        this.child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(
                                    Label::new("Current:")
                                        .text_sm()
                                        .text_color(theme.muted),
                                )
                                .child(kbd_chip(current, &theme)),
                        )
                    })
                    .when_some(conflict, |this, conflict| {
                        this.child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(inline_icon(IconName::TriangleAlert, theme.danger))
                                .child(
                                    Label::new(conflict)
                                        .text_sm()
                                        .text_color(theme.danger),
                                ),
                        )
                    })
                    .child(
                        Label::new("Enter saves automatically · Backspace clears · Esc cancels")
                            .text_xs()
                            .text_color(theme.muted),
                    )
            }
            ModalState::AliasInput {
                preference_key,
                title,
            } => {
                let current = self.core.settings.aliases.get(&preference_key).cloned();
                v_flex()
                    .gap_3()
                    .p_4()
                    .w(sp(420.))
                    .rounded(sp(RADIUS_LG))
                    .bg(theme.panel_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .shadow_lg()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_3()
                            .child(panel_icon(CoreIcon::Tag, &theme))
                            .child(
                                Label::new(format!("Set Alias — {title}"))
                                    .text_lg()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate(),
                            ),
                    )
                    .child(
                        Label::new("Type a short keyword and press Enter")
                            .text_sm()
                            .text_color(theme.muted),
                    )
                    .when_some(current, |this, current| {
                        this.child(
                            Label::new(format!("Current alias: {current}"))
                                .text_xs()
                                .text_color(theme.muted),
                        )
                    })
                    .child(Input::new(&self.alias_input).cleanable(true))
                    .child(
                        Label::new("Esc cancels")
                            .text_xs()
                            .text_color(theme.muted),
                    )
            }
            ModalState::ClipboardRename { id, title } => {
                let current = self
                    .core
                    .clipboard
                    .get(&id)
                    .and_then(|item| item.custom_name.clone());
                v_flex()
                    .gap_3()
                    .p_4()
                    .w(sp(420.))
                    .rounded(sp(RADIUS_LG))
                    .bg(theme.panel_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .shadow_lg()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_3()
                            .child(panel_icon(CoreIcon::Pencil, &theme))
                            .child(
                                Label::new(format!("Rename Entry — {title}"))
                                    .text_lg()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .flex_1()
                                    .min_w_0()
                                    .truncate(),
                            ),
                    )
                    .child(
                        Label::new("Type a name and press Enter")
                            .text_sm()
                            .text_color(theme.muted),
                    )
                    .when_some(current, |this, current| {
                        this.child(
                            Label::new(format!("Current name: {current}"))
                                .text_xs()
                                .text_color(theme.muted),
                        )
                    })
                    .child(Input::new(&self.clipboard_rename_input).cleanable(true))
                    .child(
                        Label::new("Esc cancels")
                            .text_xs()
                            .text_color(theme.muted),
                    )
            }
            ModalState::CalculatorHistory { selected } => {
                let entries = &self.core.calculator_history.entries;
                let mut rows: Vec<AnyElement> = Vec::new();
                if self.core.calculator_history.is_empty() {
                    rows.push(
                        div()
                            .p_4()
                            .text_sm()
                            .text_color(theme.muted)
                            .child("No calculations yet")
                            .into_any_element(),
                    );
                } else {
                    for (index, entry) in entries.iter().enumerate() {
                        let active = index == selected;
                        rows.push(
                            div()
                                .id(("calc-history-row", index))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .h(sp(ROW_HEIGHT))
                                .px_2()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .rounded(sp(RADIUS_MD))
                                .cursor_pointer()
                                .when(active, |this| this.bg(theme.row_selected))
                                .hover(|style| style.bg(theme.row_hover))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if let Some(ModalState::CalculatorHistory { selected }) =
                                        this.modal.as_mut()
                                    {
                                        *selected = index;
                                    }
                                    this.confirm_calculator_history(window, cx);
                                }))
                                .child(
                                    Label::new(entry.expression.clone())
                                        .text_sm()
                                        .text_color(theme.muted)
                                        .flex_1()
                                        .min_w_0()
                                        .truncate(),
                                )
                                .child(
                                    Label::new(entry.answer.clone())
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(theme.foreground)
                                        .whitespace_nowrap()
                                        .flex_shrink_0(),
                                )
                                .test_support()
                                .into_any_element(),
                        );
                    }
                }
                v_flex()
                    .gap_3()
                    .p_4()
                    .w(sp(560.))
                    .max_h(sp(460.))
                    .rounded(sp(RADIUS_LG))
                    .bg(theme.panel_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .shadow_lg()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_3()
                            .child(panel_icon(CoreIcon::Clock, &theme))
                            .child(
                                Label::new("Calculator History")
                                    .text_lg()
                                    .font_semibold()
                                    .text_color(theme.foreground)
                                    .flex_1()
                                    .min_w_0(),
                            )
                            .child(
                                Label::new(format!("{} entries", entries.len()))
                                    .text_xs()
                                    .text_color(theme.muted),
                            ),
                    )
                    .child(
                        div()
                            .id("calc-history-list")
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .children(rows),
                    )
                    .child(
                        Label::new(
                            "Enter copies · Ctrl+Enter puts answer in search · Delete removes · Ctrl+Shift+X clears · Esc closes",
                        )
                        .text_xs()
                        .text_color(theme.muted),
                    )
            }
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.overlay)
            .child(card)
            .into_any_element()
    }
}
