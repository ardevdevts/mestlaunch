use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::settings::ClipboardPrimaryAction;
use crate::core::Icon as CoreIcon;
use crate::ui::{PaletteTheme, sp};

use super::super::PaletteView;
use super::widgets::{
    inline_icon, option_chip, setting_field, settings_card, settings_card_row, settings_section,
};

impl PaletteView {
    pub(super) fn render_setting_switch(
        &self,
        id: &'static str,
        title: &'static str,
        description: &'static str,
        checked: bool,
        on_change: impl Fn(&bool, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let theme = PaletteTheme::dark();
        h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                v_flex()
                    .gap_0p5()
                    .flex_1()
                    .min_w_0()
                    .child(
                        Label::new(title)
                            .text_sm()
                            .text_color(theme.foreground),
                    )
                    .child(
                        Label::new(description)
                            .text_xs()
                            .text_color(theme.muted),
                    ),
            )
            .child(Switch::new(id).checked(checked).on_change(on_change))
            .into_any_element()
    }

    pub(super) fn render_settings_clipboard(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let settings = &self.core.settings;
        let history_path = crate::storage::clipboard_path().display().to_string();
        let mut retention_chips = h_flex().gap_1p5().flex_wrap();
        for (index, (label, days)) in [
            ("1 Day", 1u32),
            ("1 Week", 7),
            ("1 Month", 30),
            ("3 Months", 90),
            ("6 Months", 180),
            ("1 Year", 365),
            ("Unlimited", 0),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = settings.clipboard_retention_days == days;
            retention_chips = retention_chips.child(option_chip(
                ("clipboard-retention-chip", index),
                label,
                selected,
                &theme,
                cx.listener(move |this, _, _, cx| {
                    this.set_clipboard_retention(days, cx);
                }),
            ));
        }
        let mut max_chips = h_flex().gap_1p5().flex_wrap();
        for (index, max_items) in [50usize, 100, 200, 500, 1000].into_iter().enumerate() {
            let selected = settings.clipboard_max_items == max_items;
            max_chips = max_chips.child(option_chip(
                ("clipboard-max-chip", index),
                format!("{max_items}"),
                selected,
                &theme,
                cx.listener(move |this, _, _, cx| {
                    this.set_clipboard_max_items(max_items, cx);
                }),
            ));
        }
        let mut primary_chips = h_flex().gap_1p5().flex_wrap();
        for (index, action) in ClipboardPrimaryAction::ALL.into_iter().enumerate() {
            let selected = settings.clipboard_primary_action == action;
            primary_chips = primary_chips.child(option_chip(
                ("clipboard-primary-chip", index),
                action.label(),
                selected,
                &theme,
                cx.listener(move |this, _, _, cx| {
                    this.set_clipboard_primary_action(action, cx);
                }),
            ));
        }
        let mut ignored_chips = h_flex().gap_1p5().flex_wrap();
        for (index, app) in settings.clipboard_ignored_apps.iter().enumerate() {
            let app_name = app.clone();
            ignored_chips = ignored_chips.child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded_full()
                    .bg(theme.search_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .child(
                        Label::new(app.clone())
                            .text_xs()
                            .text_color(theme.foreground),
                    )
                    .child(
                        div()
                            .id(("ignored-app-remove", index))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(sp(16.))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|style| style.bg(theme.danger_soft))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_ignored_app(&app_name, cx);
                            }))
                            .child(inline_icon(IconName::X, theme.muted)),
                    ),
            );
        }
        let mut content = v_flex()
            .id("settings-clipboard")
            .flex_1()
            .min_h_0()
            .px_4()
            .py_3()
            .gap_4()
            .overflow_y_scroll();
        content = content.child(settings_section(
            CoreIcon::Clipboard,
            "Clipboard History",
            settings_card(&theme)
                .child(self.render_setting_switch(
                    "clipboard-enabled",
                    "Enable clipboard history",
                    "Record copied text, links, emails, colors, images, and files",
                    settings.clipboard_enabled,
                    cx.listener(|this, value, window, cx| {
                        this.set_clipboard_enabled(*value, window, cx);
                    }),
                ))
                .child(setting_field(
                    "Keep history for",
                    "Pinned entries are kept until you unpin or delete them",
                    retention_chips,
                    &theme,
                ))
                .child(setting_field(
                    "Max items",
                    "Oldest unpinned entries are removed first",
                    max_chips,
                    &theme,
                ))
                .child(self.render_setting_switch(
                    "clipboard-images",
                    "Capture images",
                    "Store copied images and screenshots with a preview",
                    settings.clipboard_capture_images,
                    cx.listener(|this, value, _, cx| {
                        this.set_clipboard_capture_images(*value, cx);
                    }),
                ))
                .child(self.render_setting_switch(
                    "clipboard-confidential",
                    "Ignore confidential content",
                    "Skip clipboard content marked by password managers",
                    settings.clipboard_ignore_confidential,
                    cx.listener(|this, value, _, cx| {
                        this.set_clipboard_ignore_confidential(*value, cx);
                    }),
                ))
                .child(self.render_setting_switch(
                    "clipboard-plain",
                    "Prefer pasting as plain text",
                    "Strip rich formatting when pasting from history",
                    settings.clipboard_prefer_plain_text,
                    cx.listener(|this, value, _, cx| {
                        this.set_clipboard_prefer_plain_text(*value, cx);
                    }),
                ))
                .child(setting_field(
                    "Primary action",
                    "What pressing Enter does on a selected entry",
                    primary_chips,
                    &theme,
                )),
            &theme,
        ));
        content = content.child(settings_section(
            CoreIcon::EyeOff,
            "Ignored apps",
            settings_card(&theme)
                .gap_2()
                .child(
                    Label::new("Clipboard content copied from these apps is not recorded")
                        .text_xs()
                        .text_color(theme.muted),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    Input::new(&self.clipboard_ignore_input)
                                        .cleanable(false),
                                ),
                        )
                        .child(
                            Button::new("clipboard-add-ignored")
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .label("Add")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_ignored_app(window, cx);
                                })),
                        ),
                )
                .when(!settings.clipboard_ignored_apps.is_empty(), |this| {
                    this.child(ignored_chips)
                }),
            &theme,
        ));
        content = content.child(settings_section(
            CoreIcon::Eraser,
            "History",
            settings_card_row(&theme)
                .justify_between()
                .child(
                    v_flex()
                        .gap_0p5()
                        .flex_1()
                        .min_w_0()
                        .child(
                            Label::new(format!(
                                "{} items · {} pinned",
                                self.core.clipboard.len(),
                                self.core.clipboard.pinned_count()
                            ))
                            .text_sm()
                            .text_color(theme.foreground),
                        )
                        .child(
                            Label::new(history_path)
                                .text_xs()
                                .text_color(theme.muted)
                                .truncate(),
                        ),
                )
                .child(
                    Button::new("clipboard-clear-history")
                        .small()
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .icon(IconName::Trash)
                        .label("Clear History")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.clear_clipboard_from_settings(window, cx);
                        })),
                ),
            &theme,
        ));
        content.into_any_element()
    }
}
