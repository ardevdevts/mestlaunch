//! Mestlauch's monochrome icon catalog.
//!
//! Rune's built-in glyphs (`rune_kit::glyphs`) cover generic chrome; this file holds the
//! remaining app-specific outline icons in Mestlauch's 24×24, 2 px rounded-stroke style.

use rune::Icon as RuneIcon;

use crate::core::Icon;

macro_rules! stroke_icon {
    ($name:literal, $body:literal) => {
        RuneIcon {
            name: $name,
            view: 24.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        }
    };
}

static APP: RuneIcon = stroke_icon!(
    "mestlauch-app",
    r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 8h18M8 8v12"/>"#
);
static COMMAND: RuneIcon = stroke_icon!(
    "mestlauch-command",
    r#"<path d="M9 9h6v6H9z"/><path d="M9 9V7a2 2 0 1 0-2 2h2M15 9h2a2 2 0 1 0-2-2v2M15 15v2a2 2 0 1 0 2-2h-2M9 15H7a2 2 0 1 0 2 2v-2"/>"#
);
static SETTINGS: RuneIcon = stroke_icon!(
    "mestlauch-settings",
    r#"<circle cx="12" cy="12" r="3.25"/><circle cx="12" cy="12" r="7.25"/><path d="M12 2.5v3M12 18.5v3M2.5 12h3M18.5 12h3M5.3 5.3l2.1 2.1M16.6 16.6l2.1 2.1M18.7 5.3l-2.1 2.1M7.4 16.6l-2.1 2.1"/>"#
);
static GLOBE: RuneIcon = stroke_icon!(
    "mestlauch-globe",
    r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3.5 3 3.5 15 0 18M12 3c-3.5 3-3.5 15 0 18"/>"#
);
static CALCULATOR: RuneIcon = stroke_icon!(
    "mestlauch-calculator",
    r#"<rect x="5" y="3" width="14" height="18" rx="2"/><path d="M8 7h8M8 12h.01M12 12h.01M16 12h.01M8 16h.01M12 16h.01M16 16h.01"/>"#
);
static TERMINAL: RuneIcon = stroke_icon!(
    "mestlauch-terminal",
    r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 9 3 3-3 3M13 15h4"/>"#
);
static POWER: RuneIcon = stroke_icon!(
    "mestlauch-power",
    r#"<path d="M12 3v9"/><path d="M6.3 6.8a8 8 0 1 0 11.4 0"/>"#
);
static MONITOR: RuneIcon = stroke_icon!(
    "mestlauch-monitor",
    r#"<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8M12 17v4"/>"#
);
static CLIPBOARD: RuneIcon = stroke_icon!(
    "mestlauch-clipboard",
    r#"<rect x="5" y="4" width="14" height="17" rx="2"/><rect x="9" y="2" width="6" height="4" rx="1"/><path d="M9 11h6M9 15h4"/>"#
);
static ROCKET: RuneIcon = stroke_icon!(
    "mestlauch-rocket",
    r#"<path d="M14 4c3 0 6 3 6 6-1.5 4.5-5 8-9 10l-3-3-3-3c2-4 5.5-8.5 9-10z"/><circle cx="14.5" cy="9.5" r="1.5"/><path d="M7.5 16.5 4.5 18l1.5-3M10.5 19.5 9 22.5l3-1.5"/>"#
);
static SLIDERS: RuneIcon = stroke_icon!(
    "mestlauch-sliders",
    r#"<path d="M4 7h5M13 7h7M4 12h9M17 12h3M4 17h3M11 17h9"/><circle cx="11" cy="7" r="2"/><circle cx="15" cy="12" r="2"/><circle cx="9" cy="17" r="2"/>"#
);
static TAG: RuneIcon = stroke_icon!(
    "mestlauch-tag",
    r#"<path d="M3 4h7l10 10-6 6L4 10V4z"/><circle cx="7.5" cy="7.5" r="1"/>"#
);
static TRASH: RuneIcon = stroke_icon!(
    "mestlauch-trash",
    r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6"/>"#
);
static ROTATE_CCW: RuneIcon = stroke_icon!(
    "mestlauch-rotate-ccw",
    r#"<path d="M4 4v5h5"/><path d="M4.8 9a8 8 0 1 1 2.2 7"/>"#
);
static PLAY: RuneIcon = stroke_icon!(
    "mestlauch-play",
    r#"<path d="M7 4l12 8-12 8V4z"/>"#
);
static EXTERNAL_LINK: RuneIcon = stroke_icon!(
    "mestlauch-external-link",
    r#"<path d="M14 4h6v6M20 4l-9 9M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4"/>"#
);
static STAR_OFF: RuneIcon = stroke_icon!(
    "mestlauch-star-off",
    r#"<path d="M12 3.5l2.6 5.3 5.9.8-4.3 4.1 1 5.8-5.2-2.7-5.2 2.7 1-5.8-4.3-4.1 5.9-.8z"/><path d="M4 4l16 16"/>"#
);
static REFRESH_CW: RuneIcon = stroke_icon!(
    "mestlauch-refresh-cw",
    r#"<path d="M20 7v5h-5M4 17v-5h5"/><path d="M6.2 8.5A7 7 0 0 1 18.8 10M17.8 15.5A7 7 0 0 1 5.2 14"/>"#
);
static PENCIL: RuneIcon = stroke_icon!(
    "mestlauch-pencil",
    r#"<path d="M4 20l1-4L16 5l3 3L8 19l-4 1z"/><path d="M14 7l3 3"/>"#
);
static ARROW_LEFT: RuneIcon = stroke_icon!(
    "mestlauch-arrow-left",
    r#"<path d="M19 12H5M11 6l-6 6 6 6"/>"#
);
static PIN: RuneIcon = stroke_icon!(
    "mestlauch-pin",
    r#"<path d="M9 4h6l-1 6 3 3H7l3-3-1-6z"/><path d="M12 13v7"/>"#
);
static PIN_OFF: RuneIcon = stroke_icon!(
    "mestlauch-pin-off",
    r#"<path d="M9 4h6M10 4l1 5M14 4l-1 5"/><path d="M7 13h10l-2-4"/><path d="M12 13v7"/><path d="M4 4l16 16"/>"#
);
static FILES: RuneIcon = stroke_icon!(
    "mestlauch-files",
    r#"<path d="M9 3h6l4 4v10a2 2 0 0 1-2 2H9a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/><path d="M15 3v4h4M4 7v12a2 2 0 0 0 2 2h8"/>"#
);
static LINK: RuneIcon = stroke_icon!(
    "mestlauch-link",
    r#"<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>"#
);
static PALETTE: RuneIcon = stroke_icon!(
    "mestlauch-palette",
    r#"<path d="M12 3a9 9 0 1 0 0 18c1.2 0 2-.8 1.8-1.9-.2-1 .5-1.8 1.5-1.8H17a4 4 0 0 0 4-4c0-5.5-4-10.3-9-10.3z"/><circle cx="7.5" cy="10" r="1"/><circle cx="10.5" cy="7" r="1"/><circle cx="14.5" cy="7" r="1"/><circle cx="17.2" cy="10.5" r="1"/>"#
);
static TYPE_ICON: RuneIcon = stroke_icon!(
    "mestlauch-type",
    r#"<path d="M5 6V4h14v2M12 4v16M9 20h6"/>"#
);
static SAVE: RuneIcon = stroke_icon!(
    "mestlauch-save",
    r#"<path d="M5 3h11l4 4v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5a2 2 0 0 1 1-2z"/><path d="M8 3v5h7V3M8 21v-7h8v7"/>"#
);
static CLIPBOARD_PASTE: RuneIcon = stroke_icon!(
    "mestlauch-clipboard-paste",
    r#"<rect x="5" y="4" width="14" height="17" rx="2"/><rect x="9" y="2" width="6" height="4" rx="1"/><path d="M12 10v6M9 13l3 3 3-3"/>"#
);
static CLIPBOARD_COPY: RuneIcon = stroke_icon!(
    "mestlauch-clipboard-copy",
    r#"<rect x="8" y="8" width="12" height="13" rx="2"/><path d="M8 14H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v2"/><path d="M12 12h4M12 16h4"/>"#
);
static CLIPBOARD_LIST: RuneIcon = stroke_icon!(
    "mestlauch-clipboard-list",
    r#"<rect x="5" y="4" width="14" height="17" rx="2"/><rect x="9" y="2" width="6" height="4" rx="1"/><path d="M9 11h.01M12 11h4M9 15h.01M12 15h4"/>"#
);
static ERASER: RuneIcon = stroke_icon!(
    "mestlauch-eraser",
    r#"<path d="M4 15l8-8 5 5-7 7H7l-3-3z"/><path d="M9 10l5 5M13 21h7"/>"#
);
static HASH: RuneIcon = stroke_icon!(
    "mestlauch-hash",
    r#"<path d="M6 4l-2 16M18 4l-2 16M4 9h17M3 15h17"/>"#
);
static MAIL: RuneIcon = stroke_icon!(
    "mestlauch-mail",
    r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m4 7 8 6 8-6"/>"#
);
static MENU: RuneIcon = stroke_icon!(
    "mestlauch-menu",
    r#"<path d="M4 7h16M4 12h16M4 17h16"/>"#
);
static LIST: RuneIcon = stroke_icon!(
    "mestlauch-list",
    r#"<path d="M9 6h11M9 12h11M9 18h11"/><path d="M4 6h.01M4 12h.01M4 18h.01"/>"#
);

