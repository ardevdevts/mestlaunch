use rune::{Color, Cx, El, Transition, Tx, col, row};
use rune_kit::{
    Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, TextInput, Toast,
    ToastRegion,
};

use crate::core::{Icon as CoreIcon, SettingsTab};
use crate::ui::{self, mono_icon, BORDER_WIDTH, FOOTER_HEIGHT, HEADER_HEIGHT};

use super::{ModalState, PaletteView};

mod clipboard;
mod emoji;
mod files;
mod results;
mod settings;
mod settings_clipboard;
mod settings_files;
mod settings_lists;
mod widgets;

pub use settings::settings_view;

use widgets::{keybind, shortcut_symbol};

pub(super) fn with_window_shadow(el: El) -> El {
    if ui::window_shadow_gutter() > 0.0 {
        el.shadow(
            ui::sp(ui::WINDOW_SHADOW_Y),
            ui::sp(ui::WINDOW_SHADOW_BLUR),
            Color::srgba(0x000000CC),
        )
    } else {
        el
    }
}

pub(super) fn with_backdrop_material(el: El, sigma: f32) -> El {
    if sigma > 0.0 && !cfg!(windows) {
        el.system_material_with(
            rune::SystemMaterial::Backdrop,
            rune::MaterialParams::new().blur(sigma),
        )
    } else {
        el
    }
}

fn on_search_change(s: &mut PaletteView, tx: &mut Tx) {
    s.query = s.search_input.text.clone();
    if s.clipboard_open {
        s.clipboard_selected = 0;
        s.refresh_clipboard_items();
        tx.scroll_into_view(format!("clipboard-row-{}", s.clipboard_selected));
    } else if s.emoji_open {
        s.update_emoji_query();
        s.scroll_emoji_to_top(tx);
    } else if s.files_open {
        s.set_files_query(s.query.clone());
    } else {
        s.selected = 0;
        s.refresh_results();
        s.scroll_selected_into_view(tx);
        s.sync_compact_layout(tx);
    }
}

pub(super) fn on_file_rename_change(s: &mut PaletteView, _tx: &mut Tx) {
    if let Some(ModalState::FileRename { error, .. }) = s.modal.as_mut() {
        *error = None;
    }
}

fn on_action_search_change(s: &mut PaletteView, _tx: &mut Tx) {
    let value = s.action_search_input.text.clone();
    if let Some(panel) = s.action_panel.as_mut() {
        panel.query = value;
        panel.selected = 0;
        panel.clamp();
    }
}

pub(super) fn palette_view(s: &PaletteView, cx: &mut Cx<PaletteView>) -> El {
    cx.keyboard_focus_only();
    s.reduced_motion
        .store(cx.is_reduced_motion(), std::sync::atomic::Ordering::Relaxed);
    let k = &s.kit;
    let compact_setting = s.core.settings.compact_empty_state;
    let compact = s.compact_empty_state();
    let progress = s.compact_progress.clamp(0.0, 1.0);
    let content_visible = !compact || progress > 0.0;
    let animated_compact_surface =
        compact_setting && (compact || s.compact_motion_active() || progress < 1.0);
    let header_height = ui::sp(HEADER_HEIGHT);
    let expanded_panel_height = ui::sp(s.core.settings.window_height);
    let panel_available =
        (cx.window_height() - ui::sp(ui::window_shadow_gutter()) * 2.0).max(header_height);
    let compact_panel_height =
        (header_height + (expanded_panel_height - header_height) * progress).min(panel_available);
    let blur_sigma = s.core.settings.window_blur_sigma;
    let window_radius = ui::sp(s.core.settings.window_radius);
    let surface_opacity = s.surface_opacity();
    let mut layer = Vec::new();
    let header = render_header(s, &mut layer);
    let body = if content_visible {
        Some(render_body(s, cx.window_width()))
    } else {
        None
    };
    let footer = if content_visible && !s.clipboard_open {
        Some(render_footer(s))
    } else {
        None
    };
    let modal = s.modal.clone();
    let toast = s.toast.clone();
    let mut root = col()
        .key("palette-root")
        .w_full()
        .backdrop_blur(blur_sigma)
        .fill(k.c.page.alpha(surface_opacity))
        .border(ui::sp(BORDER_WIDTH), k.c.border_base)
        .radius(window_radius)
        .clip_rounded(window_radius);
    root = if animated_compact_surface {
        root.h(compact_panel_height)
    } else {
        root.h_full()
    };
    root = root.child(header);
    if compact_setting {
        if content_visible {
            let mut content = col()
                .key("palette-content")
                .w_full()
                .transition(Transition::none());
            if animated_compact_surface {
                let expanded_content_height = (expanded_panel_height - header_height).max(0.0);
                content = content
                    .h(expanded_content_height)
                    .shrink_by(0.0)
                    .instant_changes();
            } else {
                content = content.grow(1.0).min_h(0.0);
            }
            if let Some(body) = body {
                content = content.child(body);
            }
            if let Some(footer) = footer {
                content = content.child(footer);
            }
            root = root.child(content);
        }
    } else {
        if let Some(body) = body {
            root = root.child(body);
        }
        if let Some(footer) = footer {
            root = root.child(footer);
        }
    }
    if let Some(panel) = results::render_action_panel(s) {
        root = root.child(panel);
    }
    if let Some(modal) = modal {
        results::render_modal(s, modal, &mut layer);
    }
    if let Some((message, _)) = toast {
        push_toast(&mut layer, message, k);
    }
    let mut shadow_surface = col()
        .key("palette-shadow")
        .w_full()
        .radius(window_radius);
    shadow_surface = if animated_compact_surface {
        shadow_surface.h(compact_panel_height)
    } else {
        shadow_surface.h_full()
    };
    let panel = with_window_shadow(shadow_surface)
        .child(with_backdrop_material(root, blur_sigma));
    let gutter = ui::sp(ui::window_shadow_gutter());
    let frame = col()
        .key("palette-frame")
        .w_full()
        .h_full()
        .px(gutter)
        .py(gutter)
        .child(panel);
    rune_kit::root(frame, layer)
}

