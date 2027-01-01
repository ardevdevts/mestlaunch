use rune::{Cx, El, ScrollSpec, Transition, Tx, col, row, text};
use rune_kit::{Callout, Kit, Sidebar, SidebarRow, TextInput};

use crate::core::{ActionCommand, EntryKind, Icon as CoreIcon, SettingsTab};
use crate::ui::{self, color_icon_for, mono_icon};

use super::super::settings_controls::{parse_opacity_percent, SelectKind};
use super::super::PaletteView;
use super::widgets::{
    app_icon, kbd_chip, outline_button, panel_icon, settings_card_rows, settings_row_item,
    settings_row_with_leading, settings_section, settings_select_button, switch,
};

pub fn settings_view(s: &PaletteView, cx: &mut Cx<PaletteView>) -> El {
    cx.keyboard_focus_only();
    let k = &s.kit;
    let mut layer = Vec::new();
    let sidebar = render_settings_sidebar(s);
    let page_header = render_settings_page_header(s);
    let body = match s.settings_tab {
        SettingsTab::General => render_settings_general(s, &mut layer),
        SettingsTab::Clipboard => super::settings_clipboard::render_settings_clipboard(s, &mut layer),
        SettingsTab::Shortcuts => super::settings_lists::render_settings_shortcuts(s),
        SettingsTab::Applications => super::settings_lists::render_settings_applications(s),
        SettingsTab::Files => super::settings_files::render_settings_files(s, &mut layer),
        SettingsTab::About => render_settings_about(s),
    }
    .transition(
        Transition::offset(0.0, ui::sp(4.0)).combined(Transition::opacity()),
    )
    .transition_motion(k.motion.control, k.motion.control);
    let footer = render_settings_footer(s);
    let root = col()
        .key("settings-root")
        .w_full()
        .h_full()
        .fill(k.c.page)
        .child(
            row()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .child(sidebar)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .min_h(0.0)
                        .h_full()
                        .child(page_header)
                        .child(body)
                        .child(footer),
                ),
        );
    if let Some(modal) = s.modal.clone() {
        super::results::render_modal(s, modal, &mut layer);
    }
    if let Some((message, _)) = s.toast.clone() {
        super::push_toast(&mut layer, message, k);
    }
    rune_kit::root(root, layer)
}

fn render_settings_sidebar(s: &PaletteView) -> El {
    let k = &s.kit;
    let mut sidebar = Sidebar::new()
        .label("Settings")
        .inset(ui::sp(8.0))
        .row_height(ui::sp(36.0))
        .header_padding(ui::sp(16.0), ui::sp(8.0))
        .header(
            row()
                .items_center()
                .gap(ui::sp(8.0))
                .child(app_icon(s, 24.0))
                .child(
                    text("Settings")
                        .font(k.ty.body_medium)
                        .color(k.c.text_base),
                ),
        );
    for (index, tab) in SettingsTab::ALL.iter().copied().enumerate() {
        let active = tab == s.settings_tab;
        let glyph = color_icon_for(tab.icon())
            .map(|icon| icon.icon())
            .unwrap_or_else(|| mono_icon(tab.icon()));
        let item = SidebarRow::new(tab.nav_title())
            .icon(glyph)
            .height(ui::sp(36.0))
            .selected(active)
            .on_select(move |s: &mut PaletteView, tx: &mut Tx| {
                s.set_settings_tab(tab, tx);
            })
            .build(k)
            .key(format!("settings-tab-{index}"));
        sidebar = sidebar.child(item);
    }
    col()
        .w(ui::sp(220.0))
        .h_full()
        .fill(k.c.bg_base)
        .border_sides([0.0, ui::sp(1.0), 0.0, 0.0], k.c.border_base)
        .child(sidebar.build(k))
}

fn render_settings_page_header(s: &PaletteView) -> El {
    let k = &s.kit;
    let tab = s.settings_tab;
    col()
        .gap(ui::sp(4.0))
        .px(ui::sp(16.0))
        .pt(ui::sp(16.0))
        .pb(ui::sp(8.0))
        .child(
            text(tab.title())
                .font(k.ty.body_medium)
                .color(k.c.text_base),
        )
        .child(
            text(tab.description())
                .font(k.ty.ui)
                .color(k.c.text_muted),
        )
}

