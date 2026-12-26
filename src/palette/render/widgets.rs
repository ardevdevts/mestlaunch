use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::clipboard::{parse_color, ClipboardFilter, ClipboardItem, ClipboardKind};
use crate::core::{Entry, Icon as CoreIcon};
use crate::ui::{
    color_icon_for, entry_color_icon, icon_name, icon_tint, ColorIcon, PaletteTheme, ICON_SIZE,
    INLINE_ICON_SIZE, RADIUS_MD, RADIUS_SM, sp,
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
    match color_icon_for(icon) {
        Some(color) if danger => div()
            .flex()
            .items_center()
            .justify_center()
            .size(sp(ICON_SIZE))
            .rounded(sp(RADIUS_SM))
            .flex_shrink_0()
            .bg(theme.danger_soft)
            .child(color_icon(color, ICON_SIZE * 0.8))
            .into_any_element(),
        Some(color) => color_icon(color, ICON_SIZE),
        None => icon_tile(
            icon,
            if danger { theme.danger } else { theme.muted },
            if danger { theme.danger_soft } else { theme.tile_bg },
        ),
    }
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
                .border_color(rgba(0xFFFFFF26))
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

pub(super) fn option_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    theme: &PaletteTheme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_3()
        .py_1p5()
        .rounded_full()
        .cursor_pointer()
        .text_xs()
        .when(selected, |this| {
            this.bg(theme.accent_soft)
                .text_color(theme.accent)
                .border_1()
                .border_color(theme.accent)
        })
        .when(!selected, |this| {
            this.bg(theme.search_bg)
                .text_color(theme.muted)
                .border_1()
                .border_color(theme.window_border)
                .hover(|style| style.bg(theme.row_hover).text_color(theme.foreground))
        })
        .on_click(on_click)
        .child(label.into())
        .into_any_element()
}

pub(super) fn icon_tile(icon: CoreIcon, color: Hsla, bg: Hsla) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(sp(ICON_SIZE))
        .rounded(sp(RADIUS_SM))
        .flex_shrink_0()
        .bg(bg)
        .child(
            Icon::new(icon_name(icon))
                .size(sp(ICON_SIZE * 0.6))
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

pub(super) fn action_section_icon(title: &str) -> CoreIcon {
    match title {
        "Actions" => CoreIcon::Play,
        "Configure" => CoreIcon::Sliders,
        "Manage" => CoreIcon::Settings,
        _ => CoreIcon::Info,
    }
}

pub(super) fn section_icon(title: &str) -> IconName {
    match title {
        "Favorites" => IconName::Star,
        "Suggestions" => IconName::Sparkles,
        "Applications" => IconName::AppWindow,
        "Commands" => IconName::Command,
        "System Actions" => IconName::Monitor,
        "Results" => IconName::Search,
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
        .py_0p5()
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

pub(super) fn entry_icon(entry: &Entry, theme: &PaletteTheme) -> AnyElement {
    if let Some(png) = &entry.icon_png {
        img(Arc::new(Image::from_bytes(
            ImageFormat::Png,
            png.as_ref().clone(),
        )))
        .size(sp(ICON_SIZE))
        .rounded(sp(RADIUS_SM))
        .flex_shrink_0()
        .into_any_element()
    } else if let Some(color) = entry_color_icon(entry) {
        color_icon(color, ICON_SIZE)
    } else {
        icon_tile(entry.icon, icon_tint(entry), theme.tile_bg)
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
        .gap_4()
        .p_3()
        .rounded(sp(RADIUS_MD))
        .bg(theme.search_bg)
        .border_1()
        .border_color(theme.window_border)
}

pub(super) fn settings_card_row(theme: &PaletteTheme) -> Div {
    h_flex()
        .items_center()
        .gap_3()
        .p_3()
        .rounded(sp(RADIUS_MD))
        .bg(theme.search_bg)
        .border_1()
        .border_color(theme.window_border)
}

pub(super) fn setting_field(
    title: &'static str,
    description: &'static str,
    control: impl IntoElement,
    theme: &PaletteTheme,
) -> AnyElement {
    v_flex()
        .gap_1p5()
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
        .child(control)
        .into_any_element()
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
