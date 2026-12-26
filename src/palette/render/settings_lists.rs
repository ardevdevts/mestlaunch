use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::label::Label;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::now_secs;
use crate::core::{ActionCommand, EntryKind};
use crate::ui::{PaletteTheme, RADIUS_MD, RADIUS_SM, ROW_HEIGHT, sp};

use super::super::PaletteView;
use super::widgets::{entry_icon, inline_icon, kbd_chip, search_box};

impl PaletteView {
    pub(super) fn render_settings_shortcuts(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, entry) in self.settings_entries.iter().enumerate() {
            let selected = index == self.settings_selected;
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
            let preference_key = entry.preference_key.clone();
            let title = entry.name.clone();
            let entry_id = entry.id.clone();

            let mut row = div()
                .id(("settings-entry", index))
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .h(sp(ROW_HEIGHT))
                .px_3()
                .whitespace_nowrap()
                .flex_shrink_0()
                .rounded(sp(RADIUS_SM))
                .when(selected, |this| this.bg(theme.row_selected))
                .hover(|style| style.bg(theme.row_hover))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.settings_selected = index;
                    let action = ActionCommand::OpenEntry(entry_id.clone());
                    let now = now_secs();
                    let effects = this.core.execute(&action, "", now);
                    this.apply_effects(effects, window, cx);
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

            if let Some(alias) = alias {
                row = row.child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new(("alias-button", index))
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .ghost()
                                .icon(IconName::Tag)
                                .label(alias)
                                .on_click(cx.listener({
                                    let key = preference_key.clone();
                                    let title = title.clone();
                                    move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.execute_action(
                                            ActionCommand::SetAlias {
                                                preference_key: key.clone(),
                                                title: title.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    }
                                })),
                        )
                        .child(
                            Button::new(("clear-alias", index))
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .ghost()
                                .icon(IconName::X)
                                .text_color(theme.danger)
                                .on_click(cx.listener({
                                    let key = preference_key.clone();
                                    move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        let now = now_secs();
                                        let effects = this.core.execute(
                                            &ActionCommand::ClearAlias {
                                                preference_key: key.clone(),
                                            },
                                            "",
                                            now,
                                        );
                                        this.apply_effects(effects, window, cx);
                                    }
                                })),
                        ),
                );
            } else {
                row = row.child(
                    Button::new(("set-alias", index))
                        .small()
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .ghost()
                        .icon(IconName::Tag)
                        .label("Set Alias")
                        .on_click(cx.listener({
                            let key = preference_key.clone();
                            let title = title.clone();
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.execute_action(
                                    ActionCommand::SetAlias {
                                        preference_key: key.clone(),
                                        title: title.clone(),
                                    },
                                    window,
                                    cx,
                                );
                            }
                        })),
                );
            }

            if let Some(hotkey) = hotkey {
                row = row.child(
                    h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new(("hotkey-button", index))
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .ghost()
                                .icon(IconName::Keyboard)
                                .label(hotkey)
                                .on_click(cx.listener({
                                    let key = preference_key.clone();
                                    let title = title.clone();
                                    move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.execute_action(
                                            ActionCommand::SetHotkey {
                                                preference_key: key.clone(),
                                                title: title.clone(),
                                            },
                                            window,
                                            cx,
                                        );
                                    }
                                })),
                        )
                        .child(
                            Button::new(("clear-hotkey", index))
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .ghost()
                                .icon(IconName::X)
                                .text_color(theme.danger)
                                .on_click(cx.listener({
                                    let key = preference_key.clone();
                                    move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        let now = now_secs();
                                        let effects = this.core.execute(
                                            &ActionCommand::ClearHotkey {
                                                preference_key: key.clone(),
                                            },
                                            "",
                                            now,
                                        );
                                        this.apply_effects(effects, window, cx);
                                    }
                                })),
                        ),
                );
            } else {
                row = row.child(
                    Button::new(("set-hotkey", index))
                        .small()
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .ghost()
                        .icon(IconName::Keyboard)
                        .label("Set Hotkey")
                        .on_click(cx.listener({
                            let key = preference_key.clone();
                            let title = title.clone();
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.execute_action(
                                    ActionCommand::SetHotkey {
                                        preference_key: key.clone(),
                                        title: title.clone(),
                                    },
                                    window,
                                    cx,
                                );
                            }
                        })),
                );
            }

            rows.push(row.test_support().into_any_element());
        }
        if self.settings_entries.is_empty() {
            rows.push(
                v_flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .p_4()
                    .child(inline_icon(IconName::Search, theme.subtle))
                    .child(
                        Label::new("No entries match your search")
                            .text_sm()
                            .text_color(theme.muted),
                    )
                    .into_any_element(),
            );
        }

        v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .px_4()
            .pb_6()
            .child(search_box(&self.settings_search_input, &theme))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .rounded(sp(RADIUS_MD))
                    .bg(theme.tile_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .overflow_hidden()
                    .child(
                        div()
                            .id("settings-list")
                            .flex()
                            .flex_col()
                            .p_1()
                            .gap_1()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.settings_scroll_handle)
                            .children(rows)
                            .test_support(),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_settings_applications(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, entry) in self.settings_entries.iter().enumerate() {
            let selected = index == self.settings_selected;
            let preference_key = entry.preference_key.clone();
            let favorite = self.core.settings.is_favorite(&preference_key);
            let enabled = !self
                .core
                .settings
                .disabled_entries
                .contains(&preference_key)
                && !self
                    .core
                    .settings
                    .disabled_kinds
                    .contains(&EntryKind::Application);
            let hotkey = self
                .core
                .settings
                .entry_hotkeys
                .get(&preference_key)
                .map(|hotkey| hotkey.display());
            let alias = self
                .core
                .settings
                .aliases
                .get(&preference_key)
                .cloned();

            let mut row = div()
                .id(("app-settings-row", index))
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .h(sp(ROW_HEIGHT))
                .px_3()
                .whitespace_nowrap()
                .flex_shrink_0()
                .rounded(sp(RADIUS_SM))
                .when(selected, |this| this.bg(theme.row_selected))
                .hover(|style| style.bg(theme.row_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_selected = index;
                    cx.notify();
                }))
                .child(entry_icon(entry, &theme))
                .child(
                    v_flex()
                        .gap_1()
                        .flex_1()
                        .min_w_0()
                        .child(
                            Label::new(entry.name.clone())
                                .text_sm()
                                .text_color(theme.foreground)
                                .truncate(),
                        )
                        .when_some(entry.subtitle.clone(), |this, subtitle| {
                            this.child(
                                Label::new(subtitle)
                                    .text_xs()
                                    .text_color(theme.muted)
                                    .truncate(),
                            )
                        }),
                );
            if let Some(alias) = alias {
                row = row.child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded(sp(RADIUS_SM))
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
                Button::new(("app-favorite", index))
                    .small()
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .ghost()
                    .icon(IconName::Star)
                    .when(favorite, |button| button.primary())
                    .on_click(cx.listener({
                        let key = preference_key.clone();
                        move |this, _, window, cx| {
                            cx.stop_propagation();
                            let now = now_secs();
                            let effects = this.core.execute(
                                &ActionCommand::ToggleFavorite {
                                    preference_key: key.clone(),
                                },
                                "",
                                now,
                            );
                            this.apply_effects(effects, window, cx);
                        }
                    })),
            );
            row = row.child(
                Switch::new(format!("app-enabled-{index}"))
                    .checked(enabled)
                    .on_change(cx.listener({
                        let key = preference_key.clone();
                        move |this, value, _, cx| {
                            if *value {
                                this.core.settings.disabled_entries.remove(&key);
                            } else {
                                this.core.settings.disabled_entries.insert(key.clone());
                            }
                            this.core.save();
                            this.reload_hotkeys(cx);
                            this.refresh_results();
                            this.refresh_settings_entries();
                            cx.notify();
                        }
                    })),
            );
            rows.push(row.test_support().into_any_element());
        }
        if self.settings_entries.is_empty() {
            rows.push(
                v_flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .p_4()
                    .child(inline_icon(IconName::Search, theme.subtle))
                    .child(
                        Label::new("No applications match your search")
                            .text_sm()
                            .text_color(theme.muted),
                    )
                    .into_any_element(),
            );
        }

        v_flex()
            .flex_1()
            .min_h_0()
            .gap_3()
            .px_4()
            .pb_6()
            .child(search_box(&self.settings_search_input, &theme))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .rounded(sp(RADIUS_MD))
                    .bg(theme.tile_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .overflow_hidden()
                    .child(
                        div()
                            .id("app-settings-list")
                            .flex()
                            .flex_col()
                            .p_1()
                            .gap_1()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .track_scroll(&self.settings_scroll_handle)
                            .children(rows)
                            .test_support(),
                    ),
            )
            .into_any_element()
    }
}
