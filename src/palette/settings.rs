use gpui_kit::*;

use crate::app::now_secs;
use crate::core::settings::{BackgroundMaterial, DecimalSeparator};
use crate::core::{ActionCommand, EntryKind, SettingsTab};
use crate::platform;
use crate::ui::{
    set_background_opacity as set_global_background_opacity, set_ui_scale,
    sync_component_window_theme, sp, HEADER_HEIGHT,
};

use super::settings_window::SettingsView;
use super::PaletteView;

impl PaletteView {
    pub(super) fn move_settings_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.settings_entries.is_empty() {
            return;
        }
        let next = (self.settings_selected as isize + delta)
            .clamp(0, self.settings_entries.len() as isize - 1) as usize;
        if next != self.settings_selected {
            self.settings_selected = next;
            self.settings_scroll_handle.scroll_to_item(next);
            cx.notify();
        }
    }

    pub(super) fn confirm_settings_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.settings_entries.get(self.settings_selected).cloned() else {
            return;
        };
        let action = ActionCommand::OpenEntry(entry.id.clone());
        let now = now_secs();
        let effects = self.core.execute(&action, "", now);
        self.apply_effects(effects, window, cx);
    }

    pub(super) fn set_kind_enabled(&mut self, kind: EntryKind, enabled: bool, cx: &mut Context<Self>) {
        if enabled {
            self.core.settings.disabled_kinds.remove(&kind);
        } else {
            self.core.settings.disabled_kinds.insert(kind);
        }
        self.core.save();
        self.reload_hotkeys(cx);
        self.refresh_results();
        self.refresh_settings_entries();
        cx.notify();
    }

    pub(super) fn set_ui_scale(&mut self, scale: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.core.settings.ui_scale = scale.clamp(0.7, 1.5);
        self.core.save();
        self.apply_appearance(window, cx);
    }

    pub(super) fn set_font_size(&mut self, size: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.core.settings.font_size = size.clamp(10.0, 24.0);
        self.core.save();
        self.apply_appearance(window, cx);
    }

    pub(super) fn set_font_weight(&mut self, weight: u16, window: &mut Window, cx: &mut Context<Self>) {
        self.core.settings.font_weight = weight.clamp(100, 900);
        self.core.save();
        self.apply_appearance(window, cx);
    }

    pub(super) fn set_font_family(&mut self, family: String, window: &mut Window, cx: &mut Context<Self>) {
        let family = if family.trim().is_empty() {
            if cfg!(windows) {
                "Segoe UI".to_string()
            } else {
                "Noto Sans".to_string()
            }
        } else {
            family.trim().to_string()
        };
        self.core.settings.font_family = family.clone();
        self.core.save();
        self.font_family_input
            .update(cx, |state, cx| state.set_value(family, window, cx));
        self.apply_appearance(window, cx);
    }

    pub(super) fn set_background_material(
        &mut self,
        material: BackgroundMaterial,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.background_material = material;
        self.core.save();
        self.apply_appearance(window, cx);
    }

    pub(super) fn set_calculator_decimal_separator(
        &mut self,
        separator: DecimalSeparator,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.calculator_decimal_separator = separator;
        self.core.save();
        self.refresh_results();
        cx.notify();
    }

    pub(super) fn set_background_opacity(
        &mut self,
        opacity: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.background_opacity = opacity.clamp(0.3, 1.0);
        self.core.save();
        self.apply_appearance(window, cx);
    }

    pub(super) fn set_window_width(
        &mut self,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.window_width = width.clamp(480.0, 1600.0);
        self.core.save();
        self.apply_appearance(window, cx);
    }

    pub(super) fn set_window_height(
        &mut self,
        height: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.window_height = height.clamp(240.0, 1200.0);
        self.core.save();
        self.apply_appearance(window, cx);
    }

    pub(super) fn set_compact_empty_state(
        &mut self,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.core.settings.compact_empty_state = enabled;
        self.core.save();
        self.sync_compact_layout(window, cx);
        cx.notify();
    }

    pub(super) fn apply_appearance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = &self.core.settings;
        set_ui_scale(settings.ui_scale);
        sync_component_window_theme(cx);
        let opacity = if settings.background_material == BackgroundMaterial::None {
            1.0
        } else {
            settings.background_opacity
        };
        set_global_background_opacity(opacity);
        let rem = settings.font_size * settings.ui_scale;
        let material = settings.background_material;
        let palette_width = settings.window_width;
        let palette_height = if self.compact_empty_state() {
            HEADER_HEIGHT
        } else {
            settings.window_height
        };
        let background = platform::window_background(material);
        let apply = |window: &mut Window, resize_palette: bool| {
            window.set_rem_size(px(rem));
            window.set_background_appearance(background);
            if let Some(hwnd) = platform::window_hwnd(window) {
                platform::apply_window_effects(hwnd, material);
            }
            if resize_palette {
                window.resize(super::palette_outer_size(
                    palette_width,
                    palette_height,
                    window,
                ));
            }
        };
        let current = window.window_handle();
        apply(window, current == self.window_handle);
        if self.window_handle != current {
            let _ = self
                .window_handle
                .update(cx, |_, window, _| apply(window, true));
        }
        if let Some(handle) = self.settings_window {
            if handle != current {
                let _ = handle.update(cx, |_, window, _| apply(window, false));
            }
        }
        cx.notify();
    }

    pub(super) fn focus_settings(&self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.settings_tab,
            SettingsTab::Shortcuts | SettingsTab::Applications
        ) {
            self.settings_search_input
                .update(cx, |state, cx| state.focus(window, cx));
        } else if let Some(handle) = &self.settings_focus_handle {
            window.focus(handle, cx);
        } else {
            window.focus(&self.focus_handle, cx);
        }
    }

    pub(super) fn focus_after_modal(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings_window == Some(window.window_handle()) {
            self.focus_settings(window, cx);
        } else {
            self.focus_search(window, cx);
        }
    }

    pub(super) fn open_settings_window(
        &mut self,
        tab: SettingsTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_tab = tab;
        self.settings_query.clear();
        self.settings_search_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.settings_selected = 0;
        self.refresh_settings_entries();
        if self.visible {
            self.hide(window, cx);
        }
        if let Some(handle) = self.settings_window {
            if handle == window.window_handle() {
                self.focus_settings(window, cx);
                cx.notify();
                return;
            }
            let focus_input = self.settings_search_input.clone();
            let focus_handle = self.settings_focus_handle.clone();
            let tab = self.settings_tab;
            let result = handle.update(cx, |_, window, cx| {
                window.activate_window();
                if matches!(tab, SettingsTab::Shortcuts | SettingsTab::Applications) {
                    focus_input.update(cx, |state, cx| state.focus(window, cx));
                } else if let Some(handle) = focus_handle {
                    window.focus(&handle, cx);
                }
            });
            if result.is_ok() {
                cx.notify();
                return;
            }
            self.settings_window = None;
        }
        let palette = cx.entity();
        let settings = &self.core.settings;
        let width = sp(900.0);
        let height = sp(680.0);
        let (x, y) = cx
            .primary_display()
            .map(|display| {
                let bounds = display.visible_bounds();
                let x = bounds.origin.x + (bounds.size.width - width) / 2.0;
                let y = bounds.origin.y + (bounds.size.height - height) / 2.0;
                (x, y)
            })
            .unwrap_or((sp(100.0), sp(100.0)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(x, y),
                size: size(width, height),
            })),
            titlebar: Some(TitlebarOptions {
                title: Some("Mestlauch Settings".into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            window_background: platform::window_background(settings.background_material),
            app_id: Some("mestlauch".to_string()),
            is_resizable: true,
            is_minimizable: true,
            focus: true,
            show: true,
            window_min_size: Some(size(sp(720.0), sp(520.0))),
            window_decorations: Some(WindowDecorations::Client),
            ..Default::default()
        };
        let task = open_window(options, cx, move |window, cx| {
            cx.new(|cx| SettingsView::new(palette, window, cx))
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok((handle, _)) => {
                let _ = this.update(cx, |view, cx| {
                    view.settings_window = Some(handle);
                    cx.notify();
                });
            }
            Err(error) => eprintln!("mestlauch: failed to open settings window: {error}"),
        })
        .detach();
    }

    pub(super) fn set_settings_tab(
        &mut self,
        tab: SettingsTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_tab = tab;
        self.settings_query.clear();
        self.settings_search_input
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.settings_selected = 0;
        self.refresh_settings_entries();
        self.focus_settings(window, cx);
        cx.notify();
    }
}
