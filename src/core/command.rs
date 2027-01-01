use crate::core::action::ActionCommand;
use crate::core::hotkey::Hotkey;
use crate::core::icon::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemActionKind {
    OpenSettings,
    OpenTaskManager,
    OpenFileExplorer,
    OpenTerminal,
    LockScreen,
}

impl SystemActionKind {
    pub const ALL: [SystemActionKind; 5] = [
        SystemActionKind::OpenSettings,
        SystemActionKind::OpenTaskManager,
        SystemActionKind::OpenFileExplorer,
        SystemActionKind::OpenTerminal,
        SystemActionKind::LockScreen,
    ];

    pub fn title(self) -> &'static str {
        match self {
            SystemActionKind::OpenSettings => {
                if cfg!(windows) {
                    "Open Windows Settings"
                } else {
                    "Open Settings"
                }
            }
            SystemActionKind::OpenTaskManager => {
                if cfg!(target_os = "linux") {
                    "Open System Monitor"
                } else {
                    "Open Task Manager"
                }
            }
            SystemActionKind::OpenFileExplorer => {
                if cfg!(windows) {
                    "Open File Explorer"
                } else {
                    "Open File Manager"
                }
            }
            SystemActionKind::OpenTerminal => "Open Terminal",
            SystemActionKind::LockScreen => "Lock Screen",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            SystemActionKind::OpenSettings => "System",
            SystemActionKind::OpenTaskManager => "System",
            SystemActionKind::OpenFileExplorer => "System",
            SystemActionKind::OpenTerminal => "System",
            SystemActionKind::LockScreen => "System",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            SystemActionKind::OpenSettings => Icon::Settings,
            SystemActionKind::OpenTaskManager => Icon::Monitor,
            SystemActionKind::OpenFileExplorer => Icon::Folder,
            SystemActionKind::OpenTerminal => Icon::Terminal,
            SystemActionKind::LockScreen => Icon::Lock,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Clipboard,
    Shortcuts,
    Applications,
    Files,
    About,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 6] = [
        SettingsTab::General,
        SettingsTab::Clipboard,
        SettingsTab::Shortcuts,
        SettingsTab::Applications,
        SettingsTab::Files,
        SettingsTab::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            SettingsTab::General => "General",
            SettingsTab::Clipboard => "Clipboard",
            SettingsTab::Shortcuts => "Commands & Shortcuts",
            SettingsTab::Applications => "Applications",
            SettingsTab::Files => "Files",
            SettingsTab::About => "About",
        }
    }

    pub fn nav_title(self) -> &'static str {
        match self {
            SettingsTab::Shortcuts => "Shortcuts",
            _ => self.title(),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            SettingsTab::General => "Launcher, appearance, calculator, and search visibility",
            SettingsTab::Clipboard => "History, retention, and privacy",
            SettingsTab::Shortcuts => {
                "Aliases, hotkeys, and favorites for commands and system actions"
            }
            SettingsTab::Applications => {
                "Visibility, favorites, aliases, and hotkeys for installed apps"
            }
            SettingsTab::Files => "Search scopes, ignore rules, and file results",
            SettingsTab::About => "Version and application information",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            SettingsTab::General => Icon::Sliders,
            SettingsTab::Clipboard => Icon::Clipboard,
            SettingsTab::Shortcuts => Icon::Keyboard,
            SettingsTab::Applications => Icon::App,
            SettingsTab::Files => Icon::Files,
            SettingsTab::About => Icon::Info,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandView {
    Settings(SettingsTab),
    Clipboard,
    Files,
    Emoji,
}

#[derive(Clone, Debug)]
pub struct Command {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub keywords: Vec<String>,
    pub icon: Icon,
    pub default_hotkey: Option<Hotkey>,
    pub view: Option<CommandView>,
    pub action: Option<ActionCommand>,
}

impl Command {
    pub fn new(id: impl Into<String>, title: impl Into<String>, icon: Icon) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            keywords: Vec::new(),
            icon,
            default_hotkey: None,
            view: None,
            action: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn keywords(mut self, keywords: &[&str]) -> Self {
        self.keywords = keywords.iter().map(|k| k.to_string()).collect();
        self
    }

    pub fn default_hotkey(mut self, hotkey: Hotkey) -> Self {
        self.default_hotkey = Some(hotkey);
        self
    }

    pub fn view(mut self, view: CommandView) -> Self {
        self.view = Some(view);
        self
    }

    pub fn action(mut self, action: ActionCommand) -> Self {
        self.action = Some(action);
        self
    }
}
