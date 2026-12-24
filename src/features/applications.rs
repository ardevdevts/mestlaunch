use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::{
    ActionCommand, ActionSpec, Entry, EntryKind, EntryPayload, Feature, FeatureContext, Icon,
};

pub struct ApplicationsFeature {
    apps: Vec<Entry>,
}

impl ApplicationsFeature {
    pub fn new() -> Self {
        Self { apps: scan_apps() }
    }

    pub fn refresh(&mut self) {
        self.apps = scan_apps();
    }

    pub fn apps(&self) -> &[Entry] {
        &self.apps
    }
}

impl Default for ApplicationsFeature {
    fn default() -> Self {
        Self::new()
    }
}

impl Feature for ApplicationsFeature {
    fn id(&self) -> &'static str {
        "applications"
    }

    fn entries(&self, _query: &str, _ctx: &FeatureContext) -> Vec<Entry> {
        self.apps.clone()
    }

    fn refresh(&mut self) {
        self.apps = scan_apps();
    }

    fn actions(&self, entry: &Entry, _ctx: &FeatureContext) -> Vec<ActionSpec> {
        let EntryPayload::Application { path } = &entry.payload else {
            return Vec::new();
        };
        vec![
            ActionSpec::new(
                "app.open",
                "Open",
                "Actions",
                ActionCommand::OpenApplication(path.clone()),
            )
            .shortcut("Enter")
            .icon(Icon::Play)
            .primary(),
            ActionSpec::new(
                "app.reveal",
                "Show in File Explorer",
                "Actions",
                ActionCommand::RevealPath(path.clone()),
            )
            .shortcut("Ctrl+Shift+O")
            .icon(Icon::FolderOpen),
            ActionSpec::new(
                "app.copy-path",
                "Copy Path",
                "Actions",
                ActionCommand::CopyText(path.to_string_lossy().to_string()),
            )
            .icon(Icon::Copy),
        ]
    }
}

fn scan_apps() -> Vec<Entry> {
    let mut roots = Vec::new();
    if let Some(appdata) = std::env::var_os("APPDATA") {
        roots.push(
            PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Some(programdata) = std::env::var_os("ProgramData") {
        roots.push(
            PathBuf::from(programdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Some(userprofile) = std::env::var_os("USERPROFILE") {
        roots.push(PathBuf::from(userprofile).join("Desktop"));
    }
    if let Some(public) = std::env::var_os("PUBLIC") {
        roots.push(PathBuf::from(public).join("Desktop"));
    }

    let mut seen_names = HashSet::new();
    let mut apps = Vec::new();
    for root in roots {
        walk(&root, 0, &mut seen_names, &mut apps);
    }
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    apps
}

fn walk(dir: &Path, depth: usize, seen_names: &mut HashSet<String>, apps: &mut Vec<Entry>) {
    if depth > 5 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            walk(&path, depth + 1, seen_names, apps);
            continue;
        }
        let Some(extension) = path.extension().and_then(|ext| ext.to_str()) else {
            continue;
        };
        if !extension.eq_ignore_ascii_case("lnk") && !extension.eq_ignore_ascii_case("exe") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let name = stem.trim();
        if name.is_empty() || is_noise(name) {
            continue;
        }
        let folded = name.to_lowercase();
        if !seen_names.insert(folded) {
            continue;
        }
        let subtitle = path
            .parent()
            .and_then(|parent| parent.file_name())
            .map(|folder| folder.to_string_lossy().to_string())
            .unwrap_or_else(|| "Application".to_string());
        let id = format!("app:{}", path.to_string_lossy().to_lowercase());
        let preference_key = format!("app:{}", name.to_lowercase());
        apps.push(
            Entry::new(
                id,
                name,
                EntryKind::Application,
                Icon::App,
                EntryPayload::Application { path: path.clone() },
            )
            .subtitle(subtitle)
            .preference_key(preference_key)
            .icon_png(crate::platform::extract_icon_png(&path))
            .keywords(&["application", "app"]),
        );
    }
}

fn is_noise(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower.starts_with('~') || lower == "desktop" {
        return true;
    }
    [
        "uninstall",
        "readme",
        "release notes",
        "website",
        "documentation",
        "manual",
        "license",
        "help",
        "unins",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}
