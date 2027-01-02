use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use rune::{
    AppHandle, Curve, Easing, KeyEvent, Pixels, ShortcutId, Spring, TextEdit, Tx, WindowHandle,
};
use rune_kit::Kit;

use crate::app::{FileMutationResult, now_secs, AppCore};
use crate::core::clipboard::{ClipboardFilter, ClipboardItem};
use crate::core::fuzzy::match_query;
use crate::core::hotkey::HotkeyTarget;
use crate::core::path::path_key;
use crate::core::ranking::{RankedEntry, Section};
use crate::core::{ActionSpec, Entry, EntryKind, EntryPayload, SettingsTab};
use crate::features::emoji::{EmojiDef, EmojiFilter, ALL_EMOJIS};
use crate::features::files::model::FileRecord;
use crate::ui::{self, HEADER_HEIGHT};

mod actions;
mod clipboard;
mod emoji;
mod files;
mod hotkeys;
mod input;
mod lifecycle;
mod settings;
mod settings_controls;
mod settings_files;

#[cfg(test)]
mod tests;

pub mod render;

pub(super) use settings_controls::SelectKind;

const WINDOW_POSITION_SAVE_DELAY_MS: u64 = 250;
const COMPACT_SPRING_EPSILON: f32 = 0.0005;
const FILE_ICON_CACHE_LIMIT: usize = 64;
const ENTRY_ICON_CACHE_LIMIT: usize = 64;
const FILE_ICON_FAILED_LIMIT: usize = 256;
const FILE_ICON_QUEUE_LIMIT: usize = 512;

#[derive(Clone, Copy, Debug)]
pub(super) struct CompactMotion {
    pub(super) target: f32,
    pub(super) start: f64,
    pub(super) origin: f32,
    pub(super) velocity: f32,
    pub(super) spring: Spring,
}

impl CompactMotion {
    pub(super) fn sample(&self, now: f64) -> (f32, f32, bool) {
        let elapsed = (now - self.start).max(0.0);
        let duration = f64::from(self.spring.settling_duration_from(
            self.origin,
            self.velocity,
            self.target,
            COMPACT_SPRING_EPSILON,
        ));
        if duration <= 0.0 || elapsed >= duration {
            return (self.target, 0.0, false);
        }
        let (position, velocity) =
            self.spring
                .sample(self.origin, self.velocity, self.target, elapsed as f32);
        if !position.is_finite() || !velocity.is_finite() {
            return (self.target, 0.0, false);
        }
        (position, velocity, true)
    }
}

#[derive(Clone)]
pub(super) enum PaletteRow {
    Header { title: &'static str },
    Entry { entry_index: usize },
}

#[derive(Clone)]
pub(super) enum ClipboardRow {
    Header { title: &'static str },
    Item { index: usize },
}

#[derive(Clone, Debug)]
pub(super) struct EmojiItem {
    pub(super) def_index: usize,
    pub(super) glyph: Cow<'static, str>,
    pub(super) recent: bool,
}

impl EmojiItem {
    pub(super) fn def(&self) -> &'static EmojiDef {
        &ALL_EMOJIS[self.def_index]
    }
}

#[derive(Clone, Debug)]
pub(super) struct EmojiSection {
    pub(super) title: &'static str,
    pub(super) start: usize,
    pub(super) len: usize,
}

/// One selectable row in the Files view. `entry` is shared with `AppCore::actions_for`
/// so the Files view and inline root rows expose the same actions.
#[derive(Clone, Debug)]
pub(super) struct FileRow {
    pub(super) path: PathBuf,
    pub(super) entry: Entry,
    pub(super) is_dir: bool,
    pub(super) record: Option<FileRecord>,
}

impl FileRow {
    pub(super) fn key(&self) -> String {
        path_key(&self.path)
    }
}

/// Metadata shown in the right-hand detail pane for the selected Files row.
#[derive(Clone, Debug)]
pub(super) struct FileDetail {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) kind: String,
    pub(super) is_dir: bool,
    pub(super) extension: Option<String>,
    pub(super) size: Option<u64>,
    pub(super) created: Option<u64>,
    pub(super) modified: Option<u64>,
}

#[derive(Clone, Debug)]
pub(super) enum IconJob {
    File { path: PathBuf, is_dir: bool },
    App { id: String, path: PathBuf },
}

/// Shared handoff between the background icon worker and the UI thread.
#[derive(Default)]
pub(super) struct FileIconState {
    pub(super) queued: HashSet<PathBuf>,
    pub(super) completed: Vec<(PathBuf, Option<Arc<Vec<u8>>>)>,
    pub(super) queued_apps: HashSet<String>,
    pub(super) completed_apps: Vec<(String, Option<Arc<Vec<u8>>>)>,
}

#[derive(Clone)]
pub(super) struct ActionLevel {
    pub title: String,
    pub actions: Vec<ActionSpec>,
}

pub(super) struct ActionPanelState {
    pub levels: Vec<ActionLevel>,
    pub selected: usize,
    pub query: String,
}

#[derive(Clone)]
pub(super) enum ModalState {
    HotkeyRecorder {
        target: HotkeyTarget,
        title: String,
        conflict: Option<String>,
    },
    AliasInput {
        preference_key: String,
        title: String,
    },
    ClipboardRename {
        id: String,
        title: String,
    },
    FileRename {
        path: PathBuf,
        title: String,
        error: Option<String>,
    },
    RecycleConfirm {
        path: PathBuf,
        title: String,
    },
    CalculatorHistory {
        selected: usize,
    },
}