pub(super) fn custom(icon: Icon) -> &'static RuneIcon {
    match icon {
        Icon::App => &APP,
        Icon::Command => &COMMAND,
        Icon::Settings => &SETTINGS,
        Icon::Globe => &GLOBE,
        Icon::Calculator => &CALCULATOR,
        Icon::Terminal => &TERMINAL,
        Icon::Power => &POWER,
        Icon::Monitor => &MONITOR,
        Icon::Clipboard => &CLIPBOARD,
        Icon::Rocket => &ROCKET,
        Icon::Sliders => &SLIDERS,
        Icon::Tag => &TAG,
        Icon::Trash => &TRASH,
        Icon::RotateCcw => &ROTATE_CCW,
        Icon::Play => &PLAY,
        Icon::ExternalLink => &EXTERNAL_LINK,
        Icon::StarOff => &STAR_OFF,
        Icon::RefreshCw => &REFRESH_CW,
        Icon::Pencil => &PENCIL,
        Icon::ArrowLeft => &ARROW_LEFT,
        Icon::Pin => &PIN,
        Icon::PinOff => &PIN_OFF,
        Icon::Files => &FILES,
        Icon::Link => &LINK,
        Icon::Palette => &PALETTE,
        Icon::Type => &TYPE_ICON,
        Icon::Save => &SAVE,
        Icon::ClipboardPaste => &CLIPBOARD_PASTE,
        Icon::ClipboardCopy => &CLIPBOARD_COPY,
        Icon::ClipboardList => &CLIPBOARD_LIST,
        Icon::Eraser => &ERASER,
        Icon::Hash => &HASH,
        Icon::Mail => &MAIL,
        Icon::Menu => &MENU,
        Icon::List => &LIST,
        // The remaining variants are served by Rune's built-in glyphs.
        Icon::Lock
        | Icon::Folder
        | Icon::Star
        | Icon::Keyboard
        | Icon::Info
        | Icon::Search
        | Icon::Sparkles
        | Icon::Eye
        | Icon::EyeOff
        | Icon::Copy
        | Icon::AlertTriangle
        | Icon::Check
        | Icon::X
        | Icon::FolderOpen
        | Icon::Image
        | Icon::FileText
        | Icon::File
        | Icon::Clock
        | Icon::ChevronDown
        | Icon::ChevronLeft
        | Icon::ChevronRight => &APP,
    }
}

