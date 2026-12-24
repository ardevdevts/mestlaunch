use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::core::clipboard::{
    classify_text, fingerprint_files, fingerprint_text, ClipboardItem, ClipboardKind,
    ClipboardPayload, ClipboardStore,
};
use crate::core::fuzzy::normalize_alias;
use crate::core::hotkey::{find_conflict, Hotkey, HotkeyBinding, HotkeyTarget};
use crate::core::ranking::{group_sections, rank_entries, Section};
use crate::core::settings::{ClipboardPrimaryAction, Settings};
use crate::core::{
    ActionCommand, ActionSpec, Command, CommandView, Entry, EntryKind, EntryPayload, Feature,
    FeatureContext, Icon, SystemActionKind,
};
use crate::features;
use crate::features::web_search;
use crate::platform;
use crate::storage;

pub fn now_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
        .unwrap_or(0.0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    OpenView(CommandView),
    ClosePalette,
    Quit,
    Toast(String),
    RefreshHotkeys,
    RefreshEntries,
    RefreshClipboard,
    PasteIntoPrevious,
}

pub struct AppCore {
    pub settings: Settings,
    pub features: Vec<Box<dyn Feature>>,
    pub clipboard: ClipboardStore,
}

impl AppCore {
    pub fn new() -> Self {
        let settings = storage::load_settings();
        let mut clipboard = storage::load_clipboard();
        let removed = clipboard.prune(
            settings.clipboard_max_items,
            settings.clipboard_retention_days,
            now_secs(),
        );
        for item in &removed {
            cleanup_clipboard_files(item);
        }
        let missing: Vec<ClipboardItem> = clipboard
            .items
            .iter()
            .filter(|item| {
                item.kind == ClipboardKind::Image
                    && item
                        .image_file
                        .as_deref()
                        .map(|file| !storage::clipboard_images_dir().join(file).exists())
                        .unwrap_or(true)
            })
            .cloned()
            .collect();
        for item in &missing {
            cleanup_clipboard_files(item);
            clipboard.remove(&item.id);
        }
        let core = Self {
            settings,
            features: features::builtin_features(),
            clipboard,
        };
        if !removed.is_empty() || !missing.is_empty() {
            core.save_clipboard();
        }
        core
    }

    pub fn bindings(&self) -> Vec<HotkeyBinding> {
        let mut bindings = self.settings.bindings();
        for command in self.all_commands() {
            let key = format!("cmd:{}", command.id);
            if self.settings.entry_hotkeys.contains_key(&key)
                || self.settings.cleared_hotkeys.contains(&key)
            {
                continue;
            }
            if let Some(hotkey) = command.default_hotkey.clone() {
                bindings.push(HotkeyBinding {
                    hotkey,
                    target: HotkeyTarget::RunCommand(command.id.clone()),
                });
            }
        }
        bindings
    }

    pub fn save_clipboard(&self) {
        if let Err(error) = storage::save_clipboard(&self.clipboard) {
            eprintln!("mestlauch: failed to save clipboard history: {error}");
        }
    }