pub struct PaletteView {
    pub(super) kit: Kit,
    pub(super) core: AppCore,
    pub(super) app_handle: AppHandle<PaletteView>,
    pub(super) search_input: TextEdit,
    pub(super) action_search_input: TextEdit,
    pub(super) alias_input: TextEdit,
    pub(super) font_family_input: TextEdit,
    pub(super) window_opacity_input: TextEdit,
    pub(super) settings_search_input: TextEdit,
    pub(super) clipboard_rename_input: TextEdit,
    pub(super) file_rename_input: TextEdit,
    pub(super) clipboard_ignore_input: TextEdit,
    pub(super) files_ignore_input: TextEdit,
    pub(super) files_max_results_input: TextEdit,
    pub(super) query: String,
    pub(super) sections: Vec<Section>,
    pub(super) flat_entries: Vec<RankedEntry>,
    pub(super) rows: Vec<PaletteRow>,
    pub(super) selected: usize,
    pub(super) action_panel: Option<ActionPanelState>,
    pub(super) modal: Option<ModalState>,
    pub(super) settings_tab: SettingsTab,
    pub(super) settings_query: String,
    pub(super) settings_entries: Vec<Entry>,
    pub(super) settings_selected: usize,
    pub(super) clipboard_open: bool,
    pub(super) clipboard_rows: Vec<ClipboardRow>,
    pub(super) clipboard_filter: ClipboardFilter,
    pub(super) clipboard_filter_open: bool,
    pub(super) clipboard_filter_selected: usize,
    pub(super) clipboard_items: Vec<ClipboardItem>,
    pub(super) clipboard_selected: usize,
    pub(super) clipboard_preview_image: Option<(String, Pixels)>,
    pub(super) clipboard_suppress_until: Option<Instant>,
    pub(super) emoji_open: bool,
    pub(super) emoji_items: Vec<EmojiItem>,
    pub(super) emoji_sections: Vec<EmojiSection>,
    pub(super) emoji_selected: usize,
    pub(super) emoji_filter: EmojiFilter,
    pub(super) emoji_filter_open: bool,
    pub(super) emoji_filter_selected: usize,
    pub(super) emoji_skin_open: bool,
    pub(super) emoji_skin_selected: usize,
    pub(super) files_open: bool,
    pub(super) files_rows: Vec<FileRow>,
    pub(super) files_selected: usize,
    pub(super) files_detail: Option<FileDetail>,
    pub(super) files_icons: HashMap<PathBuf, Arc<Vec<u8>>>,
    pub(super) files_icons_order: VecDeque<PathBuf>,
    pub(super) files_icon_tx: Option<mpsc::Sender<IconJob>>,
    pub(super) files_icon_state: Arc<Mutex<FileIconState>>,
    pub(super) files_icon_failed: HashSet<PathBuf>,
    pub(super) files_icon_failed_order: VecDeque<PathBuf>,
    pub(super) entry_icon_failed: HashSet<String>,
    pub(super) entry_icon_failed_order: VecDeque<String>,
    pub(super) files_indexing: bool,
    pub(super) files_index_revision: u64,
    pub(super) files_search_seen_revision: u64,
    pub(super) pending_files_selection: Option<PathBuf>,
    pub(super) file_action_rx: mpsc::Receiver<FileMutationResult>,
    pub(super) previous_foreground: Option<isize>,
    pub(super) toast: Option<(String, Instant)>,
    pub(super) visible: bool,
    pub(super) palette_focused: bool,
    pub(super) compact_layout: bool,
    pub(super) compact_progress: f32,
    pub(super) compact_motion: Option<CompactMotion>,
    pub(super) reduced_motion: AtomicBool,
    pub(super) hotkeys: Vec<ShortcutId>,
    pub(super) hotkey_targets: HashMap<u32, HotkeyTarget>,
    pub(super) hotkey_errors: Vec<String>,
    pub(super) settings_window: Option<WindowHandle>,
    pub(super) palette_window: Option<WindowHandle>,
    pub(super) open_select: Option<SelectKind>,
    pub(super) palette_pending_focus: Option<&'static str>,
    pub(super) settings_pending_focus: Option<&'static str>,
    pub(super) services_started: bool,
    pub(super) runtime_services: bool,
    pub(super) clipboard_dirty: bool,
    pub(super) clipboard_pending_since: Option<Instant>,
    pub(super) window_position: Option<(i32, i32)>,
    pub(super) window_animation_release_at: Option<Instant>,
    pub(super) window_position_save_pending: bool,
    pub(super) window_position_pending_since: Option<Instant>,
    pub(super) pending_paste: Option<isize>,
    pub(super) entry_icons: HashMap<String, Pixels>,
    pub(super) entry_icons_order: VecDeque<String>,
    pub(super) app_icon: Pixels,
    pub(super) _tray: Option<rune::Tray>,
}

