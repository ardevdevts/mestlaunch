use rune::{SharedWindowSpec, Tx, WindowOptions};

use crate::app::now_secs;
use crate::core::settings::DecimalSeparator;
use crate::core::{ActionCommand, EntryKind, SettingsTab};
use crate::ui::{self, HEADER_HEIGHT};

use super::{apply_appearance_values, kit_for_settings, window_backdrop_for_settings, PaletteView};

impl PaletteView {
    pub(super) fn move_settings_selection(&mut self, delta: isize, tx: &mut Tx) {
        if self.settings_entries.is_empty() {
            return;
        }
        let next = (self.settings_selected as isize + delta)
            .clamp(0, self.settings_entries.len() as isize - 1) as usize;
        if next != self.settings_selected {
            self.settings_selected = next;
            if self.settings_tab == SettingsTab::Applications {
                tx.scroll_into_view(format!("app-settings-row-{next}"));
            } else {
                tx.scroll_into_view(format!("settings-entry-{next}"));
            }
        }
    }

    pub(super) fn confirm_settings_selection(&mut self, tx: &mut Tx) {
        let Some(entry) = self.settings_entries.get(self.settings_selected).cloned() else {
            return;
        };
        let action = ActionCommand::OpenEntry(entry.id.clone());
        let now = now_secs();
        let effects = self.core.execute(&action, "", now);
        self.apply_effects(effects, tx);
    }

    pub(super) fn set_kind_enabled(&mut self, kind: EntryKind, enabled: bool, tx: &mut Tx) {
        if enabled {
            self.core.settings.disabled_kinds.remove(&kind);
        } else {
            self.core.settings.disabled_kinds.insert(kind);
        }
        self.core.save();
        self.reload_hotkeys(tx);
        self.refresh_results();
        self.refresh_settings_entries();
    }

    pub(super) fn set_ui_scale(&mut self, scale: f32, tx: &mut Tx) {
        self.core.settings.ui_scale = scale.clamp(0.7, 1.5);
        self.core.save();
        self.apply_appearance(tx);
    }

    pub(super) fn set_font_size(&mut self, size: f32, tx: &mut Tx) {
        self.core.settings.font_size = size.clamp(10.0, 24.0);
        self.core.save();
        self.apply_appearance(tx);
    }

    pub(super) fn set_font_weight(&mut self, weight: u16, tx: &mut Tx) {
        self.core.settings.font_weight = weight.clamp(100, 900);
        self.core.save();
        self.apply_appearance(tx);
    }

    pub(super) fn set_font_family(&mut self, family: String, tx: &mut Tx) {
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
        self.font_family_input.replace_text(family);
        self.apply_appearance(tx);
    }

    pub(super) fn set_calculator_decimal_separator(
        &mut self,
        separator: DecimalSeparator,
        _tx: &mut Tx,
    ) {
        self.core.settings.calculator_decimal_separator = separator;
        self.core.save();
        self.refresh_results();
    }

    pub(super) fn set_window_blur_sigma(&mut self, sigma: f32, tx: &mut Tx) {
        self.core.settings.window_blur_sigma = if sigma.is_finite() {
            sigma.clamp(0.0, 64.0)
        } else {
            0.0
        };
        self.core.save();
        self.apply_appearance(tx);
    }

    pub(super) fn set_window_opacity(&mut self, opacity: f32, tx: &mut Tx) {
        self.core.settings.window_opacity = if opacity.is_finite() {
            opacity.clamp(0.3, 1.0)
        } else {
            1.0
        };
        self.core.save();
        self.apply_appearance(tx);
    }

    pub(super) fn set_window_width(&mut self, width: f32, tx: &mut Tx) {
        self.core.settings.window_width = width.clamp(480.0, 1600.0);
        self.core.save();
        self.apply_appearance(tx);
    }

    pub(super) fn set_window_height(&mut self, height: f32, tx: &mut Tx) {
        self.core.settings.window_height = height.clamp(240.0, 1200.0);
        self.core.save();
        self.apply_appearance(tx);
    }

    pub(super) fn set_compact_empty_state(&mut self, enabled: bool, tx: &mut Tx) {
        self.core.settings.compact_empty_state = enabled;
        self.core.save();
        self.sync_compact_layout(tx);
    }

