use std::sync::atomic::{AtomicU32, Ordering};

use rune::{Color, Icon as RuneIcon};

use crate::core::{Entry, EntryKind, Icon};

mod color_icons;
pub use color_icons::ColorIcon;

static UI_SCALE_BITS: AtomicU32 = AtomicU32::new(0x3F80_0000);
static BACKGROUND_OPACITY_BITS: AtomicU32 = AtomicU32::new(0x3F33_3333);

pub const ICON_SIZE: f32 = 24.0;
pub const ACTION_ICON_SIZE: f32 = 14.0;
pub const INLINE_ICON_SIZE: f32 = 16.0;
pub const HEADER_HEIGHT: f32 = 56.0;
pub const FOOTER_HEIGHT: f32 = 64.0;
pub const ACTION_PANEL_BOTTOM: f32 = 52.0;
pub const RADIUS_SM: f32 = 6.0;
pub const RADIUS_MD: f32 = 8.0;
pub const RADIUS_LG: f32 = 12.0;

pub const BORDER_WIDTH: f32 = 1.0;
pub const WINDOW_RADIUS: f32 = 16.0;
pub const WINDOW_SURFACE_RADIUS: f32 = WINDOW_RADIUS - BORDER_WIDTH;

pub fn set_ui_scale(scale: f32) {
    UI_SCALE_BITS.store(scale.to_bits(), Ordering::Relaxed);
}

pub fn ui_scale() -> f32 {
    f32::from_bits(UI_SCALE_BITS.load(Ordering::Relaxed))
}

pub fn sp(value: f32) -> f32 {
    value * ui_scale()
}

