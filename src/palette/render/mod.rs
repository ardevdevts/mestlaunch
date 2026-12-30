use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::SettingsTab;
use crate::core::Icon as CoreIcon;
use crate::ui::{PaletteTheme, FOOTER_HEIGHT, HEADER_HEIGHT, sp, window_surface_radii};

use super::PaletteView;
use widgets::{inline_core_icon, inline_icon, kbd_symbol_chip, shortcut_symbol};

mod clipboard;
mod results;
mod settings;
mod settings_clipboard;
mod settings_lists;
mod widgets;

impl PaletteView {
    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.clipboard_open {
            return self.render_clipboard_header(cx);
        }
        let theme = PaletteTheme::dark();
        div()
            .id("palette-header")
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .h(sp(HEADER_HEIGHT))
            .px_4()
            .cursor(CursorStyle::OpenHand)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, _| {
                this.window_drag_armed = !window.default_prevented();
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| {
                this.window_drag_armed = false;
            }))
            .on_mouse_down_out(cx.listener(|this, _, _, _| {
                this.window_drag_armed = false;
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    this.window_drag_armed = false;
                    return;
                }
                if this.window_drag_armed {
                    this.begin_window_drag(window, cx);
                }
            }))
            .when(!self.compact_empty_state(), |this| {
                this.border_b_1().border_color(theme.window_border)
            })
            .child(inline_icon(IconName::Search, theme.muted))
            .child(
                div()
                    .id("search-input")
                    .flex_1()
                    .child(
                        Input::new(&self.search_input)
                            .appearance(false)
                            .cleanable(false)
                            .flex_1(),
                    )
                    .test_support(),
            )
            .into_any_element()
    }

    pub(super) fn render_body(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.clipboard_open {
            return self.render_clipboard_body(cx);
        }
        let results = self.render_results(cx);
        div()
            .relative()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(results)
            .into_any_element()
    }

    pub(super) fn render_footer(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        if self.clipboard_open {
            return div().into_any_element();
        }
        let theme = PaletteTheme::dark();
        let radii = window_surface_radii(window);
        let (primary_label, primary_key) = if self.action_panel.is_some() {
            ("Run".to_string(), "Enter")
        } else if let Some(ranked) = self.flat_entries.get(self.selected) {
            (
                ranked.entry.kind.descriptor().open_verb.to_string(),
                "Enter",
            )
        } else {
            ("Open".to_string(), "Enter")
        };
        let primary_icon = CoreIcon::Play;
        let secondary = if self.action_panel.is_some() {
            Some(("Back", vec!["Esc"], CoreIcon::ArrowLeft))
        } else {
            Some(("Actions", vec!["Ctrl", "K"], CoreIcon::Sliders))
        };

        let primary_click = cx.listener(|this, _, window, cx| {
            if this.action_panel.is_some() {
                this.confirm_action_panel(window, cx);
            } else {
                this.confirm_selected(window, cx);
            }
        });
        let secondary_click = cx.listener(|this, _, window, cx| {
            if this.action_panel.is_some() {
                this.action_panel_back(window, cx);
            } else {
                this.open_action_panel(window, cx);
            }
        });

        let mut pill = h_flex()
            .items_center()
            .whitespace_nowrap()
            .flex_shrink_0()
            .rounded_full()
            .bg(theme.pill_bg)
            .border_1()
            .border_color(theme.pill_border)
            .p_0p5()
            .overflow_hidden()
            .child(
                h_flex()
                    .id("primary-action")
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.row_hover))
                    .on_click(primary_click)
                    .child(inline_core_icon(primary_icon, theme.muted))
                    .child(
                        Label::new(primary_label)
                            .text_xs()
                            .text_color(theme.muted),
                    )
                    .child(kbd_symbol_chip(shortcut_symbol(primary_key), &theme))
                    .test_support(),
            );
        if let Some((label, keys, icon)) = secondary {
            pill = pill.child(div().w(sp(1.)).h(sp(14.)).bg(theme.window_border));
            pill = pill.child(
                h_flex()
                    .id("actions-button")
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded_full()
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.row_hover))
                    .on_click(secondary_click)
                    .child(inline_core_icon(icon, theme.muted))
                    .child(Label::new(label).text_xs().text_color(theme.muted))
                    .children(
                        keys.into_iter()
                            .map(|key| kbd_symbol_chip(shortcut_symbol(key), &theme)),
                    )
                    .test_support(),
            );
        }

        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(sp(FOOTER_HEIGHT))
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .px_4()
            .pb_3()
            .bg(theme.footer_bg)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .child(
                div()
                    .id("menu-button")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(sp(32.))
                    .rounded_full()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .bg(theme.pill_bg)
                    .border_1()
                    .border_color(theme.pill_border)
                    .hover(|style| style.bg(theme.row_selected))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_settings_window(SettingsTab::General, window, cx);
                    }))
                    .child(inline_icon(IconName::Menu, theme.foreground))
                    .test_support(),
            )
            .child(pill)
            .into_any_element()
    }

    pub(in crate::palette) fn render_toast(&self, message: String) -> AnyElement {
        let theme = PaletteTheme::dark();
        div()
            .absolute()
            .bottom(sp(FOOTER_HEIGHT + 8.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .whitespace_nowrap()
                    .rounded_full()
                    .bg(theme.pill_bg)
                    .border_1()
                    .border_color(theme.pill_border)
                    .child(inline_icon(IconName::Check, theme.success))
                    .child(
                        Label::new(message)
                            .text_sm()
                            .text_color(theme.foreground),
                    ),
            )
            .into_any_element()
    }
}

impl Render for PaletteView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = PaletteTheme::dark();
        let compact = self.compact_empty_state();
        let header = self.render_header(cx);
        let body = if compact {
            None
        } else {
            Some(self.render_body(cx))
        };
        let footer = if compact {
            None
        } else {
            Some(self.render_footer(window, cx))
        };
        let modal = self.modal.clone();
        let toast = self.toast.clone();
        let font_family = self.core.settings.font_family.clone();
        let font_weight = FontWeight(self.core.settings.font_weight as f32);
        let radii = window_surface_radii(window);

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .bg(theme.window_bg)
            .text_color(theme.foreground)
            .font_family(font_family)
            .font_weight(font_weight)
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(Self::on_key_down))
            .child(header)
            .children(body)
            .children(footer)
            .when(self.action_panel.is_some(), |this| {
                this.child(self.render_action_panel(cx))
            })
            .when(self.clipboard_open && self.clipboard_filter_open, |this| {
                this.child(self.render_clipboard_filter_dropdown(cx))
            })
            .when_some(toast, |this, (message, _)| {
                this.child(self.render_toast(message))
            })
            .when_some(modal, |this, modal| {
                this.child(self.render_modal(modal, cx))
            })
    }
}
