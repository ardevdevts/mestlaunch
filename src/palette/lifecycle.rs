use std::time::{Duration, Instant};

use rune::{Tray, TrayError, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx};

use crate::app::Effect;
use crate::core::{CommandView, SettingsTab};
use crate::platform;

use super::PaletteView;

#[derive(Clone, Debug)]
pub(super) enum TrayAction {
    Toggle { token: Option<String> },
    Clipboard { token: Option<String> },
    Emoji { token: Option<String> },
    Settings,
    Quit,
}

impl PaletteView {
    pub(super) fn start_tray(&mut self) {
        if self._tray.is_some() {
            return;
        }
        let icon = match TrayIcon::from_png(include_bytes!("../../assets/icon.png")) {
            Ok(icon) => icon,
            Err(error) => {
                eprintln!("mestlauch: system tray icon unavailable: {error}");
                return;
            }
        };
        let spec = TraySpec::new("mestlauch", "Mestlauch", icon)
            .tooltip("Mestlauch")
            .menu(vec![
                TrayItem::Action {
                    id: "toggle".into(),
                    label: "Open Mestlauch".into(),
                    enabled: true,
                },
                TrayItem::Action {
                    id: "clipboard".into(),
                    label: "Clipboard History".into(),
                    enabled: true,
                },
                TrayItem::Action {
                    id: "emoji".into(),
                    label: "Emoji Picker".into(),
                    enabled: true,
                },
                TrayItem::Action {
                    id: "settings".into(),
                    label: "Settings".into(),
                    enabled: true,
                },
                TrayItem::Separator,
                TrayItem::Action {
                    id: "quit".into(),
                    label: "Quit Mestlauch".into(),
                    enabled: true,
                },
            ]);
        let handle = self.app_handle.clone();
        match Tray::new(spec, move |event| {
            let action = match event {
                TrayEvent::Activate { token } => Some(TrayAction::Toggle { token }),
                TrayEvent::Menu(id) => match id.as_str() {
                    "toggle" => {
                        let token = Tray::take_activation_token();
                        Some(TrayAction::Toggle { token })
                    }
                    "clipboard" => {
                        let token = Tray::take_activation_token();
                        Some(TrayAction::Clipboard { token })
                    }
                    "emoji" => {
                        let token = Tray::take_activation_token();
                        Some(TrayAction::Emoji { token })
                    }
                    "settings" => Some(TrayAction::Settings),
                    "quit" => Some(TrayAction::Quit),
                    _ => None,
                },
                _ => None,
            };
            if let Some(action) = action {
                let handle = handle.clone();
                handle.update(move |view, tx| view.on_tray_action(action.clone(), tx));
            }
        }) {
            Ok(tray) => self._tray = Some(tray),
            Err(TrayError::Unsupported) => {}
            Err(error) => eprintln!("mestlauch: system tray unavailable: {error}"),
        }
    }

    pub(super) fn on_tray_action(&mut self, action: TrayAction, tx: &mut Tx) {
        match action {
            TrayAction::Toggle { token } => {
                if self.visible && self.palette_focused {
                    self.hide(tx);
                } else {
                    self.prepare_window_show();
                    let foreground = platform::foreground_window();
                    if platform::foreground_app_name().is_some() {
                        self.previous_foreground = foreground;
                    }
                    if let Some(token) = token {
                        self.app_handle.activate(token);
                    } else {
                        self.app_handle.open();
                    }
                    self.show_state(tx);
                }
            }
            TrayAction::Clipboard { token } => {
                self.prepare_window_show();
                let foreground = platform::foreground_window();
                if platform::foreground_app_name().is_some() {
                    self.previous_foreground = foreground;
                }
                if let Some(token) = token {
                    self.app_handle.activate(token);
                } else {
                    self.app_handle.open();
                }
                self.open_clipboard_view(tx);
            }
            TrayAction::Emoji { token } => {
                self.prepare_window_show();
                let foreground = platform::foreground_window();
                if platform::foreground_app_name().is_some() {
                    self.previous_foreground = foreground;
                }
                if let Some(token) = token {
                    self.app_handle.activate(token);
                } else {
                    self.app_handle.open();
                }
                self.open_emoji_view(tx);
            }
            TrayAction::Settings => {
                self.open_settings_window(SettingsTab::General, tx);
            }
            TrayAction::Quit => {
                self.flush_window_position_save();
                self._tray = None;
                tx.quit();
            }
        }
    }