impl PaletteView {
    pub fn new(app_handle: AppHandle<PaletteView>) -> Self {
        let mut core = AppCore::new();
        let compact_layout = core.settings.compact_empty_state;
        let compact_progress = if compact_layout { 0.0 } else { 1.0 };
        let window_position = saved_window_placement(&core.settings).map(|p| p.position);
        let agent = crate::runtime::is_agent();
        apply_appearance_values(&core.settings);
        let app_icon = decode_png_to_pixels(include_bytes!("../../assets/icon.png"))
            .unwrap_or_else(empty_pixels);
        let kit = kit_for_settings(&core.settings);
        let files_icon_state = Arc::new(Mutex::new(FileIconState::default()));
        let (files_icon_tx, files_icon_rx) = mpsc::channel::<IconJob>();
        let icon_worker_handle = app_handle.clone();
        let icon_worker_state = files_icon_state.clone();
        if std::thread::Builder::new()
            .name("mestlauch-file-icons".into())
            .spawn(move || {
                while let Ok(job) = files_icon_rx.recv() {
                    // Never reads file contents; only OS icon themes / shell metadata.
                    match job {
                        IconJob::File { path, is_dir } => {
                            let png = crate::platform::extract_file_icon_png(&path, is_dir)
                                .map(Arc::new);
                            if let Ok(mut state) = icon_worker_state.lock() {
                                state.completed.push((path, png));
                            }
                        }
                        IconJob::App { id, path } => {
                            let png = crate::platform::extract_app_icon_png(&path).map(Arc::new);
                            if let Ok(mut state) = icon_worker_state.lock() {
                                state.completed_apps.push((id, png));
                            }
                        }
                    }
                    icon_worker_handle.wake();
                }
            })
            .is_err()
        {
            eprintln!("mestlauch: could not start file icon worker");
        }
        let (file_action_tx, file_action_rx) = mpsc::channel::<FileMutationResult>();
        core.set_file_action_sender(file_action_tx);
        if let Some(index) = core.files_index() {
            let handle = app_handle.clone();
            index.set_search_wake(Arc::new(move || handle.wake()));
        }
        let files_ignore_input = TextEdit::new(core.settings.files_ignore_patterns.join(", "));
        let files_max_results_input =
            TextEdit::new(core.settings.files_max_results.to_string());
        let mut view = Self {
            kit,
            font_family_input: TextEdit::new(core.settings.font_family.clone()),
            window_opacity_input: TextEdit::new(format_opacity_percent(core.settings.window_opacity)),
            core,
            app_handle,
            search_input: TextEdit::new(""),
            action_search_input: TextEdit::new(""),
            alias_input: TextEdit::new(""),
            settings_search_input: TextEdit::new(""),
            clipboard_rename_input: TextEdit::new(""),
            file_rename_input: TextEdit::new(""),
            clipboard_ignore_input: TextEdit::new(""),
            files_ignore_input,
            files_max_results_input,
            query: String::new(),
            sections: Vec::new(),
            flat_entries: Vec::new(),
            rows: Vec::new(),
            selected: 0,
            action_panel: None,
            modal: None,
            settings_tab: SettingsTab::General,
            settings_query: String::new(),
            settings_entries: Vec::new(),
            settings_selected: 0,
            clipboard_open: false,
            clipboard_rows: Vec::new(),
            clipboard_filter: ClipboardFilter::All,
            clipboard_filter_open: false,
            clipboard_filter_selected: 0,
            clipboard_items: Vec::new(),
            clipboard_selected: 0,
            clipboard_preview_image: None,
            clipboard_suppress_until: None,
            emoji_open: false,
            emoji_items: Vec::new(),
            emoji_sections: Vec::new(),
            emoji_selected: 0,
            emoji_filter: EmojiFilter::All,
            emoji_filter_open: false,
            emoji_filter_selected: 0,
            emoji_skin_open: false,
            emoji_skin_selected: 0,
            files_open: false,
            files_rows: Vec::new(),
            files_selected: 0,
            files_detail: None,
            files_icons: HashMap::new(),
            files_icons_order: VecDeque::new(),
            files_icon_tx: Some(files_icon_tx),
            files_icon_state,
            files_icon_failed: HashSet::new(),
            files_icon_failed_order: VecDeque::new(),
            entry_icon_failed: HashSet::new(),
            entry_icon_failed_order: VecDeque::new(),
            files_indexing: false,
            files_index_revision: 0,
            files_search_seen_revision: 0,
            pending_files_selection: None,
            file_action_rx,
            previous_foreground: None,
            toast: None,
            visible: !agent,
            palette_focused: false,
            compact_layout,
            compact_progress,
            compact_motion: None,
            reduced_motion: AtomicBool::new(false),
            hotkeys: Vec::new(),
            hotkey_targets: HashMap::new(),
            hotkey_errors: Vec::new(),
            settings_window: None,
            palette_window: None,
            open_select: None,
            palette_pending_focus: Some("search-input"),
            settings_pending_focus: None,
            services_started: false,
            runtime_services: !agent && !cfg!(test) && !rune::is_headless(),
            clipboard_dirty: false,
            clipboard_pending_since: None,
            window_position,
            window_animation_release_at: None,
            window_position_save_pending: false,
            window_position_pending_since: None,
            pending_paste: None,
            entry_icons: HashMap::new(),
            entry_icons_order: VecDeque::new(),
            app_icon,
            _tray: None,
        };
        view.refresh_results();
        view.refresh_settings_entries();
        view
    }

    pub(super) fn surface_opacity(&self) -> f32 {
        if cfg!(windows) {
            1.0
        } else {
            self.core.settings.window_opacity
        }
    }

