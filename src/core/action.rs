use std::path::PathBuf;

use crate::core::command::SystemActionKind;
use crate::core::icon::Icon;

/// File action variants beyond `OpenFile` are produced by PER-89.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionCommand {
    OpenEntry(String),
    RunCommand(String),
    OpenApplication(PathBuf),
    RevealPath(PathBuf),
    RevealFilePath(PathBuf),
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
    RefreshApplications,
    ClipboardPaste(String),
    ClipboardCopy(String),
    ClipboardPastePlain(String),
    ClipboardTogglePin(String),
    ClipboardDelete(String),
    ClipboardDeleteOlder {
        minutes: u32,
    },
    ClipboardClearAll,
    ClipboardSaveToFile(String),
    ClipboardRename {
        id: String,
        name: String,
    },
    ClipboardOpenLink(String),
    ClipboardRevealFile(String),
    CalculatorCopy {
        expression: String,
        answer: String,
        raw: String,
    },
    CalculatorPutInSearch {
        expression: String,
        answer: String,
        raw: String,
    },
    CalculatorCopyCalculation {
        expression: String,
        answer: String,
        raw: String,
    },
    CalculatorCopyUnformatted {
        expression: String,
        answer: String,
        raw: String,
    },
    CalculatorSwapUnits {
        query: String,
    },
    EmojiPaste {
        glyph: String,
        shortcode: String,
    },
    EmojiCopy {
        glyph: String,
        shortcode: String,
    },
    EmojiSetSkinTone(crate::core::settings::EmojiSkinTone),
    EmojiClearRecent,
    CalculatorShowHistory,
    CalculatorRefreshCurrencies,
    OpenFile(PathBuf),
    CopyFile(PathBuf),
    OpenInTerminal(PathBuf),
    RunAsAdmin(PathBuf),
    RenameFile {
        path: PathBuf,
        new_name: String,
    },
    RecyclePath(PathBuf),
    DuplicateFile(PathBuf),
    PreviewFile(PathBuf),
    ExcludeFromIndex(PathBuf),
    IndexFiles,
    StopIndexing,
    ResetFileSearch,
    PopToRoot,
    Quit,
}

#[derive(Clone, Debug)]
pub struct ActionSpec {
    pub title: String,
    pub shortcut: Option<String>,
    pub command: ActionCommand,
    pub children: Vec<ActionSpec>,
    pub primary: bool,
    pub icon: Icon,
    pub dangerous: bool,
}

impl ActionSpec {
    pub fn new(title: impl Into<String>, command: ActionCommand) -> Self {
        Self {
            title: title.into(),
            shortcut: None,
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
