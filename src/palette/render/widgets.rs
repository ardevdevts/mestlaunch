use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::*;

use crate::core::clipboard::{parse_color, ClipboardFilter, ClipboardItem, ClipboardKind};
use crate::core::{Entry, Icon as CoreIcon};
use crate::ui::{
    color_icon_for, entry_color_icon, icon_name, icon_tint, ColorIcon, PaletteTheme,
    ACTION_ICON_SIZE, ICON_SIZE, INLINE_ICON_SIZE, RADIUS_MD, RADIUS_SM, SETTINGS_ROW_HEIGHT, sp,
};

pub(super) fn inline_icon(name: IconName, color: Hsla) -> AnyElement {
    Icon::new(name)
        .size(sp(INLINE_ICON_SIZE))
        .text_color(color)
        .flex_shrink_0()
        .into_any_element()
}

pub(super) fn inline_core_icon(icon: CoreIcon, color: Hsla) -> AnyElement {
    inline_icon(icon_name(icon), color)
}

pub(super) fn mono_core_icon(icon: CoreIcon, size: f32, color: Hsla) -> AnyElement {
    Icon::new(icon_name(icon))
        .size(sp(size))
        .text_color(color)
        .flex_shrink_0()
        .into_any_element()
}

pub(super) fn color_icon(icon: ColorIcon, size: f32) -> AnyElement {
    img(icon.image())
        .size(sp(size))
        .flex_shrink_0()
        .into_any_element()
}

pub(super) fn color_or_inline_core_icon(icon: CoreIcon, color: Hsla) -> AnyElement {
    match color_icon_for(icon) {
        Some(color) => color_icon(color, INLINE_ICON_SIZE),
        None => inline_core_icon(icon, color),
    }
}

pub(super) fn panel_icon(icon: CoreIcon, theme: &PaletteTheme) -> AnyElement {
    match color_icon_for(icon) {
        Some(color) => color_icon(color, ICON_SIZE),
        None => icon_tile(icon, theme.muted, theme.tile_bg),
    }
}

pub(super) fn action_icon(icon: CoreIcon, danger: bool, theme: &PaletteTheme) -> AnyElement {
    let color = if danger {
        theme.danger
    } else {
        theme.foreground
    };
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

pub(super) fn clipboard_row_icon(item: &ClipboardItem, theme: &PaletteTheme) -> AnyElement {
    match item.kind {
        ClipboardKind::Color => {
            let color: Hsla = item
                .text
                .as_deref()
                .and_then(parse_color)
                .map(|rgb| rgba((rgb << 8) | 0xFF).into())
                .unwrap_or(theme.muted);
            div()
                .size(sp(16.))
                .rounded_full()
                .flex_shrink_0()
                .bg(color)
                .border_1()
                .border_color(theme.window_border)
                .into_any_element()
        }
        ClipboardKind::Text => color_or_inline_core_icon(CoreIcon::FileText, theme.muted),
        ClipboardKind::Link => color_or_inline_core_icon(CoreIcon::Link, theme.muted),
        ClipboardKind::Email => color_or_inline_core_icon(CoreIcon::Mail, theme.muted),
        ClipboardKind::Image => color_or_inline_core_icon(CoreIcon::Image, theme.muted),
        ClipboardKind::Files => color_or_inline_core_icon(CoreIcon::Files, theme.muted),
    }
}

pub(super) fn clipboard_info_row(label: &'static str, value: AnyElement, theme: &PaletteTheme) -> AnyElement {
    h_flex()
        .items_center()
        .justify_between()
        .gap_3()
        .min_h(sp(24.))
        .child(
            Label::new(label)
                .text_sm()
                .text_color(theme.muted),
        )
        .child(value)
        .into_any_element()
}

pub(super) fn icon_tile(icon: CoreIcon, color: Hsla, bg: Hsla) -> AnyElement {
    icon_tile_sized(icon, color, bg, ICON_SIZE)
}

pub(super) fn icon_tile_sized(icon: CoreIcon, color: Hsla, bg: Hsla, size: f32) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(sp(size))
        .rounded(sp(RADIUS_SM))
        .flex_shrink_0()
        .bg(bg)
        .child(
            Icon::new(icon_name(icon))
                .size(sp(size * 0.6))
                .text_color(color),
        )
        .into_any_element()
}

pub(super) fn section_heading(icon: CoreIcon, title: &'static str, theme: &PaletteTheme) -> AnyElement {
    h_flex()
        .items_center()
        .gap_2()
        .child(color_or_inline_core_icon(icon, theme.muted))
        .child(
            Label::new(title)
                .text_sm()
                .font_semibold()
                .text_color(theme.foreground),
        )
        .into_any_element()
}

