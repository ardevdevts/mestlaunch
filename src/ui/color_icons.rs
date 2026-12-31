use rune::Icon as RuneIcon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum ColorIcon {
    Settings,
    App,
    Clipboard,
    Info,
    Folder,
    FolderOpen,
    Power,
    Monitor,
    Terminal,
    Lock,
    Calculator,
    Globe,
    Sliders,
    Keyboard,
    Rocket,
    Eye,
    EyeOff,
    Eraser,
    Tag,
    Trash,
    Star,
    StarOff,
    RotateCcw,
    Play,
    Copy,
    ClipboardPaste,
    ClipboardCopy,
    ClipboardList,
    Type,
    ExternalLink,
    Mail,
    Save,
    Pencil,
    Pin,
    PinOff,
    Image,
    FileText,
    Files,
    Link,
    Search,
    Sparkles,
    Command,
    Palette,
}

impl ColorIcon {
    pub const COUNT: usize = 43;

    #[cfg(test)]
    pub const ALL: [ColorIcon; Self::COUNT] = [
        Self::Settings,
        Self::App,
        Self::Clipboard,
        Self::Info,
        Self::Folder,
        Self::FolderOpen,
        Self::Power,
        Self::Monitor,
        Self::Terminal,
        Self::Lock,
        Self::Calculator,
        Self::Globe,
        Self::Sliders,
        Self::Keyboard,
        Self::Rocket,
        Self::Eye,
        Self::EyeOff,
        Self::Eraser,
        Self::Tag,
        Self::Trash,
        Self::Star,
        Self::StarOff,
        Self::RotateCcw,
        Self::Play,
        Self::Copy,
        Self::ClipboardPaste,
        Self::ClipboardCopy,
        Self::ClipboardList,
        Self::Type,
        Self::ExternalLink,
        Self::Mail,
        Self::Save,
        Self::Pencil,
        Self::Pin,
        Self::PinOff,
        Self::Image,
        Self::FileText,
        Self::Files,
        Self::Link,
        Self::Search,
        Self::Sparkles,
        Self::Command,
        Self::Palette,
    ];

