use std::sync::atomic::{AtomicU32, Ordering};

use rune::{Color, Icon as RuneIcon};

use crate::core::{Entry, EntryKind, Icon};

mod color_icons;
mod icons;
pub use color_icons::ColorIcon;

static UI_SCALE_BITS: AtomicU32 = AtomicU32::new(0x3F80_0000);

pub const ICON_SIZE: f32 = 24.0;
pub const ACTION_ICON_SIZE: f32 = 14.0;
pub const INLINE_ICON_SIZE: f32 = 16.0;
pub const HEADER_HEIGHT: f32 = 56.0;
pub const FOOTER_HEIGHT: f32 = 64.0;
pub const ACTION_PANEL_BOTTOM: f32 = 52.0;
pub const RADIUS_SM: f32 = 6.0;
pub const RADIUS_MD: f32 = 8.0;
/// Palette window width at which the Files view shows its right-hand detail pane.
pub const FILES_DETAIL_MIN_WIDTH: f32 = 620.0;
#[cfg(test)]
pub const RADIUS_LG: f32 = 12.0;

pub const BORDER_WIDTH: f32 = 1.0;
pub const WINDOW_RADIUS: f32 = 16.0;
#[cfg(test)]
pub const WINDOW_SURFACE_RADIUS: f32 = WINDOW_RADIUS - BORDER_WIDTH;
pub const WINDOW_SHADOW_GUTTER: f32 = 80.0;
pub const WINDOW_SHADOW_Y: f32 = 12.0;
pub const WINDOW_SHADOW_BLUR: f32 = 40.0;

pub fn set_ui_scale(scale: f32) {
    UI_SCALE_BITS.store(scale.to_bits(), Ordering::Relaxed);
}

pub fn ui_scale() -> f32 {
    f32::from_bits(UI_SCALE_BITS.load(Ordering::Relaxed))
}

pub fn sp(value: f32) -> f32 {
    value * ui_scale()
}

/// Transparent margin reserved around the visible window surface for the client-side shadow.
pub fn window_shadow_gutter() -> f32 {
    if cfg!(target_os = "linux") {
        WINDOW_SHADOW_GUTTER
    } else {
        0.0
    }
}

/// Converts a visible window panel size into the outer window size, including any shadow gutter.
pub fn window_outer_size(width: f32, height: f32) -> (f32, f32) {
    let gutter = sp(window_shadow_gutter());
    (width + gutter * 2.0, height + gutter * 2.0)
}

pub fn mono_icon(icon: Icon) -> &'static RuneIcon {
    icons::icon(icon)
}

pub fn color_icon_for(icon: Icon) -> Option<ColorIcon> {
    Some(match icon {
        Icon::App => ColorIcon::App,
        Icon::Command => ColorIcon::Command,
        Icon::Settings => ColorIcon::Settings,
        Icon::Globe => ColorIcon::Globe,
        Icon::Calculator => ColorIcon::Calculator,
        Icon::Terminal => ColorIcon::Terminal,
        Icon::Power => ColorIcon::Power,
        Icon::Lock => ColorIcon::Lock,
        Icon::Folder => ColorIcon::Folder,
        Icon::Star => ColorIcon::Star,
        Icon::Keyboard => ColorIcon::Keyboard,
        Icon::Info => ColorIcon::Info,
        Icon::Search => ColorIcon::Search,
        Icon::Monitor => ColorIcon::Monitor,
        Icon::Clipboard => ColorIcon::Clipboard,
        Icon::Rocket => ColorIcon::Rocket,
        Icon::Sliders => ColorIcon::Sliders,
        Icon::Tag => ColorIcon::Tag,
        Icon::Trash => ColorIcon::Trash,
        Icon::Eye => ColorIcon::Eye,
        Icon::EyeOff => ColorIcon::EyeOff,
        Icon::RotateCcw => ColorIcon::RotateCcw,
        Icon::Play => ColorIcon::Play,
        Icon::Copy => ColorIcon::Copy,
        Icon::ExternalLink => ColorIcon::ExternalLink,
        Icon::StarOff => ColorIcon::StarOff,
        Icon::FolderOpen => ColorIcon::FolderOpen,
        Icon::Pencil => ColorIcon::Pencil,
        Icon::Pin => ColorIcon::Pin,
        Icon::PinOff => ColorIcon::PinOff,
        Icon::Image => ColorIcon::Image,
        Icon::FileText => ColorIcon::FileText,
        Icon::Files => ColorIcon::Files,
        Icon::Link => ColorIcon::Link,
        Icon::Type => ColorIcon::Type,
        Icon::Save => ColorIcon::Save,
        Icon::ClipboardPaste => ColorIcon::ClipboardPaste,
        Icon::ClipboardList => ColorIcon::ClipboardList,
        Icon::Eraser => ColorIcon::Eraser,
        Icon::Mail => ColorIcon::Mail,
        Icon::Check
        | Icon::X
        | Icon::RefreshCw
        | Icon::ArrowLeft
        | Icon::Clock
        | Icon::Hash
        | Icon::ChevronLeft
        | Icon::ChevronRight
        | Icon::Menu
        | Icon::List
        | Icon::Smiley => return None,
    })
}

pub fn entry_color_icon(entry: &Entry) -> Option<ColorIcon> {
    if entry.kind == EntryKind::Application {
        return None;
    }
    color_icon_for(entry.icon)
}

pub fn icon_tint(entry: &Entry) -> Color {
    match entry.kind {
        EntryKind::Application => Color::srgba(0xE6E9F0FF),
        EntryKind::Command => Color::srgba(0xFFB454FF),
        EntryKind::SystemAction => Color::srgba(0x9CA3AFFF),
        EntryKind::File => Color::srgba(0x9CE6B0FF),
        EntryKind::QueryResult => Color::srgba(0x7FB2FFFF),
        EntryKind::Calculator => Color::srgba(0x8B9CFFFF),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_radius_is_concentric_with_the_token_ladder() {
        assert_eq!(WINDOW_RADIUS, 16.0);
        assert_eq!(WINDOW_SURFACE_RADIUS, WINDOW_RADIUS - BORDER_WIDTH);
        assert_eq!(WINDOW_RADIUS - 4.0, RADIUS_LG);
        assert_eq!(WINDOW_RADIUS - 8.0, RADIUS_MD);
        assert_eq!(WINDOW_RADIUS - 10.0, RADIUS_SM);
    }
}