pub fn set_background_opacity(opacity: f32) {
    BACKGROUND_OPACITY_BITS.store(opacity.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

pub fn background_opacity() -> f32 {
    f32::from_bits(BACKGROUND_OPACITY_BITS.load(Ordering::Relaxed))
}


pub fn mono_icon(icon: Icon) -> &'static RuneIcon {
    static ICONS: [RuneIcon; 56] = [
        RuneIcon::svg("app-window", include_str!("../../assets/icons/mono/app-window.svg")),
        RuneIcon::svg("command", include_str!("../../assets/icons/mono/command.svg")),
        RuneIcon::svg("settings", include_str!("../../assets/icons/mono/settings.svg")),
        RuneIcon::svg("globe", include_str!("../../assets/icons/mono/globe.svg")),
        RuneIcon::svg("calculator", include_str!("../../assets/icons/mono/calculator.svg")),
        RuneIcon::svg("terminal", include_str!("../../assets/icons/mono/terminal.svg")),
        RuneIcon::svg("power", include_str!("../../assets/icons/mono/power.svg")),
        RuneIcon::svg("lock", include_str!("../../assets/icons/mono/lock.svg")),
        RuneIcon::svg("folder", include_str!("../../assets/icons/mono/folder.svg")),
        RuneIcon::svg("star", include_str!("../../assets/icons/mono/star.svg")),
        RuneIcon::svg("keyboard", include_str!("../../assets/icons/mono/keyboard.svg")),
        RuneIcon::svg("info", include_str!("../../assets/icons/mono/info.svg")),
        RuneIcon::svg("search", include_str!("../../assets/icons/mono/search.svg")),
        RuneIcon::svg("sparkles", include_str!("../../assets/icons/mono/sparkles.svg")),
        RuneIcon::svg("monitor", include_str!("../../assets/icons/mono/monitor.svg")),
        RuneIcon::svg("clipboard", include_str!("../../assets/icons/mono/clipboard.svg")),
        RuneIcon::svg("rocket", include_str!("../../assets/icons/mono/rocket.svg")),
        RuneIcon::svg(
            "sliders-horizontal",
            include_str!("../../assets/icons/mono/sliders-horizontal.svg"),
        ),
        RuneIcon::svg("tag", include_str!("../../assets/icons/mono/tag.svg")),
        RuneIcon::svg("trash-2", include_str!("../../assets/icons/mono/trash-2.svg")),
        RuneIcon::svg("eye", include_str!("../../assets/icons/mono/eye.svg")),
        RuneIcon::svg("eye-off", include_str!("../../assets/icons/mono/eye-off.svg")),
        RuneIcon::svg("rotate-ccw", include_str!("../../assets/icons/mono/rotate-ccw.svg")),
        RuneIcon::svg("play", include_str!("../../assets/icons/mono/play.svg")),
        RuneIcon::svg("copy", include_str!("../../assets/icons/mono/copy.svg")),
        RuneIcon::svg(
            "external-link",
            include_str!("../../assets/icons/mono/external-link.svg"),
        ),
        RuneIcon::svg("star-off", include_str!("../../assets/icons/mono/star-off.svg")),
        RuneIcon::svg(
            "triangle-alert",
            include_str!("../../assets/icons/mono/triangle-alert.svg"),
        ),
        RuneIcon::svg("check", include_str!("../../assets/icons/mono/check.svg")),
        RuneIcon::svg("x", include_str!("../../assets/icons/mono/x.svg")),
        RuneIcon::svg("refresh-cw", include_str!("../../assets/icons/mono/refresh-cw.svg")),
        RuneIcon::svg("folder-open", include_str!("../../assets/icons/mono/folder-open.svg")),
        RuneIcon::svg("pencil", include_str!("../../assets/icons/mono/pencil.svg")),
        RuneIcon::svg("arrow-left", include_str!("../../assets/icons/mono/arrow-left.svg")),
        RuneIcon::svg("pin", include_str!("../../assets/icons/mono/pin.svg")),
        RuneIcon::svg("pin-off", include_str!("../../assets/icons/mono/pin-off.svg")),
        RuneIcon::svg("image", include_str!("../../assets/icons/mono/image.svg")),
        RuneIcon::svg("file-text", include_str!("../../assets/icons/mono/file-text.svg")),
        RuneIcon::svg("files", include_str!("../../assets/icons/mono/files.svg")),
        RuneIcon::svg("file", include_str!("../../assets/icons/mono/file.svg")),
        RuneIcon::svg("link", include_str!("../../assets/icons/mono/link.svg")),
        RuneIcon::svg("palette", include_str!("../../assets/icons/mono/palette.svg")),
        RuneIcon::svg("type", include_str!("../../assets/icons/mono/type.svg")),
        RuneIcon::svg("clock", include_str!("../../assets/icons/mono/clock.svg")),
        RuneIcon::svg("save", include_str!("../../assets/icons/mono/save.svg")),
        RuneIcon::svg(
            "clipboard-paste",
            include_str!("../../assets/icons/mono/clipboard-paste.svg"),
        ),
        RuneIcon::svg(
            "clipboard-copy",
            include_str!("../../assets/icons/mono/clipboard-copy.svg"),
        ),
        RuneIcon::svg(
            "clipboard-list",
            include_str!("../../assets/icons/mono/clipboard-list.svg"),
        ),
        RuneIcon::svg("eraser", include_str!("../../assets/icons/mono/eraser.svg")),
        RuneIcon::svg("hash", include_str!("../../assets/icons/mono/hash.svg")),
        RuneIcon::svg("mail", include_str!("../../assets/icons/mono/mail.svg")),
        RuneIcon::svg("chevron-down", include_str!("../../assets/icons/mono/chevron-down.svg")),
        RuneIcon::svg("chevron-left", include_str!("../../assets/icons/mono/chevron-left.svg")),
        RuneIcon::svg("chevron-right", include_str!("../../assets/icons/mono/chevron-right.svg")),
        RuneIcon::svg("menu", include_str!("../../assets/icons/mono/menu.svg")),
        RuneIcon::svg("list", include_str!("../../assets/icons/mono/list.svg")),
    ];
    let index = match icon {
        Icon::App => 0,
        Icon::Command => 1,
        Icon::Settings => 2,
        Icon::Globe => 3,
        Icon::Calculator => 4,
        Icon::Terminal => 5,
        Icon::Power => 6,
        Icon::Lock => 7,
        Icon::Folder => 8,
        Icon::Star => 9,
        Icon::Keyboard => 10,
        Icon::Info => 11,
        Icon::Search => 12,
        Icon::Sparkles => 13,
        Icon::Monitor => 14,
        Icon::Clipboard => 15,
        Icon::Rocket => 16,
        Icon::Sliders => 17,
        Icon::Tag => 18,
        Icon::Trash => 19,
        Icon::Eye => 20,
        Icon::EyeOff => 21,
        Icon::RotateCcw => 22,
        Icon::Play => 23,
        Icon::Copy => 24,
        Icon::ExternalLink => 25,
        Icon::StarOff => 26,
        Icon::AlertTriangle => 27,
        Icon::Check => 28,
        Icon::X => 29,
        Icon::RefreshCw => 30,
        Icon::FolderOpen => 31,
        Icon::Pencil => 32,
        Icon::ArrowLeft => 33,
        Icon::Pin => 34,
        Icon::PinOff => 35,
        Icon::Image => 36,
        Icon::FileText => 37,
        Icon::Files => 38,
        Icon::File => 39,
        Icon::Link => 40,
        Icon::Palette => 41,
        Icon::Type => 42,
        Icon::Clock => 43,
        Icon::Save => 44,
        Icon::ClipboardPaste => 45,
        Icon::ClipboardCopy => 46,
        Icon::ClipboardList => 47,
        Icon::Eraser => 48,
        Icon::Hash => 49,
        Icon::Mail => 50,
        Icon::ChevronDown => 51,
        Icon::ChevronLeft => 52,
        Icon::ChevronRight => 53,
        Icon::Menu => 54,
        Icon::List => 55,
    };
    &ICONS[index]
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
        | Icon::Hash
        | Icon::ChevronDown
        | Icon::ChevronLeft
        | Icon::ChevronRight
        | Icon::Menu
        | Icon::List => return None,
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