    pub fn capture_clipboard(
        &mut self,
        payload: ClipboardPayload,
        source_app: Option<String>,
        now: f64,
    ) -> bool {
        if !self.settings.clipboard_enabled {
            return false;
        }
        let source_app = source_app.filter(|app| !app.eq_ignore_ascii_case("mestlauch"));
        if let Some(app) = &source_app {
            if self.settings.is_app_ignored(app) {
                return false;
            }
        }
        let (kind, text, html, rtf, files, fingerprint, image) = match payload {
            ClipboardPayload::Text { text, html, rtf } => {
                let kind = classify_text(&text);
                let fingerprint = fingerprint_text(&text);
                (kind, Some(text), html, rtf, Vec::new(), fingerprint, None)
            }
            ClipboardPayload::Image {
                png,
                width,
                height,
                fingerprint,
            } => {
                if !self.settings.clipboard_capture_images {
                    return false;
                }
                (
                    ClipboardKind::Image,
                    None,
                    None,
                    None,
                    Vec::new(),
                    fingerprint,
                    Some((png, width, height)),
                )
            }
            ClipboardPayload::Files(files) => {
                if files.is_empty() {
                    return false;
                }
                let fingerprint = fingerprint_files(&files);
                (
                    ClipboardKind::Files,
                    None,
                    None,
                    None,
                    files,
                    fingerprint,
                    None,
                )
            }
        };

        if let Some(existing) = self.clipboard.find_by_fingerprint(&fingerprint) {
            let existing_id = existing.id.clone();
            let Some(mut item) = self.clipboard.remove(&existing_id) else {
                return false;
            };
            item.captured_at = now;
            if item.first_copied_at <= 0.0 {
                item.first_copied_at = now;
            }
            item.copy_count = item.copy_count.saturating_add(1);
            if source_app.is_some() {
                item.source_app = source_app;
            }
            item.html = html;
            item.rtf = rtf;
            if let Some(text) = text {
                item.text = Some(text);
            }
            self.clipboard.items.push(item);
            self.prune_clipboard(now);
            self.save_clipboard();
            return true;
        }

        let id = self.next_clipboard_id(now, &fingerprint);
        let mut item = ClipboardItem {
            id: id.clone(),
            kind,
            text,
            html,
            rtf,
            image_file: None,
            thumb_file: None,
            image_width: 0,
            image_height: 0,
            image_bytes: 0,
            files,
            source_app,
            captured_at: now,
            first_copied_at: now,
            copy_count: 1,
            pinned: false,
            custom_name: None,
            fingerprint,
        };
        if let Some((png, width, height)) = image {
            match storage::save_clipboard_image(&id, &png) {
                Ok((image_file, thumb_file, bytes)) => {
                    item.image_file = Some(image_file);
                    item.thumb_file = Some(thumb_file);
                    item.image_width = width;
                    item.image_height = height;
                    item.image_bytes = bytes;
                }
                Err(error) => {
                    eprintln!("mestlauch: failed to store clipboard image: {error}");
                    return false;
                }
            }
        }
        self.clipboard.items.push(item);
        self.prune_clipboard(now);
        self.save_clipboard();
        true
    }

    pub fn clear_clipboard(&mut self) -> usize {
        let removed = self.clipboard.clear();
        for item in &removed {
            cleanup_clipboard_files(item);
        }
        self.save_clipboard();
        removed.len()
    }

    pub fn prune_clipboard_now(&mut self, now: f64) -> usize {
        let removed = self.prune_clipboard(now);
        if !removed.is_empty() {
            self.save_clipboard();
        }
        removed.len()
    }

    pub fn bump_clipboard_item(&mut self, id: &str, now: f64, count_copy: bool) {
        if let Some(item) = self.clipboard.get_mut(id) {
            item.captured_at = now;
            if item.first_copied_at <= 0.0 {
                item.first_copied_at = now;
            }
            if count_copy {
                item.copy_count = item.copy_count.saturating_add(1);
            }
            self.save_clipboard();
        }
    }