    pub(super) fn compact_empty_state(&self) -> bool {
        self.core.settings.compact_empty_state
            && self.query.trim().is_empty()
            && !self.clipboard_open
            && !self.emoji_open
            && !self.files_open
            && self.action_panel.is_none()
            && self.modal.is_none()
    }

    pub(super) fn compact_panel_height(&self) -> f32 {
        let compact_height = ui::sp(HEADER_HEIGHT);
        let expanded_height = ui::sp(self.core.settings.window_height);
        let progress = self.compact_progress.clamp(0.0, 1.0);
        compact_height + (expanded_height - compact_height) * progress
    }

    fn resize_palette_panel(&self, panel_height: f32, tx: &mut Tx) {
        let width = ui::sp(self.core.settings.window_width);
        let (width, height) = ui::window_outer_size(width, panel_height);
        if tx.window_key() == Some("settings") {
            if let Some(handle) = self
                .palette_window
                .clone()
                .filter(|handle| !handle.is_closed())
            {
                self.app_handle.update_window(&handle, move |_s, tx| {
                    tx.set_resize_anchor(rune::ResizeAnchor::TopLeft);
                    tx.resize_window_instant((width, height));
                });
            }
            return;
        }
        tx.set_resize_anchor(rune::ResizeAnchor::TopLeft);
        tx.resize_window_instant((width, height));
    }

    pub(super) fn sync_compact_layout(&mut self, tx: &mut Tx) {
        let compact = self.compact_empty_state();
        if compact == self.compact_layout {
            return;
        }
        let now = tx.clock();
        let (origin, velocity) = self
            .compact_motion
            .and_then(|motion| {
                let (position, velocity, moving) = motion.sample(now);
                moving.then_some((position, velocity))
            })
            .unwrap_or((self.compact_progress, 0.0));
        let target = if compact { 0.0 } else { 1.0 };
        self.compact_layout = compact;
        if self.reduced_motion.load(Ordering::Relaxed)
            || ((origin - target).abs() <= COMPACT_SPRING_EPSILON
                && velocity.abs() <= COMPACT_SPRING_EPSILON * 10.0)
        {
            self.compact_progress = target;
            self.compact_motion = None;
        } else {
            self.compact_progress = origin.clamp(0.0, 1.0);
            self.compact_motion = Some(CompactMotion {
                target,
                start: now,
                origin,
                velocity,
                spring: self.kit.motion.overlay,
            });
            tx.wake_after(Duration::ZERO);
        }
        let height = self.compact_panel_height();
        self.resize_palette_panel(height, tx);
    }

    pub(super) fn snap_compact_layout(&mut self, tx: &mut Tx) {
        let compact = self.compact_empty_state();
        self.compact_layout = compact;
        self.compact_progress = if compact { 0.0 } else { 1.0 };
        self.compact_motion = None;
        let height = self.compact_panel_height();
        self.resize_palette_panel(height, tx);
    }

    pub(super) fn compact_motion_active(&self) -> bool {
        self.compact_motion.is_some()
    }

    fn step_compact_motion(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(motion) = self.compact_motion else {
            return false;
        };
        let (position, _, moving) = if self.reduced_motion.load(Ordering::Relaxed) {
            (motion.target, 0.0, false)
        } else {
            motion.sample(now)
        };
        self.compact_progress = position.clamp(0.0, 1.0);
        if moving {
            tx.wake_after(Duration::ZERO);
        } else {
            self.compact_progress = motion.target;
            self.compact_motion = None;
        }
        let height = self.compact_panel_height();
        self.resize_palette_panel(height, tx);
        true
    }

    pub(super) fn on_placement(
        &mut self,
        placement: rune::WindowPlacement,
        tx: &mut Tx,
    ) -> bool {
        if self.record_window_position(placement.position) {
            self.window_position_save_pending = true;
            self.window_position_pending_since = Some(Instant::now());
            tx.wake_after(std::time::Duration::from_millis(
                WINDOW_POSITION_SAVE_DELAY_MS,
            ));
        }
        false
    }

    fn record_window_position(&mut self, position: (i32, i32)) -> bool {
        if self.window_position == Some(position) {
            return false;
        }
        self.window_position = Some(position);
        self.core.settings.window_position = Some([position.0 as f32, position.1 as f32]);
        true
    }

    pub(super) fn flush_window_position_save(&mut self) {
        let mut save = self.window_position_save_pending;
        if let Some(handle) = self
            .palette_window
            .clone()
            .filter(|handle| !handle.is_closed())
        {
            if let Some(placement) = handle.placement() {
                save |= self.record_window_position(placement.position);
            } else if self.visible && cfg!(target_os = "linux") {
                #[cfg(target_os = "linux")]
                if let Some(position) = crate::platform::active_window_position() {
                    save |= self.record_window_position(position);
                }
            }
        }
        if save {
            self.window_position_save_pending = false;
            self.window_position_pending_since = None;
            self.core.save();
        }
    }

