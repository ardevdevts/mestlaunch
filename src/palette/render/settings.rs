use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::settings::BackgroundMaterial;
use crate::core::{EntryKind, Icon as CoreIcon, SettingsTab};
use crate::ui::{PaletteTheme, RADIUS_MD, RADIUS_SM, sp, window_surface_radii};

use super::super::PaletteView;
use super::super::settings_controls::{
    settings_select, settings_select_with_disabled, SettingsSelects,
};
use super::widgets::{
    color_or_inline_core_icon, inline_icon, kbd_chip, panel_icon, settings_card_rows,
    settings_row, settings_row_item, settings_row_text, settings_section,
};

impl PaletteView {
    pub(in crate::palette) fn render_settings_sidebar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = PaletteTheme::dark();
        let radii = window_surface_radii(window);
        let mut nav = v_flex().px_2().gap_1();
        for (index, tab) in SettingsTab::ALL.iter().copied().enumerate() {
            let active = tab == self.settings_tab;
            nav = nav.child(
                h_flex()
                    .id(("settings-tab", index))
                    .relative()
                    .items_center()
                    .gap_2()
                    .h(sp(36.))
                    .px_3()
                    .rounded(sp(RADIUS_SM))
                    .cursor_pointer()
                    .when(active, |this| this.bg(theme.row_selected))
                    .when(!active, |this| {
                        this.hover(|style| style.bg(theme.row_hover))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_settings_tab(tab, window, cx);
                    }))
                    .when(active, |this| {
                        this.child(
                            div()
                                .absolute()
                                .left_0()
                                .top(sp(8.))
                                .bottom(sp(8.))
                                .w(sp(3.))
                                .rounded_full()
                                .bg(theme.accent),
                        )
                    })
                    .child(color_or_inline_core_icon(
                        tab.icon(),
                        if active { theme.foreground } else { theme.muted },
                    ))
                    .child(
                        Label::new(tab.nav_title())
                            .text_sm()
                            .font_medium()
                            .whitespace_nowrap()
                            .text_color(if active { theme.foreground } else { theme.muted }),
                    )
                    .test_support(),
            );
        }
        v_flex()
            .w(sp(220.))
            .h_full()
            .flex_shrink_0()
            // GPUI only clips children to a rectangular mask, so the sidebar
            // rounds its own left corners inside the 1px custom window frame.
            // Its right hairline sits well clear of the window's corner curves.
            .rounded_tl(radii.top_left)
            .rounded_bl(radii.bottom_left)
            .bg(theme.panel_bg)
            .border_r_1()
            .border_color(theme.window_border)
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .pt_4()
                    .pb_4()
                    .child(
                        img(Arc::new(Image::from_bytes(
                            ImageFormat::Png,
                            include_bytes!("../../../assets/icon.png").to_vec(),
                        )))
                        .size(sp(24.))
                        .flex_shrink_0(),
                    )
                    .child(
                        Label::new("Settings")
                            .text_lg()
                            .font_semibold()
                            .text_color(theme.foreground),
                    ),
            )
            .child(nav)
            .into_any_element()
    }

    pub(in crate::palette) fn render_settings_page_header(&self) -> AnyElement {
        let theme = PaletteTheme::dark();
        let tab = self.settings_tab;
        v_flex()
            .flex_shrink_0()
            .gap_1()
            .px_4()
            .pt_4()
            .pb_2()
            .child(
                Label::new(tab.title())
                    .text_lg()
                    .font_semibold()
                    .text_color(theme.foreground),
            )
            .child(
                Label::new(tab.description())
                    .text_sm()
                    .text_color(theme.muted),
            )
            .into_any_element()
    }

    pub(in crate::palette) fn render_settings_body(
        &self,
        selects: &SettingsSelects,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match self.settings_tab {
            SettingsTab::General => self.render_settings_general(selects, cx),
            SettingsTab::Clipboard => self.render_settings_clipboard(selects, cx),
            SettingsTab::Shortcuts => self.render_settings_shortcuts(cx),
            SettingsTab::Applications => self.render_settings_applications(cx),
            SettingsTab::About => self.render_settings_about(cx),
        }
    }

    pub(super) fn render_settings_general(
        &self,
        selects: &SettingsSelects,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = PaletteTheme::dark();
        let launcher_hotkey = self.core.settings.launcher_hotkey.display();
        let apps_enabled = !self
            .core
            .settings
            .disabled_kinds
            .contains(&EntryKind::Application);
        let commands_enabled = !self
            .core
            .settings
            .disabled_kinds
            .contains(&EntryKind::Command);
        let system_enabled = !self
            .core
            .settings
            .disabled_kinds
            .contains(&EntryKind::SystemAction);
        let settings_path = crate::storage::settings_path().display().to_string();

        let launcher_row = settings_row(&theme)
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .flex_1()
                    .min_w_0()
                    .child(panel_icon(CoreIcon::Keyboard, &theme))
                    .child(settings_row_text(
                        "Open Mestlauch",
                        "Global shortcut that shows or hides the launcher",
                        &theme,
                    )),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .child(kbd_chip(launcher_hotkey, &theme))
                    .child(
                        Button::new("record-launcher-hotkey")
                            .small()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .outline()
                            .bg(theme.search_bg)
                            .icon(IconName::Pencil)
                            .label("Record")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_launcher_hotkey_recorder(cx);
                            })),
                    ),
            )
            .into_any_element();

        let current_family = self.core.settings.font_family.clone();
        let typed_family = self.font_family_input.read(cx).value().trim().to_string();
        let family_dirty = !typed_family.eq_ignore_ascii_case(&current_family);
        let font_family_row = settings_row(&theme)
            .child(settings_row_text(
                "Font family",
                "Type an installed font family and press Enter",
                &theme,
            ))
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        div()
                            .w(sp(200.))
                            .child(
                                Input::new(&self.font_family_input)
                                    .id("font-family-input")
                                    .small()
                                    .cleanable(false)
                                    .bg(theme.search_bg)
                                    .border_1()
                                    .border_color(theme.search_border)
                                    .aria_label("Font family"),
                            ),
                    )
                    .child(
                        Button::new("apply-font-family")
                            .small()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .outline()
                            .bg(theme.search_bg)
                            .disabled(!family_dirty)
                            .label("Apply")
                            .on_click(cx.listener(|this, _, window, cx| {
                                let family =
                                    this.font_family_input.read(cx).value().trim().to_string();
                                this.set_font_family(family, window, cx);
                            })),
                    ),
            )
            .into_any_element();

        let appearance_rows = vec![
            settings_row_item(
                "Interface scale",
                "Scale the entire launcher layout and text",
                settings_select(&selects.ui_scale, 180.0, "Interface scale"),
                &theme,
            ),
            settings_row_item(
                "Font size",
                "Base text size used throughout the launcher",
                settings_select(&selects.font_size, 180.0, "Font size"),
                &theme,
            ),
            settings_row_item(
                "Font weight",
                "Weight used for body text",
                settings_select(&selects.font_weight, 180.0, "Font weight"),
                &theme,
            ),
            font_family_row,
            settings_row_item(
                "Background material",
                "Window backdrop material",
                settings_select(&selects.background_material, 180.0, "Background material"),
                &theme,
            ),
            settings_row_item(
                "Background opacity",
                "Transparency for Mica and Acrylic materials",
                settings_select_with_disabled(
                    &selects.background_opacity,
                    180.0,
                    "Background opacity",
                    self.core.settings.background_material == BackgroundMaterial::None,
                ),
                &theme,
            ),
            settings_row_item(
                "Window width",
                "Width of the launcher window",
                settings_select(&selects.window_width, 180.0, "Window width"),
                &theme,
            ),
            settings_row_item(
                "Window height",
                "Height of the launcher window when results are visible",
                settings_select(&selects.window_height, 180.0, "Window height"),
                &theme,
            ),
            settings_row_item(
                "Compact empty state",
                "Show only the search bar when there is no query",
                Switch::new("compact-empty-state-switch")
                    .checked(self.core.settings.compact_empty_state)
                    .on_change(cx.listener(|this, value, window, cx| {
                        this.set_compact_empty_state(*value, window, cx);
                    })),
                &theme,
            ),
        ];

        let calculator_rows = vec![
            settings_row_item(
                "Decimal separator",
                "Number formatting for calculator answers",
                settings_select(&selects.decimal_separator, 180.0, "Decimal separator"),
                &theme,
            ),
            settings_row(&theme)
                .child(settings_row_text(
                    "Currency rates",
                    "Rates refresh in the background; refresh now if a conversion looks stale",
                    &theme,
                ))
                .child(
                    Button::new("refresh-currency-rates")
                        .small()
                        .whitespace_nowrap()
                        .flex_shrink_0()
                        .outline()
                        .bg(theme.search_bg)
                        .icon(IconName::RefreshCw)
                        .label("Refresh")
                        .on_click(cx.listener(|this, _, window, cx| {
                            let now = crate::app::now_secs();
                            let effects = this.core.execute(
                                &crate::core::ActionCommand::CalculatorRefreshCurrencies,
                                "",
                                now,
                            );
                            this.apply_effects(effects, window, cx);
                        })),
                )
                .into_any_element(),
        ];

        let visibility_rows = vec![
            self.render_kind_switch(
                "Applications",
                "Show applications in Root Search and keep their hotkeys active",
                EntryKind::Application,
                apps_enabled,
                cx,
            ),
            self.render_kind_switch(
                "Commands",
                "Show built-in commands in Root Search",
                EntryKind::Command,
                commands_enabled,
                cx,
            ),
            self.render_kind_switch(
                "System Actions",
                "Show system actions in Root Search",
                EntryKind::SystemAction,
                system_enabled,
                cx,
            ),
        ];

        let settings_file_row = settings_row(&theme)
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .flex_1()
                    .min_w_0()
                    .child(panel_icon(CoreIcon::Folder, &theme))
                    .child(
                        v_flex()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Label::new("Settings file")
                                    .text_sm()
                                    .text_color(theme.foreground),
                            )
                            .child(
                                Label::new(settings_path.clone())
                                    .text_xs()
                                    .text_color(theme.muted)
                                    .truncate(),
                            ),
                    ),
            )
            .child(
                Button::new("reveal-settings-file")
                    .small()
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .outline()
                    .bg(theme.search_bg)
                    .icon(IconName::FolderOpen)
                    .label("Show in Folder")
                    .on_click(cx.listener(|this, _, window, cx| {
                        let path = crate::storage::settings_path();
                        let now = crate::app::now_secs();
                        let effects = this.core.execute(
                            &crate::core::ActionCommand::RevealPath(path),
                            "",
                            now,
                        );
                        this.apply_effects(effects, window, cx);
                    })),
            )
            .into_any_element();

        let mut inner = v_flex().w_full().max_w(sp(760.)).gap_3();
        inner = inner.child(settings_section(
            CoreIcon::Rocket,
            "Launcher",
            settings_card_rows(vec![launcher_row], &theme),
            &theme,
        ));
        inner = inner.child(settings_section(
            CoreIcon::Sliders,
            "Appearance",
            settings_card_rows(appearance_rows, &theme),
            &theme,
        ));
        inner = inner.child(settings_section(
            CoreIcon::Calculator,
            "Calculator",
            settings_card_rows(calculator_rows, &theme),
            &theme,
        ));
        if !self.hotkey_errors.is_empty() {
            inner = inner.child(
                v_flex()
                    .gap_1()
                    .p_4()
                    .flex_shrink_0()
                    .rounded(sp(RADIUS_MD))
                    .bg(theme.danger_soft)
                    .border_1()
                    .border_color(theme.danger)
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(inline_icon(IconName::TriangleAlert, theme.danger))
                            .child(
                                Label::new("Hotkey registration issues")
                                    .text_sm()
                                    .font_semibold()
                                    .text_color(theme.danger),
                            ),
                    )
                    .children(self.hotkey_errors.iter().map(|error| {
                        Label::new(error.clone())
                            .text_xs()
                            .text_color(theme.muted)
                    })),
            );
        }
        inner = inner.child(settings_section(
            CoreIcon::Eye,
            "Search visibility",
            settings_card_rows(visibility_rows, &theme),
            &theme,
        ));
        inner = inner.child(settings_section(
            CoreIcon::Folder,
            "Settings file",
            settings_card_rows(vec![settings_file_row], &theme),
            &theme,
        ));

        v_flex()
            .id("settings-general")
            .flex_1()
            .min_h_0()
            .px_4()
            .pb_6()
            .overflow_y_scroll()
            .child(inner)
            .test_support()
            .into_any_element()
    }

    pub(super) fn render_kind_switch(
        &self,
        title: &'static str,
        description: &'static str,
        kind: EntryKind,
        checked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = PaletteTheme::dark();
        let slug = match kind {
            EntryKind::Application => "application",
            EntryKind::Command => "command",
            EntryKind::SystemAction => "system-action",
            EntryKind::QueryResult => "query-result",
            EntryKind::Calculator => "calculator",
        };
        let icon = match kind {
            EntryKind::Application => CoreIcon::App,
            EntryKind::Command => CoreIcon::Command,
            EntryKind::SystemAction => CoreIcon::Monitor,
            EntryKind::QueryResult => CoreIcon::Search,
            EntryKind::Calculator => CoreIcon::Calculator,
        };
        settings_row(&theme)
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .flex_1()
                    .min_w_0()
                    .child(panel_icon(icon, &theme))
                    .child(settings_row_text(title, description, &theme)),
            )
            .child(
                Switch::new(format!("kind-switch-{slug}"))
                    .checked(checked)
                    .on_change(cx.listener(move |this, value, _, cx| {
                        this.set_kind_enabled(kind, *value, cx);
                    })),
            )
            .into_any_element()
    }

    pub(super) fn render_settings_about(&self, _cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let settings_path = crate::storage::settings_path().display().to_string();
        let hotkey = self.core.settings.launcher_hotkey.display();
        let inner = v_flex()
            .w_full()
            .max_w(sp(760.))
            .gap_3()
            .child(
                v_flex()
                    .items_center()
                    .gap_2()
                    .pt_4()
                    .child(
                        img(Arc::new(Image::from_bytes(
                            ImageFormat::Png,
                            include_bytes!("../../../assets/icon.png").to_vec(),
                        )))
                        .size(sp(72.))
                        .flex_shrink_0(),
                    )
                    .child(
                        Label::new("Mestlauch")
                            .text_lg()
                            .font_semibold()
                            .text_color(theme.foreground),
                    )
                    .child(
                        Label::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                            .text_sm()
                            .text_color(theme.muted),
                    )
                    .child(
                        Label::new("A fast, keyboard-first launcher built with GPUI Kit.")
                            .text_sm()
                            .text_color(theme.muted),
                    ),
            )
            .child(settings_section(
                CoreIcon::Info,
                "Details",
                settings_card_rows(
                    vec![
                        settings_row_item(
                            "Launcher hotkey",
                            "Press this shortcut to open Mestlauch from anywhere",
                            kbd_chip(hotkey, &theme),
                            &theme,
                        ),
                        settings_row_item(
                            "Settings file",
                            "Changes are saved automatically to this file",
                            Label::new(settings_path)
                                .text_xs()
                                .text_color(theme.muted)
                                .max_w(sp(260.))
                                .truncate()
                                .into_any_element(),
                            &theme,
                        ),
                    ],
                    &theme,
                ),
                &theme,
            ));
        v_flex()
            .id("settings-about")
            .flex_1()
            .min_h_0()
            .px_4()
            .pb_6()
            .overflow_y_scroll()
            .child(inner)
            .test_support()
            .into_any_element()
    }

    pub(in crate::palette) fn render_settings_footer(&self, _cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let show_open = matches!(
            self.settings_tab,
            SettingsTab::Shortcuts | SettingsTab::Applications
        );
        let mut hints = h_flex().items_center().gap_3();
        if show_open {
            hints = hints.child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(Label::new("Open").text_xs().text_color(theme.muted))
                    .child(kbd_chip("Enter", &theme)),
            );
        }
        hints = hints.child(
            h_flex()
                .items_center()
                .gap_2()
                .child(Label::new("Close").text_xs().text_color(theme.muted))
                .child(kbd_chip("Esc", &theme)),
        );
        h_flex()
            .flex_shrink_0()
            .h(sp(36.))
            .px_4()
            .items_center()
            .justify_between()
            .border_t_1()
            .border_color(theme.window_border)
            .child(
                Label::new("Changes are saved automatically")
                    .text_xs()
                    .text_color(theme.subtle),
            )
            .child(hints)
            .into_any_element()
    }
}
