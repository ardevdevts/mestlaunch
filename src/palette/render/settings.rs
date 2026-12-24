use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::settings::BackgroundMaterial;
use crate::core::{EntryKind, Icon as CoreIcon, SettingsTab};
use crate::ui::{PaletteTheme, RADIUS_MD, sp};

use super::super::PaletteView;
use super::widgets::{
    icon_tile, inline_core_icon, inline_icon, kbd_chip, option_chip, setting_field,
    settings_card, settings_card_row, settings_section,
};

impl PaletteView {
    pub(in crate::palette) fn render_settings_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let mut tabs = h_flex().gap_1();
        for (index, tab) in SettingsTab::ALL.iter().copied().enumerate() {
            let active = tab == self.settings_tab;
            tabs = tabs.child(
                h_flex()
                    .id(("settings-tab", index))
                    .items_center()
                    .gap_1p5()
                    .px_3()
                    .py_1p5()
                    .whitespace_nowrap()
                    .flex_shrink_0()
                    .rounded_full()
                    .cursor_pointer()
                    .text_xs()
                    .font_medium()
                    .when(active, |this| {
                        this.bg(theme.row_selected).text_color(theme.foreground)
                    })
                    .when(!active, |this| {
                        this.text_color(theme.muted)
                            .hover(|style| style.bg(theme.row_hover).text_color(theme.foreground))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.set_settings_tab(tab, window, cx);
                    }))
                    .child(inline_core_icon(
                        tab.icon(),
                        if active { theme.foreground } else { theme.muted },
                    ))
                    .child(tab.title()),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.window_border)
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        Label::new("Settings")
                            .text_lg()
                            .font_semibold()
                            .text_color(theme.foreground),
                    ),
            )
            .child(tabs)
            .into_any_element()
    }

    pub(in crate::palette) fn render_settings_body(&self, cx: &mut Context<Self>) -> AnyElement {
        match self.settings_tab {
            SettingsTab::General => self.render_settings_general(cx),
            SettingsTab::Clipboard => self.render_settings_clipboard(cx),
            SettingsTab::Shortcuts => self.render_settings_shortcuts(cx),
            SettingsTab::Applications => self.render_settings_applications(cx),
            SettingsTab::About => self.render_settings_about(cx),
        }
    }

    pub(super) fn render_settings_general(&self, cx: &mut Context<Self>) -> AnyElement {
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

        let mut content = v_flex()
            .id("settings-general")
            .flex_1()
            .min_h_0()
            .px_4()
            .py_3()
            .gap_4()
            .overflow_y_scroll();
        content = content.child(settings_section(
            CoreIcon::Rocket,
            "Launcher",
            settings_card_row(&theme)
                .justify_between()
                .child(
                    h_flex()
                        .items_center()
                        .gap_3()
                        .flex_1()
                        .min_w_0()
                        .child(icon_tile(
                            CoreIcon::Keyboard,
                            theme.accent,
                            theme.accent_soft,
                        ))
                        .child(
                            v_flex()
                                .gap_0p5()
                                .child(
                                    Label::new("Open Mestlauch")
                                        .text_sm()
                                        .text_color(theme.foreground),
                                )
                                .child(
                                    Label::new(
                                        "Global shortcut that shows or hides the launcher",
                                    )
                                    .text_xs()
                                    .text_color(theme.muted),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(kbd_chip(launcher_hotkey, &theme))
                        .child(
                            Button::new("record-launcher-hotkey")
                                .small()
                                .whitespace_nowrap()
                                .flex_shrink_0()
                                .icon(IconName::Pencil)
                                .label("Record")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_launcher_hotkey_recorder(cx);
                                })),
                        ),
                ),
            &theme,
        ));
        let mut scale_chips = h_flex().gap_1p5().flex_wrap();
        for (index, scale) in [0.8f32, 0.9, 1.0, 1.1, 1.2, 1.3].into_iter().enumerate() {
            let selected = (self.core.settings.ui_scale - scale).abs() < 0.01;
            scale_chips = scale_chips.child(option_chip(
                ("scale-chip", index),
                format!("{}%", (scale * 100.0).round() as i32),
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_ui_scale(scale, window, cx);
                }),
            ));
        }
        let mut size_chips = h_flex().gap_1p5().flex_wrap();
        for (index, size) in [12.0f32, 13.0, 14.0, 15.0, 16.0, 18.0, 20.0]
            .into_iter()
            .enumerate()
        {
            let selected = (self.core.settings.font_size - size).abs() < 0.01;
            size_chips = size_chips.child(option_chip(
                ("font-size-chip", index),
                format!("{}", size as i32),
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_font_size(size, window, cx);
                }),
            ));
        }
        let mut weight_chips = h_flex().gap_1p5().flex_wrap();
        for (index, (label, weight)) in [
            ("Regular", 400u16),
            ("Medium", 500),
            ("Semibold", 600),
            ("Bold", 700),
        ]
        .into_iter()
        .enumerate()
        {
            let selected = self.core.settings.font_weight == weight;
            weight_chips = weight_chips.child(option_chip(
                ("font-weight-chip", index),
                label,
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_font_weight(weight, window, cx);
                }),
            ));
        }
        let mut family_chips = h_flex().gap_1p5().flex_wrap();
        for (index, family) in [
            "Segoe UI",
            "Inter",
            "Arial",
            "Consolas",
            "Cascadia Code",
            "JetBrains Mono",
        ]
        .into_iter()
        .enumerate()
        {
            let selected = self
                .core
                .settings
                .font_family
                .eq_ignore_ascii_case(family);
            family_chips = family_chips.child(option_chip(
                ("font-family-chip", index),
                family,
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_font_family(family.to_string(), window, cx);
                }),
            ));
        }
        let mut material_chips = h_flex().gap_1p5().flex_wrap();
        for (index, material) in BackgroundMaterial::ALL.into_iter().enumerate() {
            let selected = self.core.settings.background_material == material;
            material_chips = material_chips.child(option_chip(
                ("background-material-chip", index),
                material.label(),
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_background_material(material, window, cx);
                }),
            ));
        }
        let mut opacity_chips = h_flex().gap_1p5().flex_wrap();
        for (index, opacity) in [0.4f32, 0.55, 0.7, 0.85, 1.0].into_iter().enumerate() {
            let selected = (self.core.settings.background_opacity - opacity).abs() < 0.01;
            opacity_chips = opacity_chips.child(option_chip(
                ("background-opacity-chip", index),
                format!("{}%", (opacity * 100.0).round() as i32),
                selected,
                &theme,
                cx.listener(move |this, _, window, cx| {
                    this.set_background_opacity(opacity, window, cx);
                }),
            ));
        }
        content = content.child(settings_section(
            CoreIcon::Sliders,
            "Appearance",
            settings_card(&theme)
                .child(setting_field(
                    "Interface scale",
                    "Scale the entire launcher layout and text",
                    scale_chips,
                    &theme,
                ))
                .child(setting_field(
                    "Font size",
                    "Base text size in logical pixels",
                    size_chips,
                    &theme,
                ))
                .child(setting_field(
                    "Font weight",
                    "Weight used for body text",
                    weight_chips,
                    &theme,
                ))
                .child(setting_field(
                    "Font family",
                    "Type a font family and press Enter, or pick a preset",
                    v_flex()
                        .gap_1p5()
                        .child(
                            h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            Input::new(&self.font_family_input)
                                                .cleanable(false),
                                        ),
                                )
                                .child(
                                    Button::new("apply-font-family")
                                        .small()
                                        .whitespace_nowrap()
                                        .flex_shrink_0()
                                        .label("Apply")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let family = this
                                                .font_family_input
                                                .read(cx)
                                                .value()
                                                .trim()
                                                .to_string();
                                            this.set_font_family(family, window, cx);
                                        })),
                                ),
                        )
                        .child(family_chips),
                    &theme,
                ))
                .child(setting_field(
                    "Background material",
                    "Window backdrop material",
                    material_chips,
                    &theme,
                ))
                .child(setting_field(
                    "Background opacity",
                    "Transparency for Mica and Acrylic materials",
                    opacity_chips,
                    &theme,
                )),
            &theme,
        ));
        if !self.hotkey_errors.is_empty() {
            content = content.child(
                v_flex()
                    .gap_1()
                    .p_3()
                    .flex_shrink_0()
                    .rounded(sp(RADIUS_MD))
                    .bg(theme.search_bg)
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
        content = content.child(settings_section(
            CoreIcon::Eye,
            "Search visibility",
            v_flex()
                .gap_2()
                .child(self.render_kind_switch(
                    "Applications",
                    "Show applications in Root Search and keep their hotkeys active",
                    EntryKind::Application,
                    apps_enabled,
                    cx,
                ))
                .child(self.render_kind_switch(
                    "Commands",
                    "Show built-in commands in Root Search",
                    EntryKind::Command,
                    commands_enabled,
                    cx,
                ))
                .child(self.render_kind_switch(
                    "System Actions",
                    "Show system actions in Root Search",
                    EntryKind::SystemAction,
                    system_enabled,
                    cx,
                )),
            &theme,
        ));
        content = content.child(settings_section(
            CoreIcon::Folder,
            "Settings file",
            settings_card_row(&theme)
                .child(icon_tile(CoreIcon::Folder, theme.muted, theme.tile_bg))
                .child(
                    Label::new(settings_path)
                        .text_xs()
                        .text_color(theme.muted)
                        .flex_1()
                        .min_w_0(),
                ),
            &theme,
        ));
        content.into_any_element()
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
        };
        let icon = match kind {
            EntryKind::Application => CoreIcon::App,
            EntryKind::Command => CoreIcon::Command,
            EntryKind::SystemAction => CoreIcon::Monitor,
            EntryKind::QueryResult => CoreIcon::Search,
        };
        h_flex()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded(sp(RADIUS_MD))
            .bg(theme.search_bg)
            .border_1()
            .border_color(theme.window_border)
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .flex_1()
                    .min_w_0()
                    .child(icon_tile(icon, theme.muted, theme.tile_bg))
                    .child(
                        v_flex()
                            .gap_0p5()
                            .child(
                                Label::new(title)
                                    .text_sm()
                                    .text_color(theme.foreground)
                                    .truncate(),
                            )
                            .child(
                                Label::new(description)
                                    .text_xs()
                                    .text_color(theme.muted),
                            ),
                    ),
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
        v_flex()
            .flex_1()
            .p_4()
            .gap_3()
            .items_center()
            .justify_center()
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
            )
            .child(
                Label::new(format!(
                    "Press {} to open Mestlauch from anywhere.",
                    self.core.settings.launcher_hotkey.display()
                ))
                .text_xs()
                .text_color(theme.muted),
            )
            .into_any_element()
    }

    pub(in crate::palette) fn render_settings_footer(&self, _cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let show_open = matches!(
            self.settings_tab,
            SettingsTab::Shortcuts | SettingsTab::Applications
        );
        let mut pill = h_flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .whitespace_nowrap()
            .flex_shrink_0()
            .rounded_full()
            .bg(theme.pill_bg)
            .border_1()
            .border_color(theme.pill_border);
        if show_open {
            pill = pill
                .child(inline_core_icon(CoreIcon::Play, theme.muted))
                .child(Label::new("Open").text_xs().text_color(theme.muted))
                .child(kbd_chip("Enter", &theme))
                .child(div().w(sp(1.)).h(sp(14.)).bg(theme.window_border));
        }
        pill = pill
            .child(inline_core_icon(CoreIcon::X, theme.muted))
            .child(Label::new("Close").text_xs().text_color(theme.muted))
            .child(kbd_chip("Esc", &theme));
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(sp(80.))
            .flex()
            .flex_row()
            .items_end()
            .justify_end()
            .px_4()
            .pb_4()
            .bg(linear_gradient(
                180.0,
                linear_color_stop(theme.fade, 0.0),
                linear_color_stop(theme.window_bg, 1.0),
            ))
            .child(pill)
            .into_any_element()
    }
}