    pub fn clipboard_actions_for(&self, item: &ClipboardItem) -> Vec<ActionSpec> {
        let id = item.id.clone();
        let primary_is_copy =
            self.settings.clipboard_primary_action == ClipboardPrimaryAction::Copy;
        let mut actions = Vec::new();
        if primary_is_copy {
            actions.push(
                ActionSpec::new(
                    "clipboard.copy",
                    "Copy to Clipboard",
                    "Actions",
                    ActionCommand::ClipboardCopy(id.clone()),
                )
                .shortcut("Enter")
                .icon(Icon::Copy)
                .primary(),
            );
            actions.push(
                ActionSpec::new(
                    "clipboard.paste",
                    "Paste to Active App",
                    "Actions",
                    ActionCommand::ClipboardPaste(id.clone()),
                )
                .shortcut("Ctrl+Enter")
                .icon(Icon::ClipboardPaste),
            );
        } else {
            actions.push(
                ActionSpec::new(
                    "clipboard.paste",
                    "Paste to Active App",
                    "Actions",
                    ActionCommand::ClipboardPaste(id.clone()),
                )
                .shortcut("Enter")
                .icon(Icon::ClipboardPaste)
                .primary(),
            );
            actions.push(
                ActionSpec::new(
                    "clipboard.copy",
                    "Copy to Clipboard",
                    "Actions",
                    ActionCommand::ClipboardCopy(id.clone()),
                )
                .shortcut("Ctrl+Enter")
                .icon(Icon::Copy),
            );
        }
        if item.kind.is_textual() {
            actions.push(
                ActionSpec::new(
                    "clipboard.paste-plain",
                    "Paste as Plain Text",
                    "Actions",
                    ActionCommand::ClipboardPastePlain(id.clone()),
                )
                .icon(Icon::Type),
            );
        }
        if item.kind == ClipboardKind::Link {
            if let Some(url) = &item.text {
                actions.push(
                    ActionSpec::new(
                        "clipboard.open-link",
                        "Open Link",
                        "Actions",
                        ActionCommand::ClipboardOpenLink(url.clone()),
                    )
                    .icon(Icon::ExternalLink),
                );
            }
        }
        if item.kind == ClipboardKind::Email {
            if let Some(email) = &item.text {
                actions.push(
                    ActionSpec::new(
                        "clipboard.compose-email",
                        "Compose Email",
                        "Actions",
                        ActionCommand::ClipboardOpenLink(format!("mailto:{email}")),
                    )
                    .icon(Icon::Mail),
                );
            }
        }
        if item.kind == ClipboardKind::Files {
            if let Some(first) = item.files.first() {
                actions.push(
                    ActionSpec::new(
                        "clipboard.reveal",
                        "Show in File Explorer",
                        "Actions",
                        ActionCommand::ClipboardRevealFile(first.clone()),
                    )
                    .icon(Icon::FolderOpen),
                );
            }
        }
        actions.push(
            ActionSpec::new(
                "clipboard.save",
                "Save to File",
                "Actions",
                ActionCommand::ClipboardSaveToFile(id.clone()),
            )
            .icon(Icon::Save),
        );
        actions.push(
            ActionSpec::new(
                "clipboard.rename",
                "Rename Entry",
                "Manage",
                ActionCommand::ClipboardRename {
                    id: id.clone(),
                    name: String::new(),
                },
            )
            .shortcut("Ctrl+E")
            .icon(Icon::Pencil),
        );
        actions.push(
            ActionSpec::new(
                "clipboard.pin",
                if item.pinned {
                    "Unpin Entry"
                } else {
                    "Pin Entry"
                },
                "Manage",
                ActionCommand::ClipboardTogglePin(id.clone()),
            )
            .shortcut("Ctrl+.")
            .icon(if item.pinned { Icon::PinOff } else { Icon::Pin }),
        );
        actions.push(
            ActionSpec::new(
                "clipboard.delete",
                "Delete Entry",
                "Manage",
                ActionCommand::ClipboardDelete(id.clone()),
            )
            .shortcut("Ctrl+X")
            .icon(Icon::Trash)
            .dangerous(),
        );
        let mut delete_children = Vec::new();
        for (label, minutes) in [
            ("Last 5 Minutes", 5u32),
            ("Last 15 Minutes", 15),
            ("Last 30 Minutes", 30),
            ("Last Hour", 60),
            ("Last 24 Hours", 1440),
        ] {
            delete_children.push(
                ActionSpec::new(
                    format!("clipboard.delete-{minutes}"),
                    label,
                    "Manage",
                    ActionCommand::ClipboardDeleteOlder { minutes },
                )
                .icon(Icon::Trash)
                .dangerous(),
            );
        }
        actions.push(
            ActionSpec::new(
                "clipboard.delete-older",
                "Delete Entries…",
                "Manage",
                ActionCommand::PopToRoot,
            )
            .icon(Icon::Eraser)
            .dangerous()
            .children(delete_children),
        );
        actions.push(
            ActionSpec::new(
                "clipboard.clear-all",
                "Delete All Entries",
                "Manage",
                ActionCommand::ClipboardClearAll,
            )
            .shortcut("Ctrl+Shift+X")
            .icon(Icon::Eraser)
            .dangerous(),
        );
        actions
    }