    pub(super) fn refresh_results(&mut self) {
        let now = now_secs();
        self.sections = if self.query.trim().is_empty() {
            self.empty_query_sections(now)
        } else {
            self.core.search(&self.query, now)
        };
        self.flat_entries.clear();
        self.rows.clear();
        for section in &self.sections {
            self.rows.push(PaletteRow::Header {
                title: section.title,
            });
            for ranked in &section.entries {
                let entry_index = self.flat_entries.len();
                self.flat_entries.push(ranked.clone());
                self.rows.push(PaletteRow::Entry { entry_index });
            }
        }
        if self.flat_entries.is_empty() {
            self.selected = 0;
        } else if self.selected >= self.flat_entries.len() {
            self.selected = self.flat_entries.len() - 1;
        }
        let entries: Vec<Entry> = self
            .flat_entries
            .iter()
            .map(|ranked| ranked.entry.clone())
            .collect();
        self.cache_entry_icons(&entries);
        self.request_inline_file_icons();
    }

    fn empty_query_sections(&self, now: f64) -> Vec<Section> {
        let ranked: Vec<RankedEntry> = self
            .core
            .search("", now)
            .into_iter()
            .flat_map(|section| section.entries)
            .collect();
        let mut favorites = Vec::new();
        let mut suggestions = Vec::new();
        for ranked_entry in ranked {
            if self
                .core
                .settings
                .is_favorite(&ranked_entry.entry.preference_key)
            {
                favorites.push(ranked_entry);
            } else {
                suggestions.push(ranked_entry);
            }
        }
        suggestions.sort_by(|a, b| {
            b.frecency
                .partial_cmp(&a.frecency)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    suggestion_priority(a.entry.kind).cmp(&suggestion_priority(b.entry.kind))
                })
                .then_with(|| {
                    a.entry
                        .name
                        .to_lowercase()
                        .cmp(&b.entry.name.to_lowercase())
                })
        });
        suggestions.truncate(8);
        let mut sections = Vec::new();
        if !favorites.is_empty() {
            sections.push(Section {
                kind: EntryKind::Application,
                title: "Favorites",
                entries: favorites,
            });
        }
        if !suggestions.is_empty() {
            sections.push(Section {
                kind: EntryKind::Application,
                title: "Suggestions",
                entries: suggestions,
            });
        }
        sections
    }

    pub(super) fn scroll_selected_into_view(&self, tx: &mut Tx) {
        if self.rows.iter().any(|row| {
            matches!(row, PaletteRow::Entry { entry_index } if *entry_index == self.selected)
        }) {
            tx.scroll_into_view(format!("entry-row-{}", self.selected));
        }
    }

    pub(super) fn refresh_settings_entries(&mut self) {
        let query = self.settings_query.trim();
        let entries = self.core.settings_entries();
        let filtered: Vec<Entry> = entries
            .into_iter()
            .filter(|entry| match self.settings_tab {
                SettingsTab::Applications => entry.kind == EntryKind::Application,
                _ => true,
            })
            .filter(|entry| {
                query.is_empty()
                    || match_query(query, &entry.name).is_some()
                    || entry
                        .subtitle
                        .as_deref()
                        .map(|subtitle| match_query(query, subtitle).is_some())
                        .unwrap_or(false)
                    || entry
                        .keywords
                        .iter()
                        .any(|keyword| match_query(query, keyword).is_some())
            })
            .collect();
        self.settings_entries = filtered;
        if self.settings_entries.is_empty() {
            self.settings_selected = 0;
        } else if self.settings_selected >= self.settings_entries.len() {
            self.settings_selected = self.settings_entries.len() - 1;
        }
        // Icons are only prepared once the Settings window is actually shown;
        // constructing the palette must not extract icons for every app/command.
        if self
            .settings_window
            .as_ref()
            .is_some_and(|handle| !handle.is_closed())
        {
            let entries = self.settings_entries.clone();
            self.cache_entry_icons(&entries);
        }
    }

    pub(super) fn cache_entry_icons(&mut self, entries: &[Entry]) {
        for entry in entries {
            if self.entry_icons.contains_key(&entry.id) {
                continue;
            }
            if let Some(png) = &entry.icon_png {
                if let Some(pixels) = decode_png_to_pixels(png) {
                    self.insert_entry_icon(entry.id.clone(), pixels);
                }
                continue;
            }
            if let EntryPayload::Application { path } = &entry.payload {
                self.request_app_icon(&entry.id, path);
            }
        }
    }

    fn insert_entry_icon(&mut self, id: String, pixels: Pixels) {
        if self.entry_icons.insert(id.clone(), pixels).is_none() {
            self.entry_icons_order.push_back(id);
            while self.entry_icons.len() > ENTRY_ICON_CACHE_LIMIT {
                let Some(oldest) = self.entry_icons_order.pop_front() else {
                    break;
                };
                self.entry_icons.remove(&oldest);
            }
        }
    }

    fn request_app_icon(&mut self, id: &str, path: &std::path::Path) {
        if self.entry_icon_failed.contains(id) || self.files_icon_tx.is_none() {
            return;
        }
        let Ok(mut state) = self.files_icon_state.lock() else {
            return;
        };
        if state.queued_apps.contains(id)
            || state.queued_apps.len() >= ENTRY_ICON_CACHE_LIMIT
        {
            return;
        }
        let Some(tx) = &self.files_icon_tx else {
            return;
        };
        if tx
            .send(IconJob::App {
                id: id.to_string(),
                path: path.to_path_buf(),
            })
            .is_err()
        {
            return;
        }
        state.queued_apps.insert(id.to_string());
    }

    /// Applies completed application-icon results on the UI thread.
    pub(super) fn drain_app_icon_results(&mut self) -> bool {
        let completed = {
            let Ok(mut state) = self.files_icon_state.lock() else {
                return false;
            };
            let completed = std::mem::take(&mut state.completed_apps);
            for (id, _) in &completed {
                state.queued_apps.remove(id);
            }
            completed
        };
        if completed.is_empty() {
            return false;
        }
        for (id, icon) in completed {
            match icon.and_then(|png| decode_png_to_pixels(&png)) {
                Some(pixels) => {
                    if self.entry_icon_failed.remove(&id) {
                        self.entry_icon_failed_order.retain(|failed| failed != &id);
                    }
                    self.insert_entry_icon(id, pixels);
                }
                None => {
                    if self.entry_icon_failed.insert(id.clone()) {
                        self.entry_icon_failed_order.push_back(id);
                        while self.entry_icon_failed.len() > FILE_ICON_FAILED_LIMIT {
                            let Some(oldest) = self.entry_icon_failed_order.pop_front() else {
                                break;
                            };
                            self.entry_icon_failed.remove(&oldest);
                        }
                    }
                }
            }
        }
        true
    }

    pub(super) fn on_ready_services(&mut self, tx: &mut Tx) {
        if self.services_started || !self.runtime_services {
            return;
        }
        self.services_started = true;
        self.start_tray();
        self.reload_hotkeys(tx);
        self.capture_clipboard_now(tx);
    }

    pub(super) fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        let mut completed = Vec::new();
        while let Ok(result) = self.file_action_rx.try_recv() {
            completed.extend(crate::app::file_mutation_effects(result));
        }
        if !completed.is_empty() {
            self.apply_effects(completed, tx);
            changed = true;
        }
        if self.drain_file_icon_results() {
            changed = true;
        }
        if self.drain_app_icon_results() {
            changed = true;
        }
        if self.step_compact_motion(now, tx) {
            changed = true;
        }
        if !self.services_started && self.runtime_services {
            self.services_started = true;
            self.start_tray();
            self.reload_hotkeys(tx);
            self.capture_clipboard_now(tx);
            changed = true;
        }
        let window_key = tx.window_key().map(str::to_owned);
        let is_settings = window_key.as_deref() == Some("settings");
        if is_settings {
            if let Some(key) = self.settings_pending_focus.take() {
                tx.focus(key, false);
                changed = true;
            }
        } else if let Some(key) = self.palette_pending_focus.take() {
            tx.focus(key, false);
            changed = true;
        }
        if let Some((_, at)) = &self.toast {
            if at.elapsed() >= std::time::Duration::from_millis(1800) {
                self.toast = None;
                changed = true;
            }
        }
        if let Some(index) = self.core.files_index().cloned() {
            let indexing = index.is_indexing();
            let index_revision = index.revision();
            let index_changed =
                indexing != self.files_indexing || index_revision != self.files_index_revision;
            if index_changed {
                self.files_indexing = indexing;
                self.files_index_revision = index_revision;
            }
            let search_revision = index.search_revision();
            let search_changed = search_revision != self.files_search_seen_revision;
            if search_changed {
                self.files_search_seen_revision = search_revision;
            }
            if self.files_open {
                if index_changed {
                    self.refresh_files_rows();
                    changed = true;
                } else if search_changed {
                    let query = self.query.trim().to_string();
                    let limit = self.core.settings.files_max_results;
                    if !query.is_empty()
                        && let Some(output) =
                            self.matching_search_output(&index, &query, limit)
                    {
                        self.apply_files_rows_from_output(output);
                        changed = true;
                    }
                }
                if indexing {
                    tx.wake_after(Duration::from_millis(200));
                }
                if index.is_searching() {
                    tx.wake_after(Duration::from_millis(16));
                }
            } else {
                let query = self.query.trim().to_string();
                let inline = self.core.settings.files_inline_in_root;
                if !query.is_empty()
                    && inline
                    && (index_changed || search_changed)
                {
                    self.refresh_results();
                    changed = true;
                }
                if inline && !query.is_empty() && index.is_searching() {
                    tx.wake_after(Duration::from_millis(16));
                }
            }
        }
        if self.clipboard_dirty {
            let wait = std::time::Duration::from_millis(90);
            let elapsed = self
                .clipboard_pending_since
                .map(|at| at.elapsed())
                .unwrap_or(wait);
            if elapsed < wait {
                tx.wake_after(wait - elapsed);
            } else {
                self.clipboard_dirty = false;
                self.clipboard_pending_since = None;
                self.capture_clipboard_now(tx);
                changed = true;
            }
        }
        if let Some(deadline) = self.window_animation_release_at {
            let now = Instant::now();
            if now >= deadline {
                self.window_animation_release_at = None;
                if let Some(window) = self
                    .palette_window
                    .as_ref()
                    .filter(|handle| !handle.is_closed())
                {
                    crate::platform::finish_launcher_window(window);
                }
                changed = true;
            } else {
                tx.wake_after(deadline - now);
            }
        }
        if self.window_position_save_pending {
            let wait = std::time::Duration::from_millis(WINDOW_POSITION_SAVE_DELAY_MS);
            let elapsed = self
                .window_position_pending_since
                .map(|at| at.elapsed())
                .unwrap_or(wait);
            if elapsed < wait {
                tx.wake_after(wait - elapsed);
            } else {
                self.window_position_save_pending = false;
                self.window_position_pending_since = None;
                self.core.save();
            }
        }
        if let Some(hwnd) = self.pending_paste.take() {
            eprintln!("mestlauch[paste]: queueing paste worker (hwnd={hwnd})");
            let spawned = std::thread::Builder::new()
                .name("mestlauch-paste".to_string())
                .spawn(move || {
                    let started = Instant::now();
                    crate::platform::restore_foreground_window();
                    match crate::platform::paste_to_window(hwnd) {
                        Ok(()) => eprintln!(
                            "mestlauch[paste]: worker finished successfully in {}ms",
                            started.elapsed().as_millis()
                        ),
                        Err(error) => eprintln!(
                            "mestlauch[paste]: worker failed after {}ms: {error}",
                            started.elapsed().as_millis()
                        ),
                    }
                });
            if let Err(error) = spawned {
                eprintln!("mestlauch[paste]: failed to start paste worker: {error}");
            }
            changed = true;
        }
        changed
    }

    pub(super) fn on_key_capture(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        input::palette_key_capture(self, event, tx)
    }

    pub(super) fn on_settings_key_capture(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        input::settings_key_capture(self, event, tx)
    }

    pub(super) fn on_clipboard_change(&mut self, tx: &mut Tx) {
        if crate::runtime::is_agent() || !self.core.settings.clipboard_enabled {
            return;
        }
        self.clipboard_dirty = true;
        self.clipboard_pending_since = Some(Instant::now());
        tx.wake_after(std::time::Duration::from_millis(90));
    }

    pub(super) fn on_focus_change(&mut self, focused: bool, tx: &mut Tx) {
        let is_settings = tx.window_key() == Some("settings");
        if !is_settings {
            let lost_focus = self.palette_focused && !focused;
            self.palette_focused = focused;
            if focused && !self.visible {
                self.visible = true;
            }
            if lost_focus && self.visible {
                self.hide(tx);
            }
        }
    }

    pub(super) fn on_close_request(&mut self, tx: &mut Tx) -> rune::CloseResponse {
        if tx.window_key() == Some("settings") {
            self.on_settings_closed(tx);
            return rune::CloseResponse::Close;
        }
        self.hide(tx);
        rune::CloseResponse::Defer
    }
}

