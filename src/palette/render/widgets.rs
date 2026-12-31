use rune::{Color, El, Icon as RuneIcon, Tx, col, el, icon, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, Divider, IconButton, IconButtonVariant, Keybind, Kit,
    ListRow, Select, SelectAppearance, SelectOption, Switch, TextInput,
};

use crate::core::clipboard::{parse_color, ClipboardFilter, ClipboardItem, ClipboardKind};
use crate::core::settings::{BackgroundMaterial, ClipboardPrimaryAction, DecimalSeparator};
use crate::core::{Entry, Icon};
use crate::ui::{
    self, color_icon_for, entry_color_icon, icon_tint, mono_icon, ColorIcon, ACTION_ICON_SIZE,
    ICON_SIZE, INLINE_ICON_SIZE, RADIUS_SM,
};

use super::super::settings_controls::{options_for, SelectKind};
use super::super::PaletteView;

pub(super) fn inline_icon(icon: Icon, color: Color) -> El {
    icon_el(mono_icon(icon), INLINE_ICON_SIZE, color)
}

pub(super) fn icon_el(source: &'static RuneIcon, size: f32, color: Color) -> El {
    icon(source, ui::sp(size)).color(color)
}

pub(super) fn mono_core_icon(icon: Icon, size: f32, color: Color) -> El {
    icon_el(mono_icon(icon), size, color)
}

pub(super) fn color_icon(color: ColorIcon, size: f32) -> El {
    icon(color.icon(), ui::sp(size))
}

pub(super) fn color_or_inline_core_icon(icon: Icon, color: Color) -> El {
    match color_icon_for(icon) {
        Some(color) => color_icon(color, INLINE_ICON_SIZE),
        None => inline_icon(icon, color),
    }
}

pub(super) fn panel_icon(icon: Icon, k: &Kit) -> El {
    match color_icon_for(icon) {
        Some(color) => color_icon(color, ICON_SIZE),
        None => icon_tile_sized(icon, k.c.text_muted, k.c.layer_02, ICON_SIZE),
    }
}

pub(super) fn action_icon(icon: Icon, danger: bool, k: &Kit) -> El {
    let color = if danger { k.c.danger.fg } else { k.c.text_base };
    mono_core_icon(icon, ACTION_ICON_SIZE, color)
}

pub(super) fn clipboard_filter_title(filter: ClipboardFilter) -> &'static str {
    match filter {
        ClipboardFilter::All => "All Types",
        ClipboardFilter::Text => "Text",
        ClipboardFilter::Links => "Links",
        ClipboardFilter::Emails => "Emails",
        ClipboardFilter::Images => "Images",
        ClipboardFilter::Files => "Files",
        ClipboardFilter::Colors => "Colors",
    }
}

pub(super) fn clipboard_row_icon(item: &ClipboardItem, k: &Kit) -> El {
    match item.kind {
        ClipboardKind::Color => {
            let color = item
                .text
                .as_deref()
                .and_then(parse_color)
                .map(Color::srgb)
                .unwrap_or(k.c.text_muted);
            el()
                .size(ui::sp(16.0), ui::sp(16.0))
                .radius(ui::sp(8.0))
                .fill(color)
                .border(ui::sp(1.0), k.c.border_base)
        }
        ClipboardKind::Text => color_or_inline_core_icon(Icon::FileText, k.c.text_muted),
        ClipboardKind::Link => color_or_inline_core_icon(Icon::Link, k.c.text_muted),
        ClipboardKind::Email => color_or_inline_core_icon(Icon::Mail, k.c.text_muted),
        ClipboardKind::Image => color_or_inline_core_icon(Icon::Image, k.c.text_muted),
        ClipboardKind::Files => color_or_inline_core_icon(Icon::Files, k.c.text_muted),
    }
}

pub(super) fn clipboard_info_row(label: &str, value: El, k: &Kit) -> El {
    row()
        .items_center()
        .justify_between()
        .gap(ui::sp(12.0))
        .min_h(ui::sp(24.0))
        .child(text(label).font(k.ty.ui).color(k.c.text_muted))
        .child(value)
}

pub(super) fn icon_tile_sized(icon: Icon, color: Color, bg: Color, size: f32) -> El {
    el()
        .center()
        .size(ui::sp(size), ui::sp(size))
        .radius(ui::sp(RADIUS_SM))
        .fill(bg)
        .child(mono_core_icon(icon, size * 0.6, color))
}

pub(super) fn section_heading(icon: Icon, title: &str, k: &Kit) -> El {
    row()
        .items_center()
        .gap(ui::sp(8.0))
        .child(color_or_inline_core_icon(icon, k.c.text_muted))
        .child(
            text(title)
                .font(k.ty.ui_medium)
                .color(k.c.text_base),
        )
}