    fn next_clipboard_id(&self, now: f64, fingerprint: &str) -> String {
        let millis = (now * 1000.0) as u64;
        let hash: String = fingerprint
            .rsplit(':')
            .next()
            .unwrap_or("0")
            .chars()
            .take(8)
            .collect();
        let base = format!("clip-{millis}-{hash}");
        if self.clipboard.get(&base).is_none() {
            return base;
        }
        let mut counter = 1u32;
        loop {
            let candidate = format!("{base}-{counter}");
            if self.clipboard.get(&candidate).is_none() {
                return candidate;
            }
            counter += 1;
        }
    }

    fn prune_clipboard(&mut self, now: f64) -> Vec<ClipboardItem> {
        let removed = self.clipboard.prune(
            self.settings.clipboard_max_items,
            self.settings.clipboard_retention_days,
            now,
        );
        for item in &removed {
            cleanup_clipboard_files(item);
        }
        removed
    }

    fn clipboard_payload_for(&self, item: &ClipboardItem, plain: bool) -> Option<ClipboardPayload> {
        let image_png = if item.kind == ClipboardKind::Image {
            item.image_file
                .as_deref()
                .and_then(storage::load_clipboard_image)
        } else {
            None
        };
        item.payload(plain, image_png)
    }

    fn export_clipboard_item(&self, item: &ClipboardItem) -> Result<PathBuf, String> {
        let stamp = (item.captured_at * 1000.0) as u64;
        match item.kind {
            ClipboardKind::Image => {
                let png = item
                    .image_file
                    .as_deref()
                    .and_then(storage::load_clipboard_image)
                    .ok_or_else(|| "Image file is missing".to_string())?;
                storage::export_clipboard_file(&format!("clipboard-{stamp}.png"), &png)
            }
            ClipboardKind::Files => {
                let mut saved = None;
                for file in &item.files {
                    let path = std::path::Path::new(file);
                    if path.is_file() {
                        let name = path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or("clipboard-file");
                        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
                        saved = Some(storage::export_clipboard_file(name, &bytes)?);
                    }
                }
                saved.ok_or_else(|| "No files to save".to_string())
            }
            _ => {
                let text = item.text.clone().unwrap_or_default();
                let extension = match item.kind {
                    ClipboardKind::Link => "url",
                    _ => "txt",
                };
                storage::export_clipboard_file(
                    &format!("clipboard-{stamp}.{extension}"),
                    text.as_bytes(),
                )
            }
        }
    }

    pub fn save(&self) {
        if let Err(error) = storage::save_settings(&self.settings) {
            eprintln!("mestlauch: failed to save settings: {error}");
        }
    }

    pub fn all_commands(&self) -> Vec<Command> {
        self.features
            .iter()
            .flat_map(|feature| feature.commands())
            .collect()
    }

    pub fn command_by_id(&self, id: &str) -> Option<Command> {
        self.all_commands().into_iter().find(|command| command.id == id)
    }

    pub fn all_entries(&self, query: &str) -> Vec<Entry> {
        let ctx = FeatureContext {
            settings: &self.settings,
            now: now_secs(),
        };
        let mut entries = Vec::new();
        for command in self.all_commands() {
            let mut entry = Entry::new(
                format!("cmd:{}", command.id),
                command.title.clone(),
                EntryKind::Command,
                command.icon,
                EntryPayload::Command {
                    command_id: command.id.clone(),
                },
            )
            .preference_key(format!("cmd:{}", command.id));
            if let Some(subtitle) = command.subtitle.clone() {
                entry = entry.subtitle(subtitle);
            }
            if !command.keywords.is_empty() {
                let keywords: Vec<&str> = command.keywords.iter().map(String::as_str).collect();
                entry = entry.keywords(&keywords);
            }
            entries.push(entry);
        }
        for feature in &self.features {
            entries.extend(feature.entries(query, &ctx));
        }
        entries
    }

