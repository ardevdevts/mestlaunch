use gpui_kit::assets::IconName;

use crate::core::Icon;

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
    }
}