pub(super) fn section_icon(title: &str) -> IconName {
    match title {
        "Favorites" => IconName::Star,
        "Suggestions" => IconName::Sparkles,
        "Applications" => IconName::AppWindow,
        "Commands" => IconName::Command,
        "System Actions" => IconName::Monitor,
        "Results" => IconName::Search,
        "Calculator" => IconName::Calculator,
        _ => IconName::List,
    }
}

pub(super) fn section_header_icon(title: &str, theme: &PaletteTheme) -> AnyElement {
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
        None => inline_icon(section_icon(title), theme.muted),
    }
}

pub(super) fn kbd_chip(label: impl Into<SharedString>, theme: &PaletteTheme) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .py_1()
        .rounded(sp(RADIUS_SM))
        .whitespace_nowrap()
        .flex_shrink_0()
        .bg(theme.kbd_bg)
        .border_1()
        .border_color(theme.window_border)
        .text_xs()
        .text_color(theme.kbd_fg)
        .child(label.into())
        .into_any_element()
}

pub(super) fn shortcut_symbol(token: &str) -> &str {
    match token {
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

pub(super) fn kbd_symbol_chip(symbol: impl Into<SharedString>, theme: &PaletteTheme) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .min_w(sp(16.))
        .h(sp(16.))
        .px_1()
        .rounded(sp(RADIUS_SM))
        .whitespace_nowrap()
        .flex_shrink_0()
        .bg(theme.kbd_bg)
        .border_1()
        .border_color(theme.window_border)
        .text_xs()
        .line_height(sp(14.))
        .text_color(theme.kbd_fg)
        .child(symbol.into())
        .into_any_element()
}

pub(super) fn entry_icon(entry: &Entry, theme: &PaletteTheme) -> AnyElement {
    entry_icon_sized(entry, ICON_SIZE, theme)
}

pub(super) fn entry_icon_sized(entry: &Entry, size: f32, theme: &PaletteTheme) -> AnyElement {
    if let Some(png) = &entry.icon_png {
        img(Arc::new(Image::from_bytes(
            ImageFormat::Png,
            png.as_ref().clone(),
        )))
        .size(sp(size))
        .rounded(sp(RADIUS_SM))
        .flex_shrink_0()
        .into_any_element()
    } else if let Some(color) = entry_color_icon(entry) {
        color_icon(color, size)
    } else {
        icon_tile_sized(entry.icon, icon_tint(entry), theme.tile_bg, size)
    }
}

pub(super) fn search_box(input: &Entity<InputState>, theme: &PaletteTheme) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .py_1()
        .rounded(sp(RADIUS_MD))
        .bg(theme.search_bg)
        .border_1()
        .border_color(theme.search_border)
        .child(inline_icon(IconName::Search, theme.muted))
        .child(
            Input::new(input)
                .appearance(false)
                .cleanable(false)
                .flex_1(),
        )
        .into_any_element()
}

pub(super) fn settings_card(theme: &PaletteTheme) -> Div {
    v_flex()
        .rounded(sp(RADIUS_MD))
        .bg(theme.tile_bg)
        .border_1()
        .border_color(theme.window_border)
        .overflow_hidden()
}

pub(super) fn settings_row(_theme: &PaletteTheme) -> Div {
    h_flex()
        .items_center()
        .justify_between()
        .gap_3()
        .px_4()
        .py_3()
        .min_h(sp(SETTINGS_ROW_HEIGHT))
}

pub(super) fn settings_row_text(
    title: &'static str,
    description: &'static str,
    theme: &PaletteTheme,
) -> AnyElement {
    v_flex()
        .gap_1()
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
        )
        .into_any_element()
}

pub(super) fn settings_row_item(
    title: &'static str,
    description: &'static str,
    control: impl IntoElement,
    theme: &PaletteTheme,
) -> AnyElement {
    settings_row(theme)
        .child(settings_row_text(title, description, theme))
        .child(control)
        .into_any_element()
}

pub(super) fn settings_divider(theme: &PaletteTheme) -> AnyElement {
    div()
        .h(sp(1.))
        .mx_4()
        .bg(theme.window_border)
        .into_any_element()
}

pub(super) fn settings_card_rows(rows: Vec<AnyElement>, theme: &PaletteTheme) -> AnyElement {
    let mut card = settings_card(theme);
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            card = card.child(settings_divider(theme));
        }
        card = card.child(row);
    }
    card.into_any_element()
}

pub(super) fn settings_section(
    icon: CoreIcon,
    title: &'static str,
    card: impl IntoElement,
    theme: &PaletteTheme,
) -> AnyElement {
    v_flex()
        .gap_2()
        .flex_shrink_0()
        .child(section_heading(icon, title, theme))
        .child(card)
        .into_any_element()
}