pub(super) fn format_opacity_percent(opacity: f32) -> String {
    let percent = (opacity.clamp(0.0, 1.0) * 100.0).round() as i32;
    percent.to_string()
}

pub(super) fn apply_appearance_values(settings: &crate::core::settings::Settings) {
    ui::set_ui_scale(settings.ui_scale);
}

pub(super) fn window_backdrop_for_settings(
    settings: &crate::core::settings::Settings,
) -> rune::WindowBackdrop {
    if settings.window_blur_sigma <= 0.0 {
        return rune::WindowBackdrop::None;
    }
    if cfg!(windows) {
        rune::WindowBackdrop::Acrylic
    } else {
        // Linux uses per-element `El::system_material` so the Wayland blur
        // region follows the root's rounded corners instead of the full
        // square window surface.
        rune::WindowBackdrop::None
    }
}

pub(super) fn kit_for_settings(settings: &crate::core::settings::Settings) -> Kit {
    let scale = (settings.font_size / 16.0) * settings.ui_scale;
    let mut kit = rune_theme_opencode::kit(true).with_text_scale(scale);
    kit.motion = kit
        .motion
        .hover_motion(
            Curve::tween(0.12, Easing::EASE_OUT),
            Curve::tween(0.10, Easing::EASE_OUT),
        )
        .press_motion(
            Curve::tween(0.08, Easing::EASE_OUT),
            Curve::tween(0.16, Easing::EASE_OUT),
        );
    let family_name = settings.font_family.trim();
    let family = if family_name.is_empty() {
        rune::tok::Family::Sans
    } else {
        rune::tok::Family::intern(family_name)
    };
    let delta = settings.font_weight as f32 - 400.0;
    let adjust = |style: rune::TextStyle| rune::TextStyle {
        weight: (style.weight + delta).clamp(100.0, 900.0),
        family,
        ..style
    };
    kit.ty.ui = adjust(kit.ty.ui);
    kit.ty.ui_medium = adjust(kit.ty.ui_medium);
    kit.ty.ui_compact = adjust(kit.ty.ui_compact);
    kit.ty.small = adjust(kit.ty.small);
    kit.ty.small_medium = adjust(kit.ty.small_medium);
    kit.ty.body = adjust(kit.ty.body);
    kit.ty.body_medium = adjust(kit.ty.body_medium);
    kit.ty.text_small = adjust(kit.ty.text_small);
    kit.ty.text_small_medium = adjust(kit.ty.text_small_medium);
    kit.ty.text_xsmall = adjust(kit.ty.text_xsmall);
    kit.ty.text_xsmall_medium = adjust(kit.ty.text_xsmall_medium);
    kit
}