    pub fn svg(self) -> &'static str {
        match self {
            Self::Settings => include_str!("../../assets/icons/color/settings.svg"),
            Self::App => include_str!("../../assets/icons/color/app.svg"),
            Self::Clipboard => include_str!("../../assets/icons/color/clipboard.svg"),
            Self::Info => include_str!("../../assets/icons/color/info.svg"),
            Self::Folder => include_str!("../../assets/icons/color/folder.svg"),
            Self::FolderOpen => include_str!("../../assets/icons/color/folder-open.svg"),
            Self::Power => include_str!("../../assets/icons/color/power.svg"),
            Self::Monitor => include_str!("../../assets/icons/color/monitor.svg"),
            Self::Terminal => include_str!("../../assets/icons/color/terminal.svg"),
            Self::Lock => include_str!("../../assets/icons/color/lock.svg"),
            Self::Calculator => include_str!("../../assets/icons/color/calculator.svg"),
            Self::Globe => include_str!("../../assets/icons/color/globe.svg"),
            Self::Sliders => include_str!("../../assets/icons/color/sliders.svg"),
            Self::Keyboard => include_str!("../../assets/icons/color/keyboard.svg"),
            Self::Rocket => include_str!("../../assets/icons/color/rocket.svg"),
            Self::Eye => include_str!("../../assets/icons/color/eye.svg"),
            Self::EyeOff => include_str!("../../assets/icons/color/eye-off.svg"),
            Self::Eraser => include_str!("../../assets/icons/color/eraser.svg"),
            Self::Tag => include_str!("../../assets/icons/color/tag.svg"),
            Self::Trash => include_str!("../../assets/icons/color/trash.svg"),
            Self::Star => include_str!("../../assets/icons/color/star.svg"),
            Self::StarOff => include_str!("../../assets/icons/color/star-off.svg"),
            Self::RotateCcw => include_str!("../../assets/icons/color/rotate-ccw.svg"),
            Self::Play => include_str!("../../assets/icons/color/play.svg"),
            Self::Copy => include_str!("../../assets/icons/color/copy.svg"),
            Self::ClipboardPaste => include_str!("../../assets/icons/color/clipboard-paste.svg"),
            Self::ClipboardCopy => include_str!("../../assets/icons/color/clipboard-copy.svg"),
            Self::ClipboardList => include_str!("../../assets/icons/color/clipboard-list.svg"),
            Self::Type => include_str!("../../assets/icons/color/type.svg"),
            Self::ExternalLink => include_str!("../../assets/icons/color/external-link.svg"),
            Self::Mail => include_str!("../../assets/icons/color/mail.svg"),
            Self::Save => include_str!("../../assets/icons/color/save.svg"),
            Self::Pencil => include_str!("../../assets/icons/color/pencil.svg"),
            Self::Pin => include_str!("../../assets/icons/color/pin.svg"),
            Self::PinOff => include_str!("../../assets/icons/color/pin-off.svg"),
            Self::Image => include_str!("../../assets/icons/color/image.svg"),
            Self::FileText => include_str!("../../assets/icons/color/file-text.svg"),
            Self::Files => include_str!("../../assets/icons/color/files.svg"),
            Self::Link => include_str!("../../assets/icons/color/link.svg"),
            Self::Search => include_str!("../../assets/icons/color/search.svg"),
            Self::Sparkles => include_str!("../../assets/icons/color/sparkles.svg"),
            Self::Command => include_str!("../../assets/icons/color/command.svg"),
            Self::Palette => include_str!("../../assets/icons/color/palette.svg"),
        }
    }

    pub fn icon(self) -> &'static RuneIcon {
        static ICONS: [RuneIcon; ColorIcon::COUNT] = [
            RuneIcon::svg("color-settings", include_str!("../../assets/icons/color/settings.svg")),
            RuneIcon::svg("color-app", include_str!("../../assets/icons/color/app.svg")),
            RuneIcon::svg("color-clipboard", include_str!("../../assets/icons/color/clipboard.svg")),
            RuneIcon::svg("color-info", include_str!("../../assets/icons/color/info.svg")),
            RuneIcon::svg("color-folder", include_str!("../../assets/icons/color/folder.svg")),
            RuneIcon::svg("color-folder-open", include_str!("../../assets/icons/color/folder-open.svg")),
            RuneIcon::svg("color-power", include_str!("../../assets/icons/color/power.svg")),
            RuneIcon::svg("color-monitor", include_str!("../../assets/icons/color/monitor.svg")),
            RuneIcon::svg("color-terminal", include_str!("../../assets/icons/color/terminal.svg")),
            RuneIcon::svg("color-lock", include_str!("../../assets/icons/color/lock.svg")),
            RuneIcon::svg("color-calculator", include_str!("../../assets/icons/color/calculator.svg")),
            RuneIcon::svg("color-globe", include_str!("../../assets/icons/color/globe.svg")),
            RuneIcon::svg("color-sliders", include_str!("../../assets/icons/color/sliders.svg")),
            RuneIcon::svg("color-keyboard", include_str!("../../assets/icons/color/keyboard.svg")),
            RuneIcon::svg("color-rocket", include_str!("../../assets/icons/color/rocket.svg")),
            RuneIcon::svg("color-eye", include_str!("../../assets/icons/color/eye.svg")),
            RuneIcon::svg("color-eye-off", include_str!("../../assets/icons/color/eye-off.svg")),
            RuneIcon::svg("color-eraser", include_str!("../../assets/icons/color/eraser.svg")),
            RuneIcon::svg("color-tag", include_str!("../../assets/icons/color/tag.svg")),
            RuneIcon::svg("color-trash", include_str!("../../assets/icons/color/trash.svg")),
            RuneIcon::svg("color-star", include_str!("../../assets/icons/color/star.svg")),
            RuneIcon::svg("color-star-off", include_str!("../../assets/icons/color/star-off.svg")),
            RuneIcon::svg("color-rotate-ccw", include_str!("../../assets/icons/color/rotate-ccw.svg")),
            RuneIcon::svg("color-play", include_str!("../../assets/icons/color/play.svg")),
            RuneIcon::svg("color-copy", include_str!("../../assets/icons/color/copy.svg")),
            RuneIcon::svg("color-clipboard-paste", include_str!("../../assets/icons/color/clipboard-paste.svg")),
            RuneIcon::svg("color-clipboard-copy", include_str!("../../assets/icons/color/clipboard-copy.svg")),
            RuneIcon::svg("color-clipboard-list", include_str!("../../assets/icons/color/clipboard-list.svg")),
            RuneIcon::svg("color-type", include_str!("../../assets/icons/color/type.svg")),
            RuneIcon::svg("color-external-link", include_str!("../../assets/icons/color/external-link.svg")),
            RuneIcon::svg("color-mail", include_str!("../../assets/icons/color/mail.svg")),
            RuneIcon::svg("color-save", include_str!("../../assets/icons/color/save.svg")),
            RuneIcon::svg("color-pencil", include_str!("../../assets/icons/color/pencil.svg")),
            RuneIcon::svg("color-pin", include_str!("../../assets/icons/color/pin.svg")),
            RuneIcon::svg("color-pin-off", include_str!("../../assets/icons/color/pin-off.svg")),
            RuneIcon::svg("color-image", include_str!("../../assets/icons/color/image.svg")),
            RuneIcon::svg("color-file-text", include_str!("../../assets/icons/color/file-text.svg")),
            RuneIcon::svg("color-files", include_str!("../../assets/icons/color/files.svg")),
            RuneIcon::svg("color-link", include_str!("../../assets/icons/color/link.svg")),
            RuneIcon::svg("color-search", include_str!("../../assets/icons/color/search.svg")),
            RuneIcon::svg("color-sparkles", include_str!("../../assets/icons/color/sparkles.svg")),
            RuneIcon::svg("color-command", include_str!("../../assets/icons/color/command.svg")),
            RuneIcon::svg("color-palette", include_str!("../../assets/icons/color/palette.svg")),
        ];
        &ICONS[self as usize]
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn color_tokens(svg: &str) -> HashSet<String> {
        let mut tokens = HashSet::new();
        let bytes = svg.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'#' && i + 7 <= bytes.len() && bytes[i + 1..i + 7].iter().all(u8::is_ascii_hexdigit) {
                tokens.insert(svg[i..i + 7].to_ascii_lowercase());
                i += 7;
            } else if svg[i..].starts_with("rgb(") || svg[i..].starts_with("rgba(") {
                let end = svg[i..].find(')').map(|e| i + e + 1).unwrap_or(bytes.len());
                tokens.insert(svg[i..end].to_ascii_lowercase());
                i = end;
            } else if svg[i..].starts_with("stop-color=\"") {
                let rest = &svg[i + 12..];
                let end = rest.find('"').unwrap_or(rest.len());
                tokens.insert(rest[..end].to_ascii_lowercase());
                i += 12 + end;
            } else {
                i += 1;
            }
        }
        tokens
    }

    #[test]
    fn every_color_icon_carries_multiple_colors() {
        for icon in ColorIcon::ALL {
            let svg = icon.svg();
            let colors = color_tokens(svg);
            assert!(
                colors.len() >= 2,
                "{icon:?} should be a multi-color icon, found {colors:?}"
            );
            assert!(!icon.icon().body.is_empty(), "{icon:?} icon body is empty");
        }
    }
}