fn render_settings_general(s: &PaletteView, layer: &mut Vec<El>) -> El {
    let k = &s.kit;
    let settings = &s.core.settings;
    let launcher_hotkey = settings.launcher_hotkey.display();
    let apps_enabled = !settings.disabled_kinds.contains(&EntryKind::Application);
    let commands_enabled = !settings.disabled_kinds.contains(&EntryKind::Command);
    let system_enabled = !settings.disabled_kinds.contains(&EntryKind::SystemAction);
    let settings_path = crate::storage::settings_path().display().to_string();

    let launcher_row = settings_row_with_leading(
        "Open Mestlauch",
        "Global shortcut that shows or hides the launcher",
        vec![panel_icon(CoreIcon::Keyboard, k)],
        vec![
            kbd_chip(launcher_hotkey, k),
            outline_button(
                "record-launcher-hotkey",
                "Record",
                Some(CoreIcon::Pencil),
                false,
                k,
                |s, _tx| s.open_launcher_hotkey_recorder(),
            ),
        ],
        k,
    );

    let current_family = settings.font_family.clone();
    let typed_family = s.font_family_input.text.trim().to_string();
    let family_dirty = !typed_family.eq_ignore_ascii_case(&current_family);
    let font_input = TextInput::new(&s.font_family_input)
        .label("Font family")
        .placeholder(if cfg!(windows) {
            "Font family, e.g. Segoe UI"
        } else {
            "Font family, e.g. Noto Sans"
        })
        .width(Some(ui::sp(200.0)))
        .on_edit(|s: &mut PaletteView| &mut s.font_family_input)
        .on_submit(|s: &mut PaletteView, tx: &mut Tx| {
            let family = s.font_family_input.text.trim().to_string();
            s.set_font_family(family, tx);
        })
        .build(k)
        .key("font-family-input");
    let font_family_row = settings_row_with_leading(
        "Font family",
        "Type an installed font family and press Enter",
        vec![],
        vec![
            font_input,
            outline_button(
                "apply-font-family",
                "Apply",
                None,
                !family_dirty,
                k,
                |s, tx| {
                    let family = s.font_family_input.text.trim().to_string();
                    s.set_font_family(family, tx);
                },
            ),
        ],
        k,
    );

    let opacity_input = TextInput::new(&s.window_opacity_input)
        .label("Window opacity")
        .placeholder("0–100")
        .width(Some(ui::sp(110.0)))
        .on_edit(|s: &mut PaletteView| &mut s.window_opacity_input)
        .on_submit(|s: &mut PaletteView, tx: &mut Tx| {
            if let Some(opacity) = parse_opacity_percent(&s.window_opacity_input.text) {
                s.set_window_opacity(opacity, tx);
            }
        })
        .build(k)
        .key("window-opacity-input");
    let opacity_dirty = parse_opacity_percent(&s.window_opacity_input.text)
        .is_some_and(|opacity| (opacity - settings.window_opacity).abs() > 0.0005);
    let window_opacity_row = settings_row_with_leading(
        "Window opacity",
        "Type a percentage from 0 to 100 and press Enter or Apply",
        vec![],
        vec![
            opacity_input,
            outline_button(
                "apply-window-opacity",
                "Apply",
                None,
                !opacity_dirty,
                k,
                |s, tx| {
                    if let Some(opacity) = parse_opacity_percent(&s.window_opacity_input.text) {
                        s.set_window_opacity(opacity, tx);
                    }
                },
            ),
        ],
        k,
    );

    let appearance_rows = vec![
        settings_row_item(
            "Interface scale",
            "Scale the entire launcher layout and text",
            settings_select_button(s, SelectKind::UiScale, 180.0, "Interface scale", false, k, layer),
            k,
        ),
        settings_row_item(
            "Font size",
            "Base text size used throughout the launcher",
            settings_select_button(s, SelectKind::FontSize, 180.0, "Font size", false, k, layer),
            k,
        ),
        settings_row_item(
            "Font weight",
            "Weight used for body text",
            settings_select_button(s, SelectKind::FontWeight, 180.0, "Font weight", false, k, layer),
            k,
        ),
        font_family_row,
        settings_row_item(
            "Blur backdrop",
            "Gaussian blur sigma of the translucent window backdrop",
            settings_select_button(
                s,
                SelectKind::WindowBlurSigma,
                180.0,
                "Blur backdrop",
                false,
                k,
                layer,
            ),
            k,
        ),
        window_opacity_row,
        settings_row_item(
            "Window width",
            "Width of the launcher window",
            settings_select_button(s, SelectKind::WindowWidth, 180.0, "Window width", false, k, layer),
            k,
        ),
        settings_row_item(
            "Window height",
            "Height of the launcher window when results are visible",
            settings_select_button(s, SelectKind::WindowHeight, 180.0, "Window height", false, k, layer),
            k,
        ),
        settings_row_item(
            "Window border radius",
            "Corner rounding of the launcher window",
            settings_select_button(
                s,
                SelectKind::WindowRadius,
                180.0,
                "Window border radius",
                false,
                k,
                layer,
            ),
            k,
        ),
        settings_row_item(
            "Compact empty state",
            "Show only the search bar when there is no query",
            switch(
                "compact-empty-state-switch",
                "Compact empty state",
                settings.compact_empty_state,
                k,
                |s, tx| {
                    let enabled = !s.core.settings.compact_empty_state;
                    s.set_compact_empty_state(enabled, tx);
                },
            ),
            k,
        ),
    ];

    let calculator_rows = vec![
        settings_row_item(
            "Decimal separator",
            "Number formatting for calculator answers",
            settings_select_button(
                s,
                SelectKind::DecimalSeparator,
                180.0,
                "Decimal separator",
                false,
                k,
                layer,
            ),
            k,
        ),
        settings_row_with_leading(
            "Currency rates",
            "Rates refresh in the background; refresh now if a conversion looks stale",
            vec![],
            vec![outline_button(
                "refresh-currency-rates",
                "Refresh",
                Some(CoreIcon::RefreshCw),
                false,
                k,
                |s, tx| {
                    let now = crate::app::now_secs();
                    let effects = s.core.execute(
                        &ActionCommand::CalculatorRefreshCurrencies,
                        "",
                        now,
                    );
                    s.apply_effects(effects, tx);
                },
            )],
            k,
        ),
    ];

    let visibility_rows = vec![
        render_kind_switch(
            "Applications",
            "Show applications in Root Search and keep their hotkeys active",
            EntryKind::Application,
            apps_enabled,
            k,
        ),
        render_kind_switch(
            "Commands",
            "Show built-in commands in Root Search",
            EntryKind::Command,
            commands_enabled,
            k,
        ),
        render_kind_switch(
            "System Actions",
            "Show system actions in Root Search",
            EntryKind::SystemAction,
            system_enabled,
            k,
        ),
    ];

    let settings_file_row = settings_row_with_leading(
        "Settings file",
        &settings_path,
        vec![panel_icon(CoreIcon::Folder, k)],
        vec![outline_button(
            "reveal-settings-file",
            "Show in Folder",
            Some(CoreIcon::FolderOpen),
            false,
            k,
            |s, tx| {
                let path = crate::storage::settings_path();
                let now = crate::app::now_secs();
                let effects = s
                    .core
                    .execute(&ActionCommand::RevealPath(path), "", now);
                s.apply_effects(effects, tx);
            },
        )],
        k,
    );

    let mut inner = col().w_full().max_w(ui::sp(760.0)).gap(ui::sp(12.0));
    inner = inner.child(settings_section(
        CoreIcon::Rocket,
        "Launcher",
        settings_card_rows(vec![launcher_row], k),
        k,
    ));
    inner = inner.child(settings_section(
        CoreIcon::Sliders,
        "Appearance",
        settings_card_rows(appearance_rows, k),
        k,
    ));
    inner = inner.child(settings_section(
        CoreIcon::Calculator,
        "Calculator",
        settings_card_rows(calculator_rows, k),
        k,
    ));
    if !s.hotkey_errors.is_empty() {
        let mut issues = Callout::danger().title("Hotkey registration issues");
        for error in &s.hotkey_errors {
            issues = issues.child(
                text(error.clone())
                    .font(k.ty.small)
                    .color(k.c.text_muted),
            );
        }
        inner = inner.child(issues.build(k));
    }
    inner = inner.child(settings_section(
        CoreIcon::Eye,
        "Search visibility",
        settings_card_rows(visibility_rows, k),
        k,
    ));
    inner = inner.child(settings_section(
        CoreIcon::Folder,
        "Settings file",
        settings_card_rows(vec![settings_file_row], k),
        k,
    ));

    col()
        .key("settings-general")
        .grow(1.0)
        .min_h(0.0)
        .px(ui::sp(16.0))
        .pb(ui::sp(24.0))
        .scroll(ScrollSpec::default())
        .child(inner)
}