fn suggestion_priority(kind: EntryKind) -> u8 {
    match kind {
        EntryKind::Application => 0,
        EntryKind::Command => 1,
        EntryKind::SystemAction => 2,
        EntryKind::File => 3,
        EntryKind::QueryResult => 4,
        EntryKind::Calculator => 5,
    }
}

pub(super) fn decode_png_to_pixels(bytes: &[u8]) -> Option<Pixels> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(Pixels::from_rgba(w, h, rgba.into_raw()))
}

/// Decode a clipboard preview at display resolution instead of retaining full-size pixels.
/// The preview panel is about 420×260 logical pixels; 2× leaves room for HiDPI displays.
pub(super) fn decode_png_to_preview_pixels(bytes: &[u8]) -> Option<Pixels> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
    let rgba = image.thumbnail(840, 520).to_rgba8();
    let (w, h) = rgba.dimensions();
    Some(Pixels::from_rgba(w, h, rgba.into_raw()))
}

fn empty_pixels() -> Pixels {
    Pixels::from_rgba(1, 1, vec![0, 0, 0, 0])
}
pub fn palette_view(s: &PaletteView, cx: &mut rune::Cx<PaletteView>) -> rune::El {
    render::palette_view(s, cx)
}

pub(super) fn saved_window_origin(
    settings: &crate::core::settings::Settings,
) -> Option<(i32, i32)> {
    let [x, y] = settings.window_position?;
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    Some((x.round() as i32, y.round() as i32))
}

