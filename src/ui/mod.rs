use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::assets::IconName;
use gpui_kit::{px, rgba, Hsla, Pixels};

use crate::core::clipboard::ClipboardKind;
use crate::core::{Entry, EntryKind, Icon};

mod color_icons;
pub use color_icons::ColorIcon;
mod decorations;
pub use decorations::{init as init_decorations, sync_component_window_theme, window_surface_radii};

static UI_SCALE_BITS: AtomicU32 = AtomicU32::new(0x3F80_0000);
static BACKGROUND_OPACITY_BITS: AtomicU32 = AtomicU32::new(0x3F33_3333);

pub const ICON_SIZE: f32 = 24.0;
pub const ACTION_ICON_SIZE: f32 = 14.0;
pub const INLINE_ICON_SIZE: f32 = 16.0;
pub const ROW_HEIGHT: f32 = 40.0;
pub const RESULT_ROW_HEIGHT: f32 = 34.0;
pub const ACTION_ROW_HEIGHT: f32 = 30.0;
pub const HEADER_HEIGHT: f32 = 56.0;
pub const FOOTER_HEIGHT: f32 = 64.0;
pub const ACTION_PANEL_BOTTOM: f32 = 52.0;
pub const SETTINGS_ROW_HEIGHT: f32 = 56.0;
pub const RADIUS_SM: f32 = 6.0;
pub const RADIUS_MD: f32 = 8.0;
pub const RADIUS_LG: f32 = 12.0;

/// 1-pixel hairline used by every structural border, divider, and the custom
/// window frame.
pub const BORDER_WIDTH: f32 = 1.0;
/// Apple HIG window corner radius (16pt modern macOS titled-window curve, the
/// outermost curve of the concentric ladder: 16 -> 12 at 4px inset -> 8 at 8px
/// inset -> 6 at 10px inset).
pub const WINDOW_RADIUS: f32 = 16.0;
/// Corner radius of surfaces directly inside the custom 1px window frame.
pub const WINDOW_SURFACE_RADIUS: f32 = WINDOW_RADIUS - BORDER_WIDTH;

pub fn set_ui_scale(scale: f32) {
    UI_SCALE_BITS.store(scale.to_bits(), Ordering::Relaxed);
}

pub fn ui_scale() -> f32 {
    f32::from_bits(UI_SCALE_BITS.load(Ordering::Relaxed))
}

pub fn sp(value: f32) -> Pixels {
    px(value * ui_scale())
}

pub fn set_background_opacity(opacity: f32) {
    BACKGROUND_OPACITY_BITS.store(opacity.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

pub fn background_opacity() -> f32 {
    f32::from_bits(BACKGROUND_OPACITY_BITS.load(Ordering::Relaxed))
}

fn rgba_with_opacity(rgb: u32, opacity: f32) -> Hsla {
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u32;
    rgba((rgb << 8) | alpha).into()
}

pub fn icon_name(icon: Icon) -> IconName {
    match icon {
        Icon::App => IconName::AppWindow,
        Icon::Command => IconName::Command,
        Icon::Settings => IconName::Settings,
        Icon::Globe => IconName::Globe,
        Icon::Calculator => IconName::Calculator,
        Icon::Terminal => IconName::Terminal,
        Icon::Power => IconName::Power,
        Icon::Lock => IconName::Lock,
        Icon::Folder => IconName::Folder,
        Icon::Star => IconName::Star,
        Icon::Keyboard => IconName::Keyboard,
        Icon::Info => IconName::Info,
        Icon::Search => IconName::Search,
        Icon::Sparkles => IconName::Sparkles,
        Icon::Monitor => IconName::Monitor,
        Icon::Clipboard => IconName::Clipboard,
        Icon::Rocket => IconName::Rocket,
        Icon::Sliders => IconName::SlidersHorizontal,
        Icon::Tag => IconName::Tag,
        Icon::Trash => IconName::Trash,
        Icon::Eye => IconName::Eye,
        Icon::EyeOff => IconName::EyeOff,
        Icon::RotateCcw => IconName::RotateCcw,
        Icon::Play => IconName::Play,
        Icon::Copy => IconName::Copy,
        Icon::ExternalLink => IconName::ExternalLink,
        Icon::StarOff => IconName::StarOff,
        Icon::AlertTriangle => IconName::TriangleAlert,
        Icon::Check => IconName::Check,
        Icon::X => IconName::X,
        Icon::RefreshCw => IconName::RefreshCw,
        Icon::FolderOpen => IconName::FolderOpen,
        Icon::Pencil => IconName::Pencil,
        Icon::ArrowLeft => IconName::ArrowLeft,
        Icon::Pin => IconName::Pin,
        Icon::PinOff => IconName::PinOff,
        Icon::Image => IconName::Image,
        Icon::FileText => IconName::FileText,
        Icon::Files => IconName::Files,
        Icon::File => IconName::File,
        Icon::Link => IconName::Link,
        Icon::Palette => IconName::Palette,
        Icon::Type => IconName::Type,
        Icon::Clock => IconName::Clock,
        Icon::Save => IconName::Save,
        Icon::ClipboardPaste => IconName::ClipboardPaste,
        Icon::ClipboardCopy => IconName::ClipboardCopy,
        Icon::ClipboardList => IconName::ClipboardList,
        Icon::Eraser => IconName::Eraser,
        Icon::Hash => IconName::Hash,
        Icon::Mail => IconName::Mail,
    }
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
        Icon::Sparkles => ColorIcon::Sparkles,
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
        Icon::Palette => ColorIcon::Palette,
        Icon::Type => ColorIcon::Type,
        Icon::Save => ColorIcon::Save,
        Icon::ClipboardPaste => ColorIcon::ClipboardPaste,
        Icon::ClipboardCopy => ColorIcon::ClipboardCopy,
        Icon::ClipboardList => ColorIcon::ClipboardList,
        Icon::Eraser => ColorIcon::Eraser,
        Icon::Mail => ColorIcon::Mail,
        Icon::AlertTriangle
        | Icon::Check
        | Icon::X
        | Icon::RefreshCw
        | Icon::ArrowLeft
        | Icon::File
        | Icon::Clock
        | Icon::Hash => return None,
    })
}

