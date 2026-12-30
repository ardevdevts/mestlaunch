use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::*;

use crate::core::Icon as CoreIcon;
use crate::ui::{PaletteTheme, ROW_HEIGHT, sp};

use super::super::PaletteView;
use super::super::settings_controls::{settings_select, SettingsSelects};
use super::widgets::{
    settings_card_rows, settings_row, settings_row_item, settings_row_text, settings_section,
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
        settings_row(&theme)
            .child(settings_row_text(title, description, &theme))
            .child(Switch::new(id).checked(checked).on_change(on_change))
            .into_any_element()
    }

    pub(super) fn render_settings_clipboard(
        &self,
        selects: &SettingsSelects,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = PaletteTheme::dark();
        let settings = &self.core.settings;
        let history_path = crate::storage::clipboard_path().display().to_string();

        let history_rows = vec![
            self.render_setting_switch(
                "clipboard-enabled",
                "Enable clipboard history",
                "Record copied text, links, emails, colors, images, and files",
                settings.clipboard_enabled,
                cx.listener(|this, value, window, cx| {
                    this.set_clipboard_enabled(*value, window, cx);
                }),
            ),
            settings_row_item(
                "Keep history for",
                "Pinned entries are kept until you unpin or delete them",
                settings_select(&selects.clipboard_retention, 180.0, "Keep history for"),
                &theme,
            ),
            settings_row_item(
                "Max items",
                "Oldest unpinned entries are removed first",
                settings_select(&selects.clipboard_max_items, 180.0, "Max items"),
                &theme,
            ),
            self.render_setting_switch(
                "clipboard-images",
                "Capture images",
                "Store copied images and screenshots with a preview",
                settings.clipboard_capture_images,
                cx.listener(|this, value, _, cx| {
                    this.set_clipboard_capture_images(*value, cx);
                }),
            ),
            self.render_setting_switch(
                "clipboard-confidential",
                "Ignore confidential content",
                "Skip clipboard content marked by password managers",
                settings.clipboard_ignore_confidential,
                cx.listener(|this, value, _, cx| {
                    this.set_clipboard_ignore_confidential(*value, cx);
                }),
            ),
            self.render_setting_switch(
                "clipboard-plain",
                "Prefer pasting as plain text",
                "Strip rich formatting when pasting from history",
                settings.clipboard_prefer_plain_text,
                cx.listener(|this, value, _, cx| {
                    this.set_clipboard_prefer_plain_text(*value, cx);
                }),
            ),
            settings_row_item(
                "Primary action",
                "What pressing Enter does on a selected entry",
                settings_select(&selects.clipboard_primary_action, 200.0, "Primary action"),
                &theme,
            ),
        ];

        let mut ignored_rows: Vec<AnyElement> = Vec::new();
        ignored_rows.push(
            v_flex()
                .gap_3()
                .px_4()
                .py_3()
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
                                        .id("clipboard-ignore-input")
                                        .small()
                                        .cleanable(false)
                                        .bg(theme.search_bg)
                                        .border_1()
                                        .border_color(theme.search_border)
                                        .aria_label("Ignored app name"),
                                ),
                        )
                        .child(
                            Button::new("clipboard-add-ignored")
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .outline()
                                .bg(theme.search_bg)
                                .label("Add")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_ignored_app(window, cx);
                                })),
                        ),
                )
                .into_any_element(),
        );
        if settings.clipboard_ignored_apps.is_empty() {
            ignored_rows.push(
                v_flex()
                    .px_4()
                    .py_3()
                    .child(
                        Label::new("No ignored apps yet")
                            .text_xs()
                            .text_color(theme.subtle),
                    )
                    .into_any_element(),
            );
        } else {
            for (index, app) in settings.clipboard_ignored_apps.iter().enumerate() {
                let app_name = app.clone();
                ignored_rows.push(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .px_4()
                        .py_2()
                        .min_h(sp(ROW_HEIGHT))
                        .child(
                            Label::new(app.clone())
                                .text_sm()
                                .text_color(theme.foreground),
                        )
                        .child(
                            Button::new(("ignored-app-remove", index))
                                .small()
                                .ghost()
                                .icon(IconName::X)
                                .text_color(theme.danger)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_ignored_app(&app_name, cx);
                                })),
                        )
                        .into_any_element(),
                );
            }
        }

        let history_row = settings_row(&theme)
            .child(
                v_flex()
                    .gap_1()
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
                h_flex()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        Button::new("clipboard-reveal-history")
                            .small()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .outline()
                            .bg(theme.search_bg)
                            .icon(IconName::FolderOpen)
                            .label("Show in Folder")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let path = crate::storage::clipboard_path();
                                let now = crate::app::now_secs();
                                let effects = this.core.execute(
                                    &crate::core::ActionCommand::RevealPath(path),
                                    "",
                                    now,
                                );
                                this.apply_effects(effects, window, cx);
                            })),
                    )
                    .child(
                        Button::new("clipboard-clear-history")
                            .small()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .outline()
                            .bg(theme.search_bg)
                            .icon(IconName::Trash)
                            .label("Clear History")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.clear_clipboard_from_settings(window, cx);
                            })),
                    ),
            )
            .into_any_element();

        let inner = v_flex()
            .w_full()
            .max_w(sp(760.))
            .gap_3()
            .child(settings_section(
                CoreIcon::Clipboard,
                "Clipboard History",
                settings_card_rows(history_rows, &theme),
                &theme,
            ))
            .child(settings_section(
                CoreIcon::EyeOff,
                "Ignored apps",
                settings_card_rows(ignored_rows, &theme),
                &theme,
            ))
            .child(settings_section(
                CoreIcon::Eraser,
                "History",
                settings_card_rows(vec![history_row], &theme),
                &theme,
            ));

        v_flex()
            .id("settings-clipboard")
            .flex_1()
            .min_h_0()
            .px_4()
            .pb_6()
            .overflow_y_scroll()
            .child(inner)
            .test_support()
            .into_any_element()
    }
}