pub(super) fn section_header_icon(title: &str, k: &Kit) -> El {
    let color = match title {
        "Favorites" => Some(ColorIcon::Star),
        "Suggestions" => Some(ColorIcon::Sparkles),
        "Applications" => Some(ColorIcon::App),
        "Commands" => Some(ColorIcon::Command),
        "System Actions" => Some(ColorIcon::Monitor),
        "Results" => Some(ColorIcon::Search),
        _ => None,
    };
    match color {
        Some(icon) => color_icon(icon, INLINE_ICON_SIZE),
        None => inline_icon(Icon::List, k.c.text_muted),
    }
}

pub(super) fn shortcut_symbol(token: &str) -> &str {
    match token.trim() {
        "Ctrl" | "Control" => "⌃",
        "Alt" | "Option" => "⌥",
        "Shift" => "⇧",
        "Win" | "Super" | "Cmd" | "Meta" => {
            if cfg!(windows) {
                "⊞"
            } else {
                "Super"
            }
        }
        "Enter" | "Return" => "↵",
        "Esc" | "Escape" => "⎋",
        "Tab" => "⇥",
        "Backspace" => "⌫",
        "Delete" | "Del" => "⌦",
        "Space" => "␣",
        "Up" => "↑",
        "Down" => "↓",
        "Left" => "←",
        "Right" => "→",
        other => other,
    }
}

pub(super) fn keybind(keys: &[String], k: &Kit) -> El {
    Keybind::new(keys).keep_case().build(k)
}

pub(super) fn kbd_chip(label: impl Into<String>, k: &Kit) -> El {
    let label = label.into();
    let keys: Vec<String> = label
        .split('+')
        .map(|token| shortcut_symbol(token).to_string())
        .collect();
    keybind(&keys, k)
}

pub(super) fn kbd_symbol_chip(symbol: impl Into<String>, k: &Kit) -> El {
    let symbol = symbol.into();
    Keybind::new(&[symbol]).keep_case().build(k)
}

pub(super) fn entry_icon(view: &PaletteView, entry: &Entry, k: &Kit) -> El {
    entry_icon_sized(view, entry, ICON_SIZE, k)
}

pub(super) fn entry_icon_sized(
    view: &PaletteView,
    entry: &Entry,
    size: f32,
    k: &Kit,
) -> El {
    if let Some(pixels) = view.entry_icons.get(&entry.id) {
        el()
            .size(ui::sp(size), ui::sp(size))
            .radius(ui::sp(RADIUS_SM))
            .pixels(pixels)
    } else if let Some(color) = entry_color_icon(entry) {
        color_icon(color, size)
    } else {
        icon_tile_sized(entry.icon, icon_tint(entry), k.c.layer_02, size)
    }
}

pub(super) fn app_icon(view: &PaletteView, size: f32) -> El {
    el()
        .size(ui::sp(size), ui::sp(size))
        .radius(ui::sp(RADIUS_SM))
        .pixels(&view.app_icon)
}

pub(super) fn search_box(
    view: &PaletteView,
    placeholder: &str,
    on_change: fn(&mut PaletteView, &mut Tx),
    k: &Kit,
) -> El {
    TextInput::new(&view.settings_search_input)
        .placeholder(placeholder)
        .label("Search commands and applications")
        .leading_icon(&k.glyph.search)
        .width(None)
        .on_edit(|s: &mut PaletteView| &mut s.settings_search_input)
        .on_change(on_change)
        .build(k)
        .key("settings-search-input")
}

pub(super) fn settings_card_rows(rows: Vec<El>, k: &Kit) -> El {
    let mut card = col()
        .radius(k.radius.md)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .clip_rounded(k.radius.md);
    for (index, row_el) in rows.into_iter().enumerate() {
        if index > 0 {
            card = card.child(Divider::horizontal().build(k));
        }
        card = card.child(row_el);
    }
    card
}

pub(super) fn settings_row_item(
    title: &str,
    description: &str,
    control: El,
    k: &Kit,
) -> El {
    ListRow::new(title)
        .description(description)
        .trailing(control)
        .control_size(ControlSize::Large)
        .build(k)
}

pub(super) fn settings_row_with_leading(
    title: &str,
    description: &str,
    leading: Vec<El>,
    trailing: Vec<El>,
    k: &Kit,
) -> El {
    let mut row = ListRow::new(title)
        .description(description)
        .control_size(ControlSize::Large);
    for child in leading {
        row = row.leading(child);
    }
    for child in trailing {
        row = row.trailing(child);
    }
    row.build(k)
}

pub(super) fn settings_section(icon: Icon, title: &str, card: El, k: &Kit) -> El {
    col()
        .gap(ui::sp(8.0))
        .child(section_heading(icon, title, k))
        .child(card)
}

pub(super) fn switch(
    id: impl Into<String>,
    label: &str,
    checked: bool,
    k: &Kit,
    on_toggle: impl Fn(&mut PaletteView, &mut Tx) + 'static,
) -> El {
    Switch::new(checked)
        .key(id)
        .label(label)
        .hide_label()
        .on_toggle_tx(on_toggle)
        .build(k)
}