fn render_header(s: &PaletteView, layer: &mut Vec<El>) -> El {
    if s.clipboard_open {
        return clipboard::render_clipboard_header(s, layer);
    }
    if s.emoji_open {
        return emoji::render_emoji_header(s, layer);
    }
    if s.files_open {
        return files::render_files_header(s);
    }
    let k = &s.kit;
    let compact = s.compact_empty_state();
    let input = TextInput::new(&s.search_input)
        .label("Search for apps and commands")
        .placeholder("Search for apps and commands...")
        .plain()
        .leading_icon(&k.glyph.search)
        .height(ui::sp(40.0))
        .width(None)
        .on_edit(|s: &mut PaletteView| &mut s.search_input)
        .on_change(on_search_change)
        .build(k)
        .key("search-input");
    let mut header = row()
        .key("palette-header")
        .items_center()
        .gap(ui::sp(8.0))
        .h(ui::sp(HEADER_HEIGHT))
        .shrink_by(0.0)
        .px(ui::sp(12.0))
        .window_drag_thresholded()
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .child(input),
        );
    if !compact {
        header = header.border_sides([0.0, 0.0, ui::sp(1.0), 0.0], k.c.border_base);
    }
    header
        .transition(
            Transition::offset(-ui::sp(6.0), 0.0).combined(Transition::opacity()),
        )
        .transition_motion(k.motion.control, k.motion.control)
}

fn render_body(s: &PaletteView, window_width: f32) -> El {
    let k = &s.kit;
    if s.clipboard_open {
        return clipboard::render_clipboard_body(s)
            .key("clipboard-body")
            .transition(
                Transition::offset(ui::sp(10.0), 0.0).combined(Transition::opacity()),
            )
            .transition_motion(k.motion.control, k.motion.control);
    }
    if s.emoji_open {
        return col()
            .key("emoji-body")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .clip_rounded(0.0)
            .transition(
                Transition::offset(ui::sp(10.0), 0.0).combined(Transition::opacity()),
            )
            .transition_motion(k.motion.control, k.motion.control)
            .child(emoji::render_emoji_body(s));
    }
    if s.files_open {
        return files::render_files_body(s, window_width >= ui::sp(ui::FILES_DETAIL_MIN_WIDTH))
            .key("files-body")
            .transition(
                Transition::offset(ui::sp(10.0), 0.0).combined(Transition::opacity()),
            )
            .transition_motion(k.motion.control, k.motion.control);
    }
    col()
        .key("results-body")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .clip_rounded(0.0)
        .transition(
            Transition::offset(-ui::sp(10.0), 0.0).combined(Transition::opacity()),
        )
        .transition_motion(k.motion.control, k.motion.control)
        .child(results::render_results(s))
}

