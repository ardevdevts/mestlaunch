use serde::{Deserialize, Serialize};

use crate::core::fuzzy::match_query;
use crate::core::Icon;

use super::format::{file_name, format_bytes, single_line_preview};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardKind {
    Text,
    Link,
    Email,
    Color,
    Image,
    Files,
}

impl ClipboardKind {
    pub fn label(self) -> &'static str {
        match self {
            ClipboardKind::Text => "Text",
            ClipboardKind::Link => "Link",
            ClipboardKind::Email => "Email",
            ClipboardKind::Color => "Color",
            ClipboardKind::Image => "Image",
            ClipboardKind::Files => "Files",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            ClipboardKind::Text => Icon::Type,
            ClipboardKind::Link => Icon::Link,
            ClipboardKind::Email => Icon::Mail,
            ClipboardKind::Color => Icon::Palette,
            ClipboardKind::Image => Icon::Image,
            ClipboardKind::Files => Icon::Files,
        }
    }

    pub fn is_textual(self) -> bool {
        matches!(
            self,
            ClipboardKind::Text | ClipboardKind::Link | ClipboardKind::Email | ClipboardKind::Color
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardFilter {
    All,
    Text,
    Links,
    Emails,
    Images,
    Files,
    Colors,
}

impl ClipboardFilter {
    pub const ALL: [ClipboardFilter; 7] = [
        ClipboardFilter::All,
        ClipboardFilter::Text,
        ClipboardFilter::Links,
        ClipboardFilter::Emails,
        ClipboardFilter::Images,
        ClipboardFilter::Files,
        ClipboardFilter::Colors,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ClipboardFilter::All => "All",
            ClipboardFilter::Text => "Text",
            ClipboardFilter::Links => "Links",
            ClipboardFilter::Emails => "Emails",
            ClipboardFilter::Images => "Images",
            ClipboardFilter::Files => "Files",
            ClipboardFilter::Colors => "Colors",
        }
    }

    pub fn matches(self, kind: ClipboardKind) -> bool {
        match self {
            ClipboardFilter::All => true,
            ClipboardFilter::Text => kind == ClipboardKind::Text,
            ClipboardFilter::Links => kind == ClipboardKind::Link,
            ClipboardFilter::Emails => kind == ClipboardKind::Email,
            ClipboardFilter::Images => kind == ClipboardKind::Image,
            ClipboardFilter::Files => kind == ClipboardKind::Files,
            ClipboardFilter::Colors => kind == ClipboardKind::Color,
        }
    }

    pub fn next(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|filter| *filter == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Debug)]
pub enum ClipboardPayload {
    Text {
        text: String,
        html: Option<String>,
        rtf: Option<String>,
    },
    Image {
        png: Vec<u8>,
        width: u32,
        height: u32,
        fingerprint: String,
    },
    Files(Vec<String>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub id: String,
    pub kind: ClipboardKind,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub html: Option<String>,
    #[serde(default)]
    pub rtf: Option<String>,
    #[serde(default)]
    pub image_file: Option<String>,
    #[serde(default)]
    pub thumb_file: Option<String>,
    #[serde(default)]
    pub image_width: u32,
    #[serde(default)]
    pub image_height: u32,
    #[serde(default)]
    pub image_bytes: u64,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub source_app: Option<String>,
    pub captured_at: f64,
    #[serde(default)]
    pub first_copied_at: f64,
    #[serde(default = "default_copy_count")]
    pub copy_count: u32,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub custom_name: Option<String>,
    #[serde(default)]
    pub fingerprint: String,
}

impl ClipboardItem {
    pub fn kind_label(&self) -> &'static str {
        self.kind.label()
    }

    pub fn icon(&self) -> Icon {
        self.kind.icon()
    }

    pub fn display_title(&self) -> String {
        if let Some(name) = self
            .custom_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            return name.to_string();
        }
        match self.kind {
            ClipboardKind::Image => {
                if self.image_width > 0 && self.image_height > 0 {
                    format!("Image ({}×{})", self.image_width, self.image_height)
                } else {
                    "Image".to_string()
                }
            }
            ClipboardKind::Files => {
                if self.files.len() == 1 {
                    file_name(&self.files[0])
                } else if self.files.len() > 1 {
                    format!("{} files", self.files.len())
                } else {
                    "Files".to_string()
                }
            }
            _ => self
                .text
                .as_deref()
                .map(|text| single_line_preview(text, 96))
                .filter(|preview| !preview.is_empty())
                .unwrap_or_else(|| self.kind.label().to_string()),
        }
    }

    pub fn preview_text(&self) -> String {
        match self.kind {
            ClipboardKind::Image => {
                let mut parts = vec![format!("{}×{}", self.image_width, self.image_height)];
                if self.image_bytes > 0 {
                    parts.push(format_bytes(self.image_bytes));
                }
                parts.join(" · ")
            }
            ClipboardKind::Files => {
                if self.files.is_empty() {
                    "No files".to_string()
                } else {
                    self.files
                        .iter()
                        .map(|path| file_name(path))
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            }
            _ => self
                .text
                .as_deref()
                .map(|text| single_line_preview(text, 96))
                .unwrap_or_default(),
        }
    }

    pub fn payload(&self, plain: bool, image_png: Option<Vec<u8>>) -> Option<ClipboardPayload> {
        match self.kind {
            ClipboardKind::Image => {
                let png = image_png?;
                Some(ClipboardPayload::Image {
                    png,
                    width: self.image_width,
                    height: self.image_height,
                    fingerprint: self.fingerprint.clone(),
                })
            }
            ClipboardKind::Files => Some(ClipboardPayload::Files(self.files.clone())),
            _ => Some(ClipboardPayload::Text {
                text: self.text.clone().unwrap_or_default(),
                html: if plain { None } else { self.html.clone() },
                rtf: if plain { None } else { self.rtf.clone() },
            }),
        }
    }

    pub fn matches_query(&self, query: &str) -> bool {
        let query = query.trim();
        if query.is_empty() {
            return true;
        }
        if let Some(name) = &self.custom_name {
            if match_query(query, name).is_some() {
                return true;
            }
        }
        if match_query(query, self.kind.label()).is_some() {
            return true;
        }
        if let Some(source) = &self.source_app {
            if match_query(query, source).is_some() {
                return true;
            }
        }
        if let Some(text) = &self.text {
            let prefix: String = text.chars().take(2048).collect();
            if match_query(query, &prefix).is_some() {
                return true;
            }
        }
        for file in &self.files {
            if match_query(query, file).is_some() {
                return true;
            }
        }
        false
    }
}

fn default_copy_count() -> u32 {
    1
}