    pub fn search(&self, query: &str, now: f64) -> Vec<Section> {
        let entries = self.all_entries(query);
        let ranked = rank_entries(&entries, query, &self.settings, now);
        group_sections(ranked)
    }

    pub fn settings_entries(&self) -> Vec<Entry> {
        let mut entries = self.all_entries("");
        entries.sort_by(|a, b| {
            a.kind
                .descriptor()
                .rank_priority
                .cmp(&b.kind.descriptor().rank_priority)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        entries
    }

    pub fn entry_by_preference_key(&self, key: &str) -> Option<Entry> {
        self.all_entries("")
            .into_iter()
            .find(|entry| entry.preference_key == key)
    }

    fn entry_by_id(&self, id: &str) -> Option<Entry> {
        self.all_entries("")
            .into_iter()
            .find(|entry| entry.id == id)
    }

    pub fn actions_for(&self, entry: &Entry, now: f64) -> Vec<ActionSpec> {
        let ctx = FeatureContext {
            settings: &self.settings,
            now,
        };
        let mut actions = Vec::new();
        for feature in &self.features {
            actions.extend(feature.actions(entry, &ctx));
        }

        if !actions.iter().any(|action| action.primary) {
            let (title, command) = match &entry.payload {
                EntryPayload::Application { path } => (
                    "Open".to_string(),
                    ActionCommand::OpenApplication(path.clone()),
                ),
                EntryPayload::Command { command_id } => (
                    "Run Command".to_string(),
                    ActionCommand::RunCommand(command_id.clone()),
                ),
                EntryPayload::SystemAction { action } => (
                    entry.kind.descriptor().open_verb.to_string(),
                    ActionCommand::SystemAction(*action),
                ),
                EntryPayload::QueryResult { action } => (
                    entry.kind.descriptor().open_verb.to_string(),
                    action.clone(),
                ),
            };
            let dangerous = match &entry.payload {
                EntryPayload::Command { command_id } => command_id == "quit",
                EntryPayload::SystemAction { action } => {
                    matches!(action, SystemActionKind::LockScreen)
                }
                _ => false,
            };
            let mut primary = ActionSpec::new("entry.primary", title, "Actions", command)
                .shortcut("Enter")
                .icon(entry.icon)
                .primary();
            if dangerous {
                primary = primary.dangerous();
            }
            actions.insert(0, primary);
        }

        if let Some(position) = actions.iter().position(|action| action.primary) {
            if position > 0 {
                let primary = actions.remove(position);
                actions.insert(0, primary);
            }
        }

        if !entry.is_query_driven() {
            let key = entry.preference_key.clone();
            let title = entry.name.clone();
            let mut configure_children = vec![
                ActionSpec::new(
                    "configure.hotkey",
                    "Set Hotkey",
                    "Configure",
                    ActionCommand::SetHotkey {
                        preference_key: key.clone(),
                        title: title.clone(),
                    },
                )
                .icon(Icon::Keyboard),
                ActionSpec::new(
                    "configure.alias",
                    "Set Alias",
                    "Configure",
                    ActionCommand::SetAlias {
                        preference_key: key.clone(),
                        title: title.clone(),
                    },
                )
                .icon(Icon::Tag),
            ];
            if self.settings.entry_hotkeys.contains_key(&key) {
                configure_children.push(
                    ActionSpec::new(
                        "configure.clear-hotkey",
                        "Delete Hotkey",
                        "Configure",
                        ActionCommand::ClearHotkey {
                            preference_key: key.clone(),
                        },
                    )
                    .icon(Icon::Trash)
                    .dangerous(),
                );
            }
            if self.settings.aliases.contains_key(&key) {
                configure_children.push(
                    ActionSpec::new(
                        "configure.clear-alias",
                        "Delete Alias",
                        "Configure",
                        ActionCommand::ClearAlias {
                            preference_key: key.clone(),
                        },
                    )
                    .icon(Icon::Trash)
                    .dangerous(),
                );
            }
            actions.push(
                ActionSpec::new(
                    "configure",
                    "Configure Command",
                    "Configure",
                    ActionCommand::PopToRoot,
                )
                .icon(Icon::Sliders)
                .children(configure_children),
            );

            let favorite_title = if self.settings.is_favorite(&key) {
                "Remove from Favorites"
            } else {
                "Add to Favorites"
            };
            let favorite_icon = if self.settings.is_favorite(&key) {
                Icon::StarOff
            } else {
                Icon::Star
            };
            actions.push(
                ActionSpec::new(
                    "manage.favorite",
                    favorite_title,
                    "Manage",
                    ActionCommand::ToggleFavorite {
                        preference_key: key.clone(),
                    },
                )
                .shortcut("Ctrl+F")
                .icon(favorite_icon),
            );
            let disabled = self.settings.disabled_entries.contains(&key);
            let disable_action = ActionSpec::new(
                "manage.disable",
                if disabled { "Enable" } else { "Disable" },
                "Manage",
                ActionCommand::ToggleDisabled {
                    preference_key: key.clone(),
                },
            )
            .icon(if disabled { Icon::Eye } else { Icon::EyeOff });
            actions.push(if disabled {
                disable_action
            } else {
                disable_action.dangerous()
            });
            actions.push(
                ActionSpec::new(
                    "manage.reset",
                    "Reset Ranking",
                    "Manage",
                    ActionCommand::ResetRanking {
                        preference_key: key.clone(),
                    },
                )
                .icon(Icon::RotateCcw)
                .dangerous(),
            );
        }

        actions
    }

    pub fn execute(&mut self, action: &ActionCommand, query: &str, now: f64) -> Vec<Effect> {
        match action {
            ActionCommand::OpenEntry(entry_id) => {
                let Some(entry) = self.entry_by_id(entry_id) else {
                    return vec![Effect::Toast("Entry is no longer available".to_string())];
                };
                self.record_open(&entry, query, now);
                match entry.payload.clone() {
                    EntryPayload::Application { path } => {
                        match platform::open_path(&path) {
                            Ok(()) => vec![Effect::ClosePalette],
                            Err(error) => vec![Effect::Toast(error)],
                        }
                    }
                    EntryPayload::Command { command_id } => {
                        self.run_command(&command_id, query, now)
                    }
                    EntryPayload::SystemAction { action } => {
                        match platform::run_system_action(action) {
                            Ok(()) => vec![Effect::ClosePalette],
                            Err(error) => vec![Effect::Toast(error)],
                        }
                    }
                    EntryPayload::QueryResult { action } => self.execute(&action, query, now),
                }
            }
            ActionCommand::RunCommand(command_id) => self.run_command(command_id, query, now),
            ActionCommand::OpenApplication(path) => match platform::open_path(path) {
                Ok(()) => vec![Effect::ClosePalette],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::RevealPath(path) => match platform::reveal_path(path) {
                Ok(()) => vec![Effect::Toast("Opened in File Explorer".to_string())],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::OpenUrl(url) => match platform::open_url(url) {
                Ok(()) => vec![Effect::ClosePalette],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::WebSearch(query) => {
                match platform::open_url(&web_search::search_url(query)) {
                    Ok(()) => vec![Effect::ClosePalette],
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::CopyText(text) => match platform::copy_to_clipboard(text) {
                Ok(()) => vec![Effect::Toast("Copied to clipboard".to_string())],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::SystemAction(kind) => match platform::run_system_action(*kind) {
                Ok(()) => vec![Effect::ClosePalette],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::SetAlias { .. } | ActionCommand::SetHotkey { .. } => Vec::new(),
            ActionCommand::ClearAlias { preference_key } => {
                self.settings.aliases.remove(preference_key);
                self.save();
                vec![Effect::Toast("Alias removed".to_string())]
            }
            ActionCommand::ClearHotkey { preference_key } => {
                self.settings.entry_hotkeys.remove(preference_key);
                self.save();
                vec![
                    Effect::RefreshHotkeys,
                    Effect::Toast("Hotkey removed".to_string()),
                ]
            }
            ActionCommand::ToggleFavorite { preference_key } => {
                self.settings.toggle_favorite(preference_key);
                let favorite = self.settings.is_favorite(preference_key);
                self.save();
                vec![Effect::Toast(if favorite {
                    "Added to Favorites".to_string()
                } else {
                    "Removed from Favorites".to_string()
                })]
            }
            ActionCommand::ToggleDisabled { preference_key } => {
                self.settings.toggle_disabled(preference_key);
                let disabled = self.settings.disabled_entries.contains(preference_key);
                self.save();
                vec![
                    Effect::RefreshHotkeys,
                    Effect::Toast(if disabled {
                        "Disabled".to_string()
                    } else {
                        "Enabled".to_string()
                    }),
                ]
            }
            ActionCommand::ResetRanking { preference_key } => {
                self.settings.frecency.reset(preference_key);
                self.save();
                vec![Effect::Toast("Ranking reset".to_string())]
            }
            ActionCommand::OpenSettings(tab) => {
                vec![Effect::OpenView(CommandView::Settings(*tab))]
            }
            ActionCommand::RefreshApplications => {
                for feature in &mut self.features {
                    feature.refresh();
                }
                vec![
                    Effect::RefreshEntries,
                    Effect::Toast("Applications refreshed".to_string()),
                ]
            }
            ActionCommand::ClipboardPaste(id) => {
                let Some(item) = self.clipboard.get(id).cloned() else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                let plain = self.settings.clipboard_prefer_plain_text;
                let Some(payload) = self.clipboard_payload_for(&item, plain) else {
                    return vec![Effect::Toast(
                        "Could not restore clipboard item".to_string(),
                    )];
                };
                match platform::write_clipboard(&payload) {
                    Ok(()) => {
                        self.bump_clipboard_item(id, now, false);
                        vec![Effect::PasteIntoPrevious]
                    }
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::ClipboardCopy(id) => {
                let Some(item) = self.clipboard.get(id).cloned() else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                let Some(payload) = self.clipboard_payload_for(&item, false) else {
                    return vec![Effect::Toast(
                        "Could not restore clipboard item".to_string(),
                    )];
                };
                match platform::write_clipboard(&payload) {
                    Ok(()) => {
                        self.bump_clipboard_item(id, now, true);
                        vec![Effect::Toast("Copied to clipboard".to_string())]
                    }
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::ClipboardPastePlain(id) => {
                let Some(item) = self.clipboard.get(id).cloned() else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                let Some(payload) = self.clipboard_payload_for(&item, true) else {
                    return vec![Effect::Toast(
                        "Could not restore clipboard item".to_string(),
                    )];
                };
                match platform::write_clipboard(&payload) {
                    Ok(()) => {
                        self.bump_clipboard_item(id, now, false);
                        vec![Effect::PasteIntoPrevious]
                    }
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::ClipboardTogglePin(id) => {
                let Some(pinned) = self.clipboard.toggle_pin(id) else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                self.save_clipboard();
                vec![
                    Effect::RefreshClipboard,
                    Effect::Toast(if pinned {
                        "Pinned".to_string()
                    } else {
                        "Unpinned".to_string()
                    }),
                ]
            }
            ActionCommand::ClipboardDelete(id) => {
                let Some(item) = self.clipboard.remove(id) else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                cleanup_clipboard_files(&item);
                self.save_clipboard();
                vec![
                    Effect::RefreshClipboard,
                    Effect::Toast("Deleted".to_string()),
                ]
            }
            ActionCommand::ClipboardDeleteOlder { minutes } => {
                let cutoff = now - (*minutes as f64) * 60.0;
                let removed = self.clipboard.delete_older_than(cutoff);
                for item in &removed {
                    cleanup_clipboard_files(item);
                }
                self.save_clipboard();
                vec![
                    Effect::RefreshClipboard,
                    Effect::Toast(format!("Deleted {} entries", removed.len())),
                ]
            }
            ActionCommand::ClipboardClearAll => {
                let removed = self.clipboard.clear();
                for item in &removed {
                    cleanup_clipboard_files(item);
                }
                self.save_clipboard();
                vec![
                    Effect::RefreshClipboard,
                    Effect::Toast("Clipboard history cleared".to_string()),
                ]
            }
            ActionCommand::ClipboardSaveToFile(id) => {
                let Some(item) = self.clipboard.get(id).cloned() else {
                    return vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )];
                };
                match self.export_clipboard_item(&item) {
                    Ok(path) => vec![Effect::Toast(format!("Saved to {}", path.display()))],
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::ClipboardRename { id, name } => {
                if self.clipboard.rename(id, name) {
                    self.save_clipboard();
                    vec![
                        Effect::RefreshClipboard,
                        Effect::Toast("Renamed".to_string()),
                    ]
                } else {
                    vec![Effect::Toast(
                        "Clipboard item is no longer available".to_string(),
                    )]
                }
            }
            ActionCommand::ClipboardOpenLink(url) => match platform::open_url(url) {
                Ok(()) => vec![Effect::ClosePalette],
                Err(error) => vec![Effect::Toast(error)],
            },
            ActionCommand::ClipboardRevealFile(path) => {
                match platform::reveal_path(std::path::Path::new(path)) {
                    Ok(()) => vec![Effect::Toast("Opened in File Explorer".to_string())],
                    Err(error) => vec![Effect::Toast(error)],
                }
            }
            ActionCommand::ClosePalette => vec![Effect::ClosePalette],
            ActionCommand::PopToRoot => Vec::new(),
            ActionCommand::Quit => vec![Effect::Quit],
        }
    }

    fn run_command(&mut self, command_id: &str, query: &str, now: f64) -> Vec<Effect> {
        let Some(command) = self.command_by_id(command_id) else {
            return vec![Effect::Toast("Command is no longer available".to_string())];
        };
        if let Some(view) = command.view {
            return vec![Effect::OpenView(view)];
        }
        if let Some(action) = command.action {
            return self.execute(&action, query, now);
        }
        Vec::new()
    }

    fn record_open(&mut self, entry: &Entry, query: &str, now: f64) {
        if entry.is_query_driven() {
            return;
        }
        self.settings
            .frecency
            .record(&entry.preference_key, query, now);
        self.save();
    }

    pub fn set_alias(&mut self, preference_key: &str, alias: &str) {
        let alias = normalize_alias(alias);
        if alias.is_empty() {
            self.settings.aliases.remove(preference_key);
        } else {
            self.settings
                .aliases
                .insert(preference_key.to_string(), alias);
        }
        self.save();
    }

    pub fn set_hotkey(&mut self, preference_key: &str, hotkey: Hotkey) {
        self.settings
            .entry_hotkeys
            .insert(preference_key.to_string(), hotkey);
        self.save();
    }

    pub fn set_launcher_hotkey(&mut self, hotkey: Hotkey) {
        self.settings.launcher_hotkey = hotkey;
        self.save();
    }

    pub fn conflict_for(&self, hotkey: &Hotkey, target: &HotkeyTarget) -> Option<String> {
        let bindings = self.bindings();
        let conflict = find_conflict(&bindings, hotkey, target)?;
        Some(match &conflict.target {
            HotkeyTarget::ToggleLauncher => "Open Launcher".to_string(),
            HotkeyTarget::RunCommand(id) => self
                .command_by_id(id)
                .map(|command| command.title)
                .unwrap_or_else(|| id.clone()),
            HotkeyTarget::OpenEntry(key) => self
                .entry_by_preference_key(key)
                .map(|entry| entry.name)
                .unwrap_or_else(|| key.clone()),
        })
    }
}

impl Default for AppCore {
    fn default() -> Self {
        Self::new()
    }
}

fn cleanup_clipboard_files(item: &ClipboardItem) {
    if let Some(file) = &item.image_file {
        storage::delete_clipboard_image(file);
    }
    if let Some(file) = &item.thumb_file {
        storage::delete_clipboard_image(file);
    }
}