fn render_kind_switch(
    title: &'static str,
    description: &'static str,
    kind: EntryKind,
    checked: bool,
    k: &Kit,
) -> El {
    let slug = match kind {
        EntryKind::Application => "application",
        EntryKind::Command => "command",
        EntryKind::SystemAction => "system-action",
        EntryKind::File => "file",
        EntryKind::QueryResult => "query-result",
        EntryKind::Calculator => "calculator",
    };
    let icon = match kind {
        EntryKind::Application => CoreIcon::App,
        EntryKind::Command => CoreIcon::Command,
        EntryKind::SystemAction => CoreIcon::Monitor,
        EntryKind::File => CoreIcon::Files,
        EntryKind::QueryResult => CoreIcon::Search,
        EntryKind::Calculator => CoreIcon::Calculator,
    };
    settings_row_with_leading(
        title,
        description,
        vec![panel_icon(icon, k)],
        vec![switch(
            format!("kind-switch-{slug}"),
            title,
            checked,
            k,
            move |s: &mut PaletteView, tx: &mut Tx| {
                let checked = s
                    .core
                    .settings
                    .disabled_kinds
                    .contains(&kind);
                s.set_kind_enabled(kind, checked, tx);
            },
        )],
        k,
    )
}

fn render_settings_about(s: &PaletteView) -> El {
    let k = &s.kit;
    let settings_path = crate::storage::settings_path().display().to_string();
    let hotkey = s.core.settings.launcher_hotkey.display();
    let inner = col()
        .w_full()
        .max_w(ui::sp(760.0))
        .gap(ui::sp(12.0))
        .child(
            col()
                .items_center()
                .gap(ui::sp(8.0))
                .pt(ui::sp(16.0))
                .child(app_icon(s, 72.0))
                .child(
                    text("Mestlauch")
                        .font(k.ty.body_medium)
                        .color(k.c.text_base),
                )
                .child(
                    text(format!("Version {}", env!("CARGO_PKG_VERSION")))
                        .font(k.ty.ui)
                        .color(k.c.text_muted),
                )
                .child(
                    text("A fast, keyboard-first launcher built with Rune.")
                        .font(k.ty.ui)
                        .color(k.c.text_muted),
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
                        kbd_chip(hotkey, k),
                        k,
                    ),
                    settings_row_item(
                        "Settings file",
                        "Changes are saved automatically to this file",
                        text(settings_path)
                            .font(k.ty.small)
                            .color(k.c.text_muted)
                            .max_w(ui::sp(260.0))
                            .truncate(),
                        k,
                    ),
                ],
                k,
            ),
            k,
        ));
    col()
        .key("settings-about")
        .grow(1.0)
        .min_h(0.0)
        .px(ui::sp(16.0))
        .pb(ui::sp(24.0))
        .scroll(ScrollSpec::default())
        .child(inner)
}

fn render_settings_footer(s: &PaletteView) -> El {
    let k = &s.kit;
    let show_open = matches!(
        s.settings_tab,
        SettingsTab::Shortcuts | SettingsTab::Applications
    );
    let mut hints = row().items_center().gap(ui::sp(12.0));
    if show_open {
        hints = hints.child(
            row()
                .items_center()
                .gap(ui::sp(8.0))
                .child(text("Open").font(k.ty.small).color(k.c.text_muted))
                .child(kbd_chip("Enter", k)),
        );
    }
    hints = hints.child(
        row()
            .items_center()
            .gap(ui::sp(8.0))
            .child(text("Close").font(k.ty.small).color(k.c.text_muted))
            .child(kbd_chip("Esc", k)),
    );
    row()
        .h(ui::sp(36.0))
        .px(ui::sp(16.0))
        .items_center()
        .justify_between()
        .border_sides([ui::sp(1.0), 0.0, 0.0, 0.0], k.c.border_base)
        .child(
            text("Changes are saved automatically")
                .font(k.ty.small)
                .color(k.c.text_faint),
        )
        .child(hints)
}