fn render_footer(s: &PaletteView) -> El {
    let k = &s.kit;
    let (primary_label, primary_key) = if s.action_panel.is_some() {
        ("Run".to_string(), "Enter")
    } else if s.emoji_open {
        ("Paste Emoji".to_string(), "Enter")
    } else if s.files_open {
        (
            if s.files_rows
                .get(s.files_selected)
                .is_some_and(|row| row.is_dir)
            {
                "Open Folder"
            } else {
                "Open File"
            }
            .to_string(),
            "Enter",
        )
    } else if let Some(ranked) = s.flat_entries.get(s.selected) {
        (
            ranked.entry.kind.descriptor().open_verb.to_string(),
            "Enter",
        )
    } else {
        ("Open".to_string(), "Enter")
    };
    let secondary = if s.action_panel.is_some() {
        Some(("Back", vec!["Esc"], CoreIcon::ArrowLeft))
    } else {
        Some(("Actions", vec!["Ctrl", "K"], CoreIcon::Sliders))
    };

    let capsule_radius = ui::sp(999.0);
    let primary_button = Button::new(primary_label)
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Regular)
        .icon(mono_icon(CoreIcon::Play))
        .trailing(widgets::kbd_symbol_chip(shortcut_symbol(primary_key), k))
        .on_press(|s: &mut PaletteView, tx: &mut Tx| {
            if s.action_panel.is_some() {
                s.confirm_action_panel(tx);
            } else if s.emoji_open {
                s.confirm_emoji_selection(tx);
            } else if s.files_open {
                s.confirm_files_selection(tx);
            } else {
                s.confirm_selected(tx);
            }
        })
        .build(k)
        .radius(capsule_radius)
        .key("primary-action");

    let mut controls = row().items_center().gap(ui::sp(6.0)).child(primary_button);
    if let Some((label, keys, icon)) = secondary {
        let symbols: Vec<String> = keys
            .into_iter()
            .map(|key| shortcut_symbol(key).to_string())
            .collect();
        let secondary_button = Button::new(label)
            .variant(ButtonVariant::GhostMuted)
            .control_size(ControlSize::Regular)
            .icon(mono_icon(icon))
            .trailing(keybind(&symbols, k))
            .on_press(|s: &mut PaletteView, tx: &mut Tx| {
                if s.action_panel.is_some() {
                    s.action_panel_back(tx);
                } else if s.emoji_open {
                    s.open_emoji_action_panel(tx);
                } else if s.files_open {
                    s.open_files_action_panel(tx);
                } else {
                    s.open_action_panel(tx);
                }
            })
            .build(k)
            .radius(capsule_radius)
            .key("actions-button");
        controls = controls.child(secondary_button);
    }
    let menu_button = IconButton::new(mono_icon(CoreIcon::Menu))
        .variant(IconButtonVariant::Ghost)
        .control_size(ControlSize::Regular)
        .side(ui::sp(32.0))
        .label("Settings")
        .on_press(|s: &mut PaletteView, tx: &mut Tx| {
            s.open_settings_window(SettingsTab::General, tx);
        })
        .build(k)
        .radius(capsule_radius)
        .key("menu-button");

    let island_height = ui::sp(40.0);
    let menu_island = k.elevate(
        row()
            .key("menu-island")
            .h(island_height)
            .items_center()
            .justify_center()
            .px(ui::sp(4.0))
            .radius(capsule_radius)
            .fill(k.c.layer_01)
            .border(1.0, k.c.border_base)
            .clip_rounded(capsule_radius)
            .child(menu_button),
        &k.elevation.floating,
    );
    let actions_island = k.elevate(
        row()
            .key("actions-island")
            .h(island_height)
            .items_center()
            .px(ui::sp(4.0))
            .gap(ui::sp(4.0))
            .radius(capsule_radius)
            .fill(k.c.layer_01)
            .border(1.0, k.c.border_base)
            .clip_rounded(capsule_radius)
            .child(controls),
        &k.elevation.floating,
    );

    row()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(ui::sp(FOOTER_HEIGHT))
        .items_end()
        .justify_between()
        .px(ui::sp(16.0))
        .pb(ui::sp(12.0))
        .transition(
            Transition::offset(0.0, ui::sp(4.0)).combined(Transition::opacity()),
        )
        .transition_motion(k.motion.control, k.motion.control)
        .child(menu_island)
        .child(actions_island)
}

pub(super) fn push_toast(layer: &mut Vec<El>, message: String, k: &Kit) {
    let toast = Toast::new("toast", message)
        .icon(k, mono_icon(CoreIcon::Check))
        .build(k);
    layer.push(
        ToastRegion::new()
            .pin(
                None,
                None,
                Some(ui::sp(16.0)),
                Some(ui::sp(FOOTER_HEIGHT + 8.0 + ui::window_shadow_gutter())),
            )
            .toast(toast)
            .build(k),
    );
}