pub(super) fn button_el(
    key: impl Into<String>,
    label: impl Into<String>,
    icon: Option<Icon>,
    selected: bool,
    danger: bool,
    k: &Kit,
    on_press: impl Fn(&mut PaletteView, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let label = label.into();
    if label.is_empty() {
        let glyph = mono_icon(icon.unwrap_or(Icon::X));
        let variant = if danger {
            IconButtonVariant::GhostDanger
        } else if selected {
            IconButtonVariant::Contrast
        } else {
            IconButtonVariant::GhostMuted
        };
        return IconButton::new(glyph)
            .variant(variant)
            .control_size(ControlSize::Regular)
            .label(key.clone())
            .on_press(on_press)
            .build(k)
            .key(key);
    }
    let variant = if danger {
        ButtonVariant::Danger
    } else if selected {
        ButtonVariant::Contrast
    } else {
        ButtonVariant::GhostMuted
    };
    let mut button = Button::new(label)
        .variant(variant)
        .control_size(ControlSize::Regular)
        .on_press(on_press);
    if let Some(icon) = icon {
        button = button.icon(mono_icon(icon));
    }
    button.build(k).key(key)
}

pub(super) fn outline_button(
    key: impl Into<String>,
    label: impl Into<String>,
    icon: Option<Icon>,
    disabled: bool,
    k: &Kit,
    on_press: impl Fn(&mut PaletteView, &mut Tx) + 'static,
) -> El {
    let key = key.into();
    let mut button = Button::new(label)
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Regular)
        .disabled(disabled)
        .on_press(on_press);
    if let Some(icon) = icon {
        button = button.icon(mono_icon(icon));
    }
    button.build(k).key(key)
}

pub(super) fn settings_select_button(
    view: &PaletteView,
    kind: SelectKind,
    width: f32,
    label: &'static str,
    disabled: bool,
    k: &Kit,
    layer: &mut Vec<El>,
) -> El {
    let options = options_for(kind, &view.core.settings);
    let current_value = options
        .choices
        .iter()
        .find(|(option_label, _)| option_label == &options.current_label)
        .map(|(_, value)| value.clone())
        .unwrap_or_default();
    let select_options: Vec<SelectOption> = options
        .choices
        .into_iter()
        .map(|(label, value)| SelectOption::new(value, label))
        .collect();
    let key = format!(
        "settings-select-{}",
        label.to_lowercase().replace(' ', "-")
    );
    Select::options(key, select_options)
        .current(Some(&current_value))
        .label(label)
        .appearance(SelectAppearance::Field)
        .width(ui::sp(width))
        .disabled(disabled)
        .open(view.open_select == Some(kind))
        .on_toggle_tx(move |s: &mut PaletteView, _tx: &mut Tx| {
            if disabled {
                return;
            }
            s.open_select = if s.open_select == Some(kind) {
                None
            } else {
                Some(kind)
            };
        })
        .on_close_tx(|s: &mut PaletteView, _tx: &mut Tx| {
            s.open_select = None;
        })
        .on_choose(move |s: &mut PaletteView, value: &str, tx: &mut Tx| {
            apply_select_value(s, kind, value, tx);
            s.open_select = None;
        })
        .build(k, layer)
}

fn apply_select_value(s: &mut PaletteView, kind: SelectKind, value: &str, tx: &mut Tx) {
    match kind {
        SelectKind::UiScale => {
            if let Ok(v) = value.parse::<f32>() {
                s.set_ui_scale(v, tx);
            }
        }
        SelectKind::FontSize => {
            if let Ok(v) = value.parse::<f32>() {
                s.set_font_size(v, tx);
            }
        }
        SelectKind::FontWeight => {
            if let Ok(v) = value.parse::<u16>() {
                s.set_font_weight(v, tx);
            }
        }
        SelectKind::BackgroundMaterial => {
            if let Some(material) = BackgroundMaterial::ALL
                .iter()
                .copied()
                .find(|material| material.label() == value)
            {
                s.set_background_material(material, tx);
            }
        }
        SelectKind::BackgroundOpacity => {
            if let Ok(v) = value.parse::<f32>() {
                s.set_background_opacity(v, tx);
            }
        }
        SelectKind::WindowWidth => {
            if let Ok(v) = value.parse::<f32>() {
                s.set_window_width(v, tx);
            }
        }
        SelectKind::WindowHeight => {
            if let Ok(v) = value.parse::<f32>() {
                s.set_window_height(v, tx);
            }
        }
        SelectKind::DecimalSeparator => {
            if let Some(separator) = DecimalSeparator::ALL
                .iter()
                .copied()
                .find(|separator| separator.label() == value)
            {
                s.set_calculator_decimal_separator(separator, tx);
            }
        }
        SelectKind::ClipboardRetention => {
            if let Ok(v) = value.parse::<u32>() {
                s.set_clipboard_retention(v);
            }
        }
        SelectKind::ClipboardMaxItems => {
            if let Ok(v) = value.parse::<usize>() {
                s.set_clipboard_max_items(v);
            }
        }
        SelectKind::ClipboardPrimaryAction => {
            if let Some(action) = ClipboardPrimaryAction::ALL
                .iter()
                .copied()
                .find(|action| action.label() == value)
            {
                s.set_clipboard_primary_action(action);
            }
        }
    }
}
