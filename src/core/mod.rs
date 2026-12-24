pub mod clipboard;
pub mod frecency;
pub mod fuzzy;
pub mod hotkey;
pub mod ranking;
pub mod settings;

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::core::hotkey::Hotkey;
use crate::core::ranking::SearchProfile;
use crate::core::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Application,
    Command,
    SystemAction,
    QueryResult,
}

#[derive(Clone, Copy, Debug)]
pub struct KindDescriptor {
    pub label: &'static str,
    pub section_title: &'static str,
    pub open_verb: &'static str,
    pub can_hide_from_search: bool,
    pub rank_priority: u8,
}

impl EntryKind {
    pub const ALL: [EntryKind; 4] = [
        EntryKind::SystemAction,
        EntryKind::Command,
        EntryKind::Application,
        EntryKind::QueryResult,
    ];

    pub fn descriptor(self) -> KindDescriptor {
        match self {
            EntryKind::Application => KindDescriptor {
                label: "Application",
                section_title: "Applications",
                open_verb: "Open Application",
                can_hide_from_search: true,
                rank_priority: 3,
            },
            EntryKind::Command => KindDescriptor {
                label: "Command",
                section_title: "Commands",
                open_verb: "Run Command",
                can_hide_from_search: true,
                rank_priority: 2,
            },
            EntryKind::SystemAction => KindDescriptor {
                label: "System Action",
                section_title: "System Actions",
                open_verb: "Run System Action",
                can_hide_from_search: true,
                rank_priority: 1,
            },
            EntryKind::QueryResult => KindDescriptor {
                label: "Result",
                section_title: "Results",
                open_verb: "Open Result",
                can_hide_from_search: false,
                rank_priority: 4,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    App,
    Command,
    Settings,
    Globe,
    Calculator,
    Terminal,
    Power,
    Lock,
    Folder,
    Star,
    Keyboard,
    Info,
    Search,
    Sparkles,
    Monitor,
    Clipboard,
    Rocket,
    Sliders,
    Tag,
    Trash,
    Eye,
    EyeOff,
    RotateCcw,
    Play,
    Copy,
    ExternalLink,
    StarOff,
    AlertTriangle,
    Check,
    X,
    RefreshCw,
    FolderOpen,
    Pencil,
    ArrowLeft,
    Pin,
    PinOff,
    Image,
    FileText,
    Files,
    File,
    Link,
    Palette,
    Type,
    Clock,
    Save,
    ClipboardPaste,
    ClipboardCopy,
    ClipboardList,
    Eraser,
    Hash,
    Mail,
}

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
            SystemActionKind::OpenSettings => "Open Windows Settings",
            SystemActionKind::OpenTaskManager => "Open Task Manager",
            SystemActionKind::OpenFileExplorer => "Open File Explorer",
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
    About,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 5] = [
        SettingsTab::General,
        SettingsTab::Clipboard,
        SettingsTab::Shortcuts,
        SettingsTab::Applications,
        SettingsTab::About,
    ];

    pub fn title(self) -> &'static str {
        match self {
            SettingsTab::General => "General",
            SettingsTab::Clipboard => "Clipboard",
            SettingsTab::Shortcuts => "Commands & Shortcuts",
            SettingsTab::Applications => "Applications",
            SettingsTab::About => "About",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            SettingsTab::General => Icon::Sliders,
            SettingsTab::Clipboard => Icon::Clipboard,
            SettingsTab::Shortcuts => Icon::Keyboard,
            SettingsTab::Applications => Icon::App,
            SettingsTab::About => Icon::Info,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandView {
    Settings(SettingsTab),
    Clipboard,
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

    pub fn default_hotkey(mut self, hotkey: &str) -> Self {
        self.default_hotkey = Hotkey::parse(hotkey);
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionCommand {
    OpenEntry(String),
    RunCommand(String),
    OpenApplication(PathBuf),
    RevealPath(PathBuf),
    OpenUrl(String),
    WebSearch(String),
    CopyText(String),
    SystemAction(SystemActionKind),
    SetAlias {
        preference_key: String,
        title: String,
    },
    SetHotkey {
        preference_key: String,
        title: String,
    },
    ClearAlias {
        preference_key: String,
    },
    ClearHotkey {
        preference_key: String,
    },
    ToggleFavorite {
        preference_key: String,
    },
    ToggleDisabled {
        preference_key: String,
    },
    ResetRanking {
        preference_key: String,
    },
    OpenSettings(SettingsTab),
    RefreshApplications,
    ClipboardPaste(String),
    ClipboardCopy(String),
    ClipboardPastePlain(String),
    ClipboardTogglePin(String),
    ClipboardDelete(String),
    ClipboardDeleteOlder { minutes: u32 },
    ClipboardClearAll,
    ClipboardSaveToFile(String),
    ClipboardRename { id: String, name: String },
    ClipboardOpenLink(String),
    ClipboardRevealFile(String),
    ClosePalette,
    PopToRoot,
    Quit,
}

#[derive(Clone, Debug)]
pub struct ActionSpec {
    pub id: String,
    pub title: String,
    pub shortcut: Option<String>,
    pub section: String,
    pub command: ActionCommand,
    pub children: Vec<ActionSpec>,
    pub primary: bool,
    pub icon: Icon,
    pub dangerous: bool,
}

impl ActionSpec {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        section: impl Into<String>,
        command: ActionCommand,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            shortcut: None,
            section: section.into(),
            command,
            children: Vec::new(),
            primary: false,
            icon: Icon::Play,
            dangerous: false,
        }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = icon;
        self
    }

    pub fn dangerous(mut self) -> Self {
        self.dangerous = true;
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    pub fn children(mut self, children: Vec<ActionSpec>) -> Self {
        self.children = children;
        self
    }
}

#[derive(Clone, Debug)]
pub enum EntryPayload {
    Application { path: PathBuf },
    Command { command_id: String },
    SystemAction { action: SystemActionKind },
    QueryResult { action: ActionCommand },
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub subtitle: Option<String>,
    pub alternate_titles: Vec<String>,
    pub keywords: Vec<String>,
    pub kind: EntryKind,
    pub icon: Icon,
    pub owner_name: Option<String>,
    pub preference_key: String,
    pub payload: EntryPayload,
    pub icon_png: Option<Arc<Vec<u8>>>,
    pub search: SearchProfile,
}

impl Entry {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        kind: EntryKind,
        icon: Icon,
        payload: EntryPayload,
    ) -> Self {
        let id = id.into();
        let name = name.into();
        let preference_key = id.clone();
        let mut entry = Self {
            id,
            name,
            subtitle: None,
            alternate_titles: Vec::new(),
            keywords: Vec::new(),
            kind,
            icon,
            owner_name: None,
            preference_key,
            payload,
            icon_png: None,
            search: SearchProfile::default(),
        };
        entry.rebuild_search();
        entry
    }

    pub fn subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self.rebuild_search();
        self
    }

    pub fn keywords(mut self, keywords: &[&str]) -> Self {
        self.keywords = keywords.iter().map(|k| k.to_string()).collect();
        self.rebuild_search();
        self
    }

    pub fn alternate_titles(mut self, titles: &[&str]) -> Self {
        self.alternate_titles = titles.iter().map(|t| t.to_string()).collect();
        self.rebuild_search();
        self
    }

    pub fn owner_name(mut self, owner: impl Into<String>) -> Self {
        self.owner_name = Some(owner.into());
        self.rebuild_search();
        self
    }

    pub fn preference_key(mut self, key: impl Into<String>) -> Self {
        self.preference_key = key.into();
        self
    }

    pub fn icon_png(mut self, png: Option<Vec<u8>>) -> Self {
        self.icon_png = png.map(Arc::new);
        self
    }

    pub fn rebuild_search(&mut self) {
        self.search = SearchProfile::build(
            &self.name,
            &self.alternate_titles,
            self.subtitle.as_deref(),
            &self.keywords,
            self.owner_name.as_deref(),
        );
    }

    pub fn is_query_driven(&self) -> bool {
        matches!(self.kind, EntryKind::QueryResult)
    }
}

pub struct FeatureContext<'a> {
    pub settings: &'a Settings,
    pub now: f64,
}

pub trait Feature: Send + Sync {
    fn id(&self) -> &'static str;

    fn commands(&self) -> Vec<Command> {
        Vec::new()
    }

    fn entries(&self, _query: &str, _ctx: &FeatureContext) -> Vec<Entry> {
        Vec::new()
    }

    fn actions(&self, _entry: &Entry, _ctx: &FeatureContext) -> Vec<ActionSpec> {
        Vec::new()
    }

    fn view(&self, _command_id: &str) -> Option<CommandView> {
        None
    }

    fn refresh(&mut self) {}
}