    pub(super) fn prepare_window_show(&self) {
        if let Some(window) = self
            .palette_window
            .as_ref()
            .filter(|window| !window.is_closed())
        {
            platform::move_launcher_to_current_desktop(window);
        }
        if !self.visible {
            platform::remember_foreground_window();
        }
    }

    pub(super) fn show(&mut self, tx: &mut Tx) {
        let foreground = platform::foreground_window();
        if platform::foreground_app_name().is_some() {
            self.previous_foreground = foreground;
        }
        self.prepare_window_show();
        self.app_handle.open();
        self.show_state(tx);
    }

    fn show_state(&mut self, tx: &mut Tx) {
        self.visible = true;
        self.action_panel = None;
        self.modal = None;
        self.clipboard_open = false;
        self.release_clipboard_preview();
        self.emoji_open = false;
        self.emoji_filter_open = false;
        self.emoji_skin_open = false;
        self.files_open = false;
        self.clipboard_filter_open = false;
        self.open_select = None;
        self.query.clear();
        self.search_input.replace_text("");
        if let Some(index) = self.core.files_index() {
            index.cancel_search();
        }
        self.selected = 0;
        self.refresh_results();
        self.snap_compact_layout(tx);
        tx.set_title("Mestlauch");
        tx.focus("search-input", false);
    }

    pub(super) fn hide(&mut self, tx: &mut Tx) {
        self.flush_window_position_save();
        self.release_clipboard_preview();
        self.visible = false;
        self.palette_focused = false;
        self.compact_motion = None;
        self.window_animation_release_at = None;
        if let Some(window) = self
            .palette_window
            .as_ref()
            .filter(|handle| !handle.is_closed())
        {
            crate::platform::prepare_launcher_window_hide(window);
        }
        self.app_handle.hide();
        self.action_panel = None;
        self.modal = None;
        self.emoji_open = false;
        self.emoji_filter_open = false;
        self.emoji_skin_open = false;
        self.clipboard_filter_open = false;
        self.open_select = None;
        if let Some(index) = self.core.files_index() {
            index.cancel_search();
        }
        let _ = tx;
    }

    pub(super) fn apply_effects(&mut self, effects: Vec<Effect>, tx: &mut Tx) {
        for effect in effects {
            match effect {
                Effect::OpenView(view) => match view {
                    CommandView::Settings(tab) => self.open_settings_window(tab, tx),
                    CommandView::Clipboard => self.open_clipboard_view(tx),
                    CommandView::Files => self.open_files_view(tx),
                    CommandView::Emoji => self.open_emoji_view(tx),
                },
                Effect::ClosePalette => {
                    if tx.window_key() == Some("settings") {
                        tx.close_window();
                    } else {
                        self.hide(tx);
                    }
                    return;
                }
                Effect::Quit => {
                    self.flush_window_position_save();
                    self._tray = None;
                    tx.quit();
                    return;
                }
                Effect::Toast(message) => self.show_toast(message, tx),
                Effect::RefreshHotkeys => self.reload_hotkeys(tx),
                Effect::RefreshEntries => {
                    self.refresh_results();
                    self.refresh_settings_entries();
                    if self.files_open {
                        self.refresh_files_rows();
                    }
                }
                Effect::RefreshClipboard => {
                    self.refresh_clipboard_items();
                }
                Effect::RefreshEmoji => {
                    if self.emoji_open {
                        self.refresh_emoji_items_preserving_selection();
                    }
                }
                Effect::PasteIntoPrevious => {
                    let previous = self.previous_foreground;
                    eprintln!(
                        "mestlauch[paste]: PasteIntoPrevious requested previous_hwnd={previous:?}"
                    );
                    self.pending_paste = Some(previous.unwrap_or(0));
                    self.hide(tx);
                    tx.wake_after(Duration::from_millis(80));
                    return;
                }
                Effect::SetQuery(value) => {
                    self.set_search_query(value, tx);
                }
                Effect::OpenCalculatorHistory => {
                    self.open_calculator_history(tx);
                }
                Effect::FileRenamed { .. } | Effect::FileRecycled(_) | Effect::FileDuplicated(_) => {
                    self.apply_file_mutation_effect(effect, tx);
                }
            }
        }
    }

    pub(super) fn show_toast(&mut self, message: String, tx: &mut Tx) {
        self.toast = Some((message, Instant::now()));
        tx.wake_after(Duration::from_secs(2));
    }

    pub(super) fn on_settings_closed(&mut self, _tx: &mut Tx) {
        self.settings_window = None;
        self.modal = None;
        self.open_select = None;
        self.settings_pending_focus = None;
    }
}