pub(super) fn rune_glyph(icon: Icon) -> Option<&'static RuneIcon> {
    use rune_kit::glyphs;

    Some(match icon {
        Icon::Lock => &glyphs::LOCK,
        Icon::Folder => &glyphs::FOLDER,
        Icon::Star => &glyphs::STAR,
        Icon::Keyboard => &glyphs::KEYBOARD,
        Icon::Info => &glyphs::INFO,
        Icon::Search => &glyphs::SEARCH,
        Icon::Sparkles => &glyphs::SPARKLE,
        Icon::Eye => &glyphs::EYE,
        Icon::EyeOff => &glyphs::EYE_OFF,
        Icon::Copy => &glyphs::COPY,
        Icon::AlertTriangle => &glyphs::WARNING,
        Icon::Check => &glyphs::CHECK,
        Icon::X => &glyphs::CLOSE,
        Icon::FolderOpen => &glyphs::FOLDER_OPEN,
        Icon::Image => &glyphs::FILE_IMAGE,
        Icon::FileText => &glyphs::FILE_TEXT,
        Icon::File => &glyphs::FILE,
        Icon::Clock => &glyphs::CLOCK,
        Icon::ChevronDown => &glyphs::CHEVRON_DOWN,
        Icon::ChevronLeft => &glyphs::CHEVRON_LEFT,
        Icon::ChevronRight => &glyphs::CHEVRON_RIGHT,
        _ => return None,
    })
}

pub(super) fn icon(icon: Icon) -> &'static RuneIcon {
    rune_glyph(icon).unwrap_or_else(|| custom(icon))
}
