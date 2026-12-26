use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::app::Effect;
use crate::core::{CommandView, SettingsTab};
use crate::platform;

use super::PaletteView;

impl PaletteView {
    pub(super) fn on_tray_event(
        &mut self,
        event: platform::TrayEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tray_foreground =
            platform::take_tray_foreground().filter(|hwnd| Some(*hwnd) != self.hwnd);
        match event {
            platform::TrayEvent::Toggle => {
                if self.visible && window.is_window_active() {
                    self.hide(window, cx);
                } else {
                    if tray_foreground.is_some() {
                        self.previous_foreground = tray_foreground;
                    }
                    self.show(window, cx);
                }
            }
            platform::TrayEvent::Clipboard => {
                if tray_foreground.is_some() {
                    self.previous_foreground = tray_foreground;
                }
                self.open_clipboard_view(window, cx);
            }
            platform::TrayEvent::Settings => {
                self.open_settings_window(SettingsTab::General, window, cx);
            }
            platform::TrayEvent::Quit => {
                self.tray = None;
                cx.quit();
            }
        }
    }

    pub(super) fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        eprintln!("DBG show hwnd={:?}", self.hwnd);
        let foreground = platform::foreground_window();
        if !platform::is_tray_foreground(foreground) {
            self.previous_foreground = foreground;
        }
        if let Some(hwnd) = self.hwnd {
            platform::show_window(hwnd);
        }
        if !crate::runtime::is_agent() {
            window.activate_window();
        }
        self.visible = true;
        self.has_been_active = true;
        self.action_panel = None;
        self.modal = None;
        self.clipboard_open = false;
        self.clipboard_filter_open = false;
        self.query.clear();
        self.search_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.set_placeholder("Search for apps and commands...", window, cx);
        });
        window.set_window_title("Mestlauch");
        self.selected = 0;
        self.refresh_results();
        self.focus_search(window, cx);
        cx.notify();
    }

    pub(super) fn hide(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        eprintln!("DBG hide");
        self.visible = false;
        if let Some(hwnd) = self.hwnd {
            platform::hide_window(hwnd);
        }
        self.action_panel = None;
        self.modal = None;
        self.clipboard_filter_open = false;
        cx.notify();
    }

    pub(super) fn apply_effects(
        &mut self,
        effects: Vec<Effect>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for effect in effects {
            match effect {
                Effect::OpenView(view) => match view {
                    CommandView::Settings(tab) => self.open_settings_window(tab, window, cx),
                    CommandView::Clipboard => self.open_clipboard_view(window, cx),
                },
                Effect::ClosePalette => {
                    if self.settings_window == Some(window.window_handle()) {
                        window.remove_window();
                    } else {
                        self.hide(window, cx);
                    }
                    return;
                }
                Effect::Quit => {
                    self.tray = None;
                    cx.quit();
                    return;
                }
                Effect::Toast(message) => self.show_toast(message, window, cx),
                Effect::RefreshHotkeys => self.reload_hotkeys(cx),
                Effect::RefreshEntries => {
                    self.refresh_results();
                    self.refresh_settings_entries();
                    cx.notify();
                }
                Effect::RefreshClipboard => {
                    self.refresh_clipboard_items();
                    cx.notify();
                }
                Effect::PasteIntoPrevious => {
                    let previous = self.previous_foreground;
                    self.hide(window, cx);
                    if let Err(error) = platform::paste_to_window(previous.unwrap_or(0)) {
                        eprintln!("mestlauch: failed to paste: {error}");
                    }
                    return;
                }
                Effect::SetQuery(value) => {
                    self.set_search_query(value, window, cx);
                }
                Effect::OpenCalculatorHistory => {
                    self.open_calculator_history(window, cx);
                }
            }
        }
    }

    pub(super) fn show_toast(&mut self, message: String, window: &mut Window, cx: &mut Context<Self>) {
        self.toast = Some((message, Instant::now()));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = this.update_in(cx, |view, _, cx| {
                if view
                    .toast
                    .as_ref()
                    .map(|(_, at)| at.elapsed() >= Duration::from_millis(1800))
                    .unwrap_or(false)
                {
                    view.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}