pub(super) fn saved_window_placement(
    settings: &crate::core::settings::Settings,
) -> Option<rune::WindowPlacement> {
    let position = saved_window_origin(settings)?;
    Some(rune::WindowPlacement {
        position,
        scale: 1.0,
        ..Default::default()
    })
}

pub fn open_palette() {
    let agent = crate::runtime::is_agent();
    if agent {
        eprintln!(
            "mestlauch[agent]: profile {} (hotkeys, tray, clipboard capture, focus and platform effects disabled)",
            crate::runtime::profile_label()
        );
    }
    #[cfg(target_os = "linux")]
    if !agent && !rune::is_headless() && !cfg!(test) {
        if let Err(error) = crate::platform::ensure_desktop_entry() {
            eprintln!("mestlauch: failed to install desktop entry: {error}");
        }
        crate::platform::cleanup_legacy_shortcuts();
    }
    let settings = crate::storage::load_settings();
    let backdrop = window_backdrop_for_settings(&settings);
    let window_opacity = settings.window_opacity;
    let saved_origin = saved_window_origin(&settings);
    let saved_placement = saved_window_placement(&settings);
    apply_appearance_values(&settings);
    let width = ui::sp(settings.window_width);
    let compact_height = ui::sp(HEADER_HEIGHT);
    let expanded_height = ui::sp(settings.window_height);
    let height = if settings.compact_empty_state {
        compact_height
    } else {
        expanded_height
    };
    let (outer_width, outer_height) = ui::window_outer_size(width, height);
    let (_, expanded_outer_height) = ui::window_outer_size(width, expanded_height);
    let spec = rune::AppSpec {
        poll: Some(PaletteView::poll),
        ..rune::AppSpec::without_init("Mestlauch", (outer_width, outer_height), palette_view)
    };
    let app = rune::App::new(spec);
    let handle = app.handle();
    let state = PaletteView::new(handle.clone());
    let options = rune::WindowOptions::default()
        .visible(!agent)
        .borderless(true)
        .transparent(true)
        .resizable(false)
        .min_size((0.0, 0.0))
        .windows(|options| options.tool_window(true).undecorated_shadow(true))
        .linux(|options| options.skip_taskbar(true));
    let app = app
        .init(move || state)
        .keep_running()
        .window_options(options)
        .window_backdrop(backdrop)
        .color_scheme(rune::ColorScheme::Dark)
        .on_key_capture(PaletteView::on_key_capture)
        .on_focus(PaletteView::on_focus_change)
        .on_placement(PaletteView::on_placement)
        .on_close_request(PaletteView::on_close_request)
        .on_window(move |window| {
            // On Wayland the native window is recreated on every show, so re-read the persisted
            // position instead of using the position captured when the app first launched.
            let current_origin = saved_window_origin(&crate::storage::load_settings());
            crate::platform::prepare_launcher_window(
                window,
                outer_width,
                outer_height,
                expanded_outer_height,
                current_origin.or(saved_origin),
            );
        });
    let app = match saved_placement {
        Some(placement) => app.window_placement(placement),
        None => app,
    };
    let app = if agent || rune::is_headless() {
        app
    } else {
        app.on_clipboard_change(PaletteView::on_clipboard_change)
    };
    let ready_handle = handle.clone();
    let app = app.on_ready(move |window_handle| {
        let handle = ready_handle.clone();
        let wh = window_handle.clone();
        window_handle.set_window_backdrop(backdrop);
        if !cfg!(target_os = "macos") {
            window_handle.set_opacity(window_opacity, None);
        }
        #[cfg(target_os = "linux")]
        crate::platform::move_launcher_to_current_desktop_on_ready(window_handle);
        handle.update(move |s, tx| {
            if s.palette_window.is_none() {
                s.palette_window = Some(wh);
            }
            s.window_animation_release_at =
                Some(Instant::now() + std::time::Duration::from_millis(120));
            tx.wake_after(std::time::Duration::from_millis(120));
            if !crate::runtime::is_agent() {
                s.on_ready_services(tx);
            }
        });
    });
    if let Err(error) = rune::set_app_icon(include_bytes!("../../assets/icon.png").to_vec()) {
        eprintln!("mestlauch: failed to set application icon: {error}");
    }
    let _ = rune::set_app_id("mestlauch");
    app.run();
}
