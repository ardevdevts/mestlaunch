use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::core::action::ActionCommand;
use crate::core::command::SystemActionKind;
use crate::core::icon::Icon;
use crate::core::ranking::SearchProfile;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Application,
    Command,
    SystemAction,
    File,
    QueryResult,
    Calculator,
}

#[derive(Clone, Copy, Debug)]
pub struct KindDescriptor {
    pub label: &'static str,
    pub section_title: &'static str,
    pub open_verb: &'static str,
    pub rank_priority: u8,
}

impl EntryKind {
    pub fn descriptor(self) -> KindDescriptor {
        match self {
            EntryKind::Application => KindDescriptor {
                label: "Application",
                section_title: "Applications",
                open_verb: "Open Application",
                rank_priority: 3,
            },
            EntryKind::Command => KindDescriptor {
                label: "Command",
                section_title: "Commands",
                open_verb: "Run Command",
                rank_priority: 2,
            },
            EntryKind::SystemAction => KindDescriptor {
                label: "System Action",
                section_title: "System Actions",
                open_verb: "Run System Action",
                rank_priority: 1,
            },
            EntryKind::File => KindDescriptor {
                label: "File",
                section_title: "Files",
                open_verb: "Open File",
                rank_priority: 4,
            },
            EntryKind::QueryResult => KindDescriptor {
                label: "Result",
                section_title: "Results",
                open_verb: "Open Result",
                rank_priority: 5,
            },
            EntryKind::Calculator => KindDescriptor {
                label: "Calculator",
                section_title: "Calculator",
                open_verb: "Copy Answer",
                rank_priority: 0,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub enum EntryPayload {
    Application {
        path: PathBuf,
    },
    Command {
        command_id: String,
    },
    SystemAction {
        action: SystemActionKind,
    },
    File {
        path: PathBuf,
        /// Read by the detail pane and folder actions (PER-88 / PER-89).
        #[allow(dead_code)]
        is_dir: bool,
    },
    QueryResult {
        action: ActionCommand,
    },
    Calculator {
        expression: String,
        answer: String,
        raw: String,
        swap_query: Option<String>,
        can_chain: bool,
    },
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
            &self.alternate_titles,
            self.subtitle.as_deref(),
            &self.keywords,
            self.owner_name.as_deref(),
        );
    }

    pub fn is_query_driven(&self) -> bool {
        matches!(
            self.kind,
            EntryKind::QueryResult | EntryKind::Calculator | EntryKind::File
        )
    }
}
