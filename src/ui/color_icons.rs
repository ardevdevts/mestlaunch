use std::sync::{Arc, OnceLock};

use gpui_kit::{Image, ImageFormat};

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

    pub fn svg(self) -> &'static [u8] {
        match self {
            Self::Settings => include_bytes!("../../assets/icons/color/settings.svg"),
            Self::App => include_bytes!("../../assets/icons/color/app.svg"),
            Self::Clipboard => include_bytes!("../../assets/icons/color/clipboard.svg"),
            Self::Info => include_bytes!("../../assets/icons/color/info.svg"),
            Self::Folder => include_bytes!("../../assets/icons/color/folder.svg"),
            Self::FolderOpen => include_bytes!("../../assets/icons/color/folder-open.svg"),
            Self::Power => include_bytes!("../../assets/icons/color/power.svg"),
            Self::Monitor => include_bytes!("../../assets/icons/color/monitor.svg"),
            Self::Terminal => include_bytes!("../../assets/icons/color/terminal.svg"),
            Self::Lock => include_bytes!("../../assets/icons/color/lock.svg"),
            Self::Calculator => include_bytes!("../../assets/icons/color/calculator.svg"),
            Self::Globe => include_bytes!("../../assets/icons/color/globe.svg"),
            Self::Sliders => include_bytes!("../../assets/icons/color/sliders.svg"),
            Self::Keyboard => include_bytes!("../../assets/icons/color/keyboard.svg"),
            Self::Rocket => include_bytes!("../../assets/icons/color/rocket.svg"),
            Self::Eye => include_bytes!("../../assets/icons/color/eye.svg"),
            Self::EyeOff => include_bytes!("../../assets/icons/color/eye-off.svg"),
            Self::Eraser => include_bytes!("../../assets/icons/color/eraser.svg"),
            Self::Tag => include_bytes!("../../assets/icons/color/tag.svg"),
            Self::Trash => include_bytes!("../../assets/icons/color/trash.svg"),
            Self::Star => include_bytes!("../../assets/icons/color/star.svg"),
            Self::StarOff => include_bytes!("../../assets/icons/color/star-off.svg"),
            Self::RotateCcw => include_bytes!("../../assets/icons/color/rotate-ccw.svg"),
            Self::Play => include_bytes!("../../assets/icons/color/play.svg"),
            Self::Copy => include_bytes!("../../assets/icons/color/copy.svg"),
            Self::ClipboardPaste => include_bytes!("../../assets/icons/color/clipboard-paste.svg"),
            Self::ClipboardCopy => include_bytes!("../../assets/icons/color/clipboard-copy.svg"),
            Self::ClipboardList => include_bytes!("../../assets/icons/color/clipboard-list.svg"),
            Self::Type => include_bytes!("../../assets/icons/color/type.svg"),
            Self::ExternalLink => include_bytes!("../../assets/icons/color/external-link.svg"),
            Self::Mail => include_bytes!("../../assets/icons/color/mail.svg"),
            Self::Save => include_bytes!("../../assets/icons/color/save.svg"),
            Self::Pencil => include_bytes!("../../assets/icons/color/pencil.svg"),
            Self::Pin => include_bytes!("../../assets/icons/color/pin.svg"),
            Self::PinOff => include_bytes!("../../assets/icons/color/pin-off.svg"),
            Self::Image => include_bytes!("../../assets/icons/color/image.svg"),
            Self::FileText => include_bytes!("../../assets/icons/color/file-text.svg"),
            Self::Files => include_bytes!("../../assets/icons/color/files.svg"),
            Self::Link => include_bytes!("../../assets/icons/color/link.svg"),
            Self::Search => include_bytes!("../../assets/icons/color/search.svg"),
            Self::Sparkles => include_bytes!("../../assets/icons/color/sparkles.svg"),
            Self::Command => include_bytes!("../../assets/icons/color/command.svg"),
            Self::Palette => include_bytes!("../../assets/icons/color/palette.svg"),
        }
    }

    pub fn image(self) -> Arc<Image> {
        static CACHE: [OnceLock<Arc<Image>>; ColorIcon::COUNT] =
            [const { OnceLock::new() }; ColorIcon::COUNT];
        CACHE[self as usize]
            .get_or_init(|| {
                Arc::new(Image::from_bytes(
                    ImageFormat::Svg,
                    self.svg().to_vec(),
                ))
            })
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use gpui_kit::SvgRenderer;

    use super::*;

    #[test]
    fn every_color_icon_renders_with_multiple_colors() {
        let renderer = SvgRenderer::new(Arc::new(()));
        for icon in ColorIcon::ALL {
            let rendered = renderer
                .render_single_frame(icon.svg(), 1.0)
                .unwrap_or_else(|error| panic!("{icon:?} failed to render: {error}"));
            let size = rendered.size(0);
            assert!(size.width.0 > 0 && size.height.0 > 0, "{icon:?} rendered empty");
            let bytes = rendered.as_bytes(0).expect("rendered frame");
            let colors: HashSet<(u8, u8, u8)> = bytes
                .chunks_exact(4)
                .filter(|pixel| pixel[3] > 128)
                .map(|pixel| (pixel[0], pixel[1], pixel[2]))
                .collect();
            assert!(
                colors.len() > 2,
                "{icon:?} should be a multi-color icon, found {} colors",
                colors.len()
            );
        }
    }
}
