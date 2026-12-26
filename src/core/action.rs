use std::path::PathBuf;

use crate::core::command::{SettingsTab, SystemActionKind};
use crate::core::icon::Icon;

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
    CalculatorShowHistory,
    CalculatorRefreshCurrencies,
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