    pub(super) fn apply_appearance(&mut self, tx: &mut Tx) {
        apply_appearance_values(&self.core.settings);
        self.kit = kit_for_settings(&self.core.settings);
        let palette_width = ui::sp(self.core.settings.window_width);
        let palette_height = ui::sp(if self.compact_empty_state() {
            HEADER_HEIGHT
        } else {
            self.core.settings.window_height
        });
        let (palette_width, palette_height) = ui::window_outer_size(palette_width, palette_height);
        let backdrop = window_backdrop_for_settings(&self.core.settings);
        let window_opacity = self.core.settings.window_opacity;
        let current_is_settings = tx.window_key() == Some("settings");
        tx.set_window_backdrop(backdrop);
        if !cfg!(target_os = "macos") {
            tx.set_window_opacity(window_opacity);
        }
        if current_is_settings {
            if let Some(palette) = self.palette_window.clone() {
                if !palette.is_closed() {
                    self.app_handle.update_window(&palette, move |_s, tx| {
                        tx.set_window_backdrop(backdrop);
                        if !cfg!(target_os = "macos") {
                            tx.set_window_opacity(window_opacity);
                        }
                        tx.set_resize_anchor(rune::ResizeAnchor::TopLeft);
                        tx.resize_window_instant((palette_width, palette_height));
                    });
                }
            }
        } else {
            tx.set_resize_anchor(rune::ResizeAnchor::TopLeft);
            tx.resize_window_instant((palette_width, palette_height));
            if let Some(settings) = self.settings_window.clone() {
                if !settings.is_closed() {
                    self.app_handle.update_window(&settings, move |_s, tx| {
                        tx.set_window_backdrop(backdrop);
                        if !cfg!(target_os = "macos") {
                            tx.set_window_opacity(window_opacity);
                        }
                    });
                }
            }
        }
    }

    pub(super) fn focus_settings(&self, tx: &mut Tx) {
        if tx.window_key() != Some("settings") {
            return;
        }
        if matches!(
            self.settings_tab,
            SettingsTab::Shortcuts | SettingsTab::Applications
        ) {
            tx.focus("settings-search-input", false);
        } else {
            tx.blur();
        }
    }

    pub(super) fn focus_after_modal(&self, tx: &mut Tx) {
        if tx.window_key() == Some("settings") {
            self.focus_settings(tx);
        } else {
            tx.focus("search-input", false);
        }
    }

    pub(super) fn open_settings_window(&mut self, tab: SettingsTab, tx: &mut Tx) {
        self.settings_tab = tab;
        self.settings_query.clear();
        self.settings_search_input.replace_text("");
        self.settings_selected = 0;
        self.open_select = None;
        self.refresh_settings_entries();
        if self.visible {
            self.hide(tx);
        }
        self.settings_pending_focus = if matches!(
            tab,
            SettingsTab::Shortcuts | SettingsTab::Applications
        ) {
            Some("settings-search-input")
        } else {
            None
        };
        if let Some(handle) = self.settings_window.clone() {
            if !handle.is_closed() {
                tx.focus_window("settings");
                return;
            }
            self.settings_window = None;
        }
        let backdrop = window_backdrop_for_settings(&self.core.settings);
        let window_opacity = self.core.settings.window_opacity;
        let settings_size = ui::window_outer_size(ui::sp(900.0), ui::sp(680.0));
        let min_size = ui::window_outer_size(ui::sp(720.0), ui::sp(520.0));
        let spec = SharedWindowSpec::new(
            "settings",
            "Mestlauch Settings",
            settings_size,
            super::render::settings_view,
        )
        .min_size(min_size)
        .options(
            WindowOptions::default()
                .borderless(true)
                .resizable(true)
                .transparent(true)
                .min_size(min_size)
                .windows(|options| options.undecorated_shadow(true)),
        )
        .window_backdrop(backdrop)
        .color_scheme(rune::ColorScheme::Dark)
        .on_key_capture(PaletteView::on_settings_key_capture)
        .on_close(PaletteView::on_settings_closed)
        .poll(PaletteView::poll);
        let handle = tx.open_shared_window(spec);
        handle.set_window_backdrop(backdrop);
        if !cfg!(target_os = "macos") {
            handle.set_opacity(window_opacity, None);
        }
        self.settings_window = Some(handle);
    }

    pub(super) fn set_settings_tab(&mut self, tab: SettingsTab, tx: &mut Tx) {
        self.settings_tab = tab;
        self.settings_query.clear();
        self.settings_search_input.replace_text("");
        self.settings_selected = 0;
        self.open_select = None;
        self.refresh_settings_entries();
        self.focus_settings(tx);
    }
}