pub fn entry_color_icon(entry: &Entry) -> Option<ColorIcon> {
    if entry.kind == EntryKind::Application {
        return None;
    }
    color_icon_for(entry.icon)
}

#[derive(Clone, Copy)]
pub struct PaletteTheme {
    pub window_bg: Hsla,
    pub window_border: Hsla,
    pub foreground: Hsla,
    pub muted: Hsla,
    pub subtle: Hsla,
    pub row_selected: Hsla,
    pub row_hover: Hsla,
    pub tile_bg: Hsla,
    pub search_bg: Hsla,
    pub search_border: Hsla,
    pub pill_bg: Hsla,
    pub pill_border: Hsla,
    pub kbd_bg: Hsla,
    pub kbd_fg: Hsla,
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub danger: Hsla,
    pub danger_soft: Hsla,
    pub warning: Hsla,
    pub success: Hsla,
    pub overlay: Hsla,
    pub panel_bg: Hsla,
    pub action_panel_bg: Hsla,
    pub footer_bg: Hsla,
}

impl PaletteTheme {
    pub fn dark() -> Self {
        let opacity = background_opacity();
        Self {
            window_bg: rgba_with_opacity(0x18181A, opacity),
            window_border: rgba(0x343639FF).into(),
            foreground: rgba(0xF4F5F7FF).into(),
            muted: rgba(0x9BA1AEFF).into(),
            subtle: rgba(0x6F7582FF).into(),
            row_selected: rgba(0x3A3B3EFF).into(),
            row_hover: rgba(0x2E2F32FF).into(),
            tile_bg: rgba(0x2A2B2DFF).into(),
            search_bg: rgba(0x232426FF).into(),
            search_border: rgba(0x313337FF).into(),
            pill_bg: rgba(0x202022FF).into(),
            pill_border: rgba(0x37383BFF).into(),
            kbd_bg: rgba(0x303134FF).into(),
            kbd_fg: rgba(0xD7DBE3FF).into(),
            accent: rgba(0x8B9CFFFF).into(),
            accent_soft: rgba(0x32364AFF).into(),
            danger: rgba(0xFF6B6BFF).into(),
            danger_soft: rgba(0x3D2A2BFF).into(),
            warning: rgba(0xF6C453FF).into(),
            success: rgba(0x5BD68AFF).into(),
            overlay: rgba(0x0E0E10FF).into(),
            panel_bg: rgba(0x1C1C1EFF).into(),
            action_panel_bg: rgba(0x1C1C1EFF).into(),
            footer_bg: rgba(0x18181AFF).into(),
        }
    }
}

pub fn icon_tint(entry: &Entry) -> Hsla {
    match entry.kind {
        EntryKind::Application => rgba(0xE6E9F0FF).into(),
        EntryKind::Command => rgba(0xFFB454FF).into(),
        EntryKind::SystemAction => rgba(0x9CA3AFFF).into(),
        EntryKind::QueryResult => rgba(0x7FB2FFFF).into(),
        EntryKind::Calculator => rgba(0x8B9CFFFF).into(),
    }
}

pub fn clipboard_tint(kind: ClipboardKind) -> Hsla {
    match kind {
        ClipboardKind::Text => rgba(0x9BB8FFFF).into(),
        ClipboardKind::Link => rgba(0x7FB2FFFF).into(),
        ClipboardKind::Email => rgba(0xF6C453FF).into(),
        ClipboardKind::Color => rgba(0xFF9F6EFF).into(),
        ClipboardKind::Image => rgba(0x5BD68AFF).into(),
        ClipboardKind::Files => rgba(0xE6B36AFF).into(),
    }
}
