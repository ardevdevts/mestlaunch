use rune::{Key, KeyEvent, Mods, Tx};

use crate::app::now_secs;
use crate::core::hotkey::{is_modifier_key, Hotkey, HotkeyModifiers, HotkeyTarget};
use crate::core::{ActionCommand, EntryPayload, SettingsTab};

use super::{ModalState, PaletteView};

fn is_ctrl(mods: Mods) -> bool {
    mods.ctrl && !mods.alt && !mods.logo
}

fn is_ctrl_alt(mods: Mods) -> bool {
    mods.ctrl && mods.alt && !mods.logo
}

fn is_unmodified(mods: Mods) -> bool {
    !mods.ctrl && !mods.alt && !mods.shift && !mods.logo && !mods.cmd
}

fn single_text(event: &KeyEvent) -> Option<String> {
    match &event.key {
        Key::Text(text) => Some(text.clone()),
        Key::Command(c) => Some(c.to_string()),
        Key::Dead(c) => Some(c.to_string()),
        _ => None,
    }
}

fn shortcut_char(event: &KeyEvent) -> Option<char> {
    match &event.key {
        Key::Command(c) => Some(c.to_ascii_lowercase()),
        Key::Text(text) => {
            let mut chars = text.chars();
            let c = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            Some(c.to_ascii_lowercase())
        }
        _ => None,
    }
}

fn hotkey_key(event: &KeyEvent) -> Option<String> {
    match &event.key {
        Key::Text(text) if text == " " => Some("Space".to_string()),
        Key::Command(c) => Some(c.to_string()),
        Key::Text(text) => Some(text.clone()),
        Key::Dead(c) => Some(c.to_string()),
        Key::Enter => Some("Enter".to_string()),
        Key::Backspace => Some("Backspace".to_string()),
        Key::Delete => Some("Delete".to_string()),
        Key::Left => Some("Left".to_string()),
        Key::Right => Some("Right".to_string()),
        Key::Up => Some("Up".to_string()),
        Key::Down => Some("Down".to_string()),
        Key::Home => Some("Home".to_string()),
        Key::End => Some("End".to_string()),
        Key::PageUp => Some("PageUp".to_string()),
        Key::PageDown => Some("PageDown".to_string()),
        Key::Insert => Some("Insert".to_string()),
        Key::Tab => Some("Tab".to_string()),
        Key::Escape => Some("Escape".to_string()),
        Key::Function(n) => Some(format!("F{n}")),
        Key::Modifier { .. } => None,
        _ => None,
    }
}

fn event_is_modifier_only(event: &KeyEvent) -> bool {
    matches!(event.key, Key::Modifier { .. })
}

pub(super) fn palette_key_capture(s: &mut PaletteView, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.modal.is_some() {
        return handle_modal_key(s, event, tx);
    }
    let mods = event.mods;
    let ctrl = is_ctrl(mods);
    let shift = mods.shift;
    let ctrl_alt = is_ctrl_alt(mods);
    let ch = shortcut_char(event);

    if s.action_panel.is_some() {
        match &event.key {
            Key::Escape => {
                s.action_panel_back(tx);
                return true;
            }
            Key::Up => {
                s.move_action_selection(-1, tx);
                return true;
            }
            Key::Down => {
                s.move_action_selection(1, tx);
                return true;
            }
            Key::Enter if is_unmodified(mods) => {
                s.confirm_action_panel(tx);
                return true;
            }
            _ if ctrl && !shift && ch == Some('k') => {
                s.close_action_panel(tx);
                return true;
            }
            _ => return false,
        }
    }

    if s.files_open {
        match &event.key {
            Key::Escape => {
                s.files_escape(tx);
                return true;
            }
            Key::Up => {
                s.move_files_selection(-1, tx);
                return true;
            }
            Key::Down => {
                s.move_files_selection(1, tx);
                return true;
            }
            Key::Enter if is_unmodified(mods) => {
                s.confirm_files_selection(tx);
                return true;
            }
            _ => {}
        }
        if ctrl && !shift && ch == Some('k') {
            s.open_files_action_panel(tx);
            return true;
        }
        return false;
    }

    if s.emoji_open {
        if s.emoji_filter_open {
            match &event.key {
                Key::Escape | Key::Tab => {
                    s.emoji_filter_open = false;
                    return true;
                }
                Key::Up => {
                    s.move_emoji_filter_selection(-1);
                    return true;
                }
                Key::Down => {
                    s.move_emoji_filter_selection(1);
                    return true;
                }
                Key::Enter if is_unmodified(mods) => {
                    s.apply_emoji_filter_selection();
                    return true;
                }
                _ => return false,
            }
        }
        if s.emoji_skin_open {
            match &event.key {
                Key::Escape | Key::Tab => {
                    s.emoji_skin_open = false;
                    return true;
                }
                Key::Up => {
                    s.move_emoji_skin_selection(-1);
                    return true;
                }
                Key::Down => {
                    s.move_emoji_skin_selection(1);
                    return true;
                }
                Key::Enter if is_unmodified(mods) => {
                    s.apply_emoji_skin_selection(tx);
                    return true;
                }
                _ => return false,
            }
        }
        match &event.key {
            Key::Escape => {
                s.emoji_escape(tx);
                return true;
            }
            Key::Left => {
                s.move_emoji_selection(-1, tx);
                return true;
            }
            Key::Right => {
                s.move_emoji_selection(1, tx);
                return true;
            }
            Key::Up => {
                s.move_emoji_selection_vertical(-1, tx);
                return true;
            }
            Key::Down => {
                s.move_emoji_selection_vertical(1, tx);
                return true;
            }
            Key::Enter if is_unmodified(mods) => {
                s.confirm_emoji_selection(tx);
                return true;
            }
            Key::Enter if ctrl && !shift => {
                s.copy_emoji_selection(tx);
                return true;
            }
            Key::Tab if is_unmodified(mods) => {
                s.toggle_emoji_filter_dropdown();
                return true;
            }
            _ => {}
        }
        if ctrl && !shift {
            match ch {
                Some('k') => {
                    s.open_emoji_action_panel(tx);
                    return true;
                }
                Some('t') => {
                    s.toggle_emoji_skin_dropdown();
                    return true;
                }
                _ => {}
            }
        }
        return false;
    }

    if s.clipboard_open {
        if s.clipboard_filter_open {
            match &event.key {
                Key::Escape => {
                    s.clipboard_filter_open = false;
                    return true;
                }
                Key::Up => {
                    s.move_clipboard_filter_selection(-1);
                    return true;
                }
                Key::Down => {
                    s.move_clipboard_filter_selection(1);
                    return true;
                }
                Key::Enter if is_unmodified(mods) => {
                    s.apply_clipboard_filter_selection();
                    return true;
                }
                Key::Tab => {
                    s.clipboard_filter_open = false;
                    return true;
                }
                _ => return false,
            }
        }
        match &event.key {
            Key::Escape => {
                s.clipboard_escape(tx);
                return true;
            }
            Key::Up => {
                s.move_clipboard_selection(-1, tx);
                return true;
            }
            Key::Down => {
                s.move_clipboard_selection(1, tx);
                return true;
            }
            Key::Enter if is_unmodified(mods) => {
                s.confirm_clipboard_selection(tx);
                return true;
            }
            Key::Enter if ctrl && !shift => {
                s.copy_clipboard_selection(tx);
                return true;
            }
            Key::Tab if is_unmodified(mods) => {
                s.toggle_clipboard_filter_dropdown();
                return true;
            }
            _ => {}
        }
        if ctrl && !shift {
            match ch {
                Some('k') => {
                    s.open_clipboard_action_panel(tx);
                    return true;
                }
                Some('p') => {
                    s.toggle_clipboard_filter_dropdown();
                    return true;
                }
                Some('.') => {
                    s.toggle_clipboard_pin(tx);
                    return true;
                }
                Some('x') => {
                    s.delete_clipboard_selection(tx);
                    return true;
                }
                Some('e') => {
                    s.open_clipboard_rename(tx);
                    return true;
                }
                _ => {}
            }
        }
        if ctrl && shift {
            match ch {
                Some('x') => {
                    s.clear_clipboard_history(tx);
                    return true;
                }
                Some('v') => {
                    s.paste_clipboard_plain(tx);
                    return true;
                }
                _ => {}
            }
        }
        return false;
    }

    let compact = s.compact_empty_state();
    match &event.key {
        Key::Escape => {
            if !s.query.is_empty() {
                s.query.clear();
                s.search_input.replace_text("");
                s.selected = 0;
                s.refresh_results();
                s.sync_compact_layout(tx);
            } else {
                s.hide(tx);
            }
            return true;
        }
        Key::Up if !compact => {
            s.move_selection(-1, tx);
            return true;
        }
        Key::Down if !compact => {
            s.move_selection(1, tx);
            return true;
        }
        Key::Enter if ctrl && shift => {
            if s.calculator_copy_calculation(tx) {
                return true;
            }
        }
        Key::Enter if ctrl && !shift => {
            if s.calculator_put_in_search(tx) {
                return true;
            }
        }
        Key::Enter if is_unmodified(mods) && !compact => {
            s.confirm_selected(tx);
            return true;
        }
        _ => {}
    }

    if ctrl_alt {
        match ch {
            Some('c') if shift => {
                if s.calculator_copy_calculation(tx) {
                    return true;
                }
            }
            Some('c') => {
                if s.calculator_copy_unformatted(tx) {
                    return true;
                }
            }
            _ => {}
        }
    }
    if ctrl && !shift {
        match ch {
            Some('k') if !compact => {
                s.open_action_panel(tx);
                return true;
            }
            Some('f') if !compact => {
                s.toggle_favorite_selection(tx);
                return true;
            }
            Some(',') => {
                s.open_settings_window(SettingsTab::General, tx);
                return true;
            }
            _ => {}
        }
    }
    if ctrl && shift && !compact && ch == Some('o') {
        s.reveal_selected_application(tx);
        return true;
    }
    false
}

pub(super) fn settings_key_capture(s: &mut PaletteView, event: &KeyEvent, tx: &mut Tx) -> bool {
    if s.modal.is_some() {
        return handle_modal_key(s, event, tx);
    }
    if s.open_select.is_some() && matches!(event.key, Key::Escape) {
        s.open_select = None;
        return true;
    }
    let mods = event.mods;
    let ctrl = is_ctrl(mods);
    let ch = shortcut_char(event);
    match &event.key {
        Key::Escape => {
            s.on_settings_closed(tx);
            tx.close_window();
            true
        }
        _ if ctrl && !mods.shift && ch == Some('w') => {
            s.on_settings_closed(tx);
            tx.close_window();
            true
        }
        Key::Up
            if matches!(
                s.settings_tab,
                SettingsTab::Shortcuts | SettingsTab::Applications
            ) =>
        {
            s.move_settings_selection(-1, tx);
            true
        }
        Key::Down
            if matches!(
                s.settings_tab,
                SettingsTab::Shortcuts | SettingsTab::Applications
            ) =>
        {
            s.move_settings_selection(1, tx);
            true
        }
        Key::Enter
            if is_unmodified(mods)
                && matches!(
                    s.settings_tab,
                    SettingsTab::Shortcuts | SettingsTab::Applications
                ) =>
        {
            s.confirm_settings_selection(tx);
            true
        }
        _ => false,
    }
}

fn handle_modal_key(s: &mut PaletteView, event: &KeyEvent, tx: &mut Tx) -> bool {
    let key = event.key.clone();
    let mods = event.mods;
    let Some(modal) = s.modal.clone() else {
        return false;
    };
    match modal {
        ModalState::HotkeyRecorder {
            target, title, ..
        } => {
            if matches!(key, Key::Escape) {
                s.modal = None;
                s.focus_after_modal(tx);
                return true;
            }
            if matches!(key, Key::Backspace | Key::Delete) {
                match &target {
                    HotkeyTarget::ToggleLauncher => {}
                    HotkeyTarget::OpenEntry(preference_key) => {
                        s.core.settings.entry_hotkeys.remove(preference_key);
                        s.core
                            .settings
                            .cleared_hotkeys
                            .insert(preference_key.clone());
                        s.core.save();
                    }
                    HotkeyTarget::RunCommand(id) => {
                        let key = format!("cmd:{id}");
                        s.core.settings.entry_hotkeys.remove(&key);
                        s.core.settings.cleared_hotkeys.insert(key);
                        s.core.save();
                    }
                }
                s.modal = None;
                s.reload_hotkeys(tx);
                return true;
            }
            if event_is_modifier_only(event) {
                return true;
            }
            let Some(key_name) = hotkey_key(event) else {
                return true;
            };
            if is_modifier_key(&key_name) {
                return true;
            }
            let hotkey_modifiers = HotkeyModifiers {
                ctrl: mods.ctrl,
                alt: mods.alt,
                shift: mods.shift,
                win: mods.logo,
            };
            if let Some(hotkey) = Hotkey::new(hotkey_modifiers, &key_name) {
                if hotkey.is_valid_global() {
                    if let Some(conflict_title) = s.core.conflict_for(&hotkey, &target) {
                        s.modal = Some(ModalState::HotkeyRecorder {
                            target,
                            title,
                            conflict: Some(format!("Conflicts with {conflict_title}")),
                        });
                    } else {
                        match &target {
                            HotkeyTarget::ToggleLauncher => {
                                s.core.set_launcher_hotkey(hotkey.clone());
                            }
                            HotkeyTarget::OpenEntry(preference_key) => {
                                s.core.set_hotkey(preference_key, hotkey.clone());
                            }
                            HotkeyTarget::RunCommand(id) => {
                                s.core
                                    .set_hotkey(&format!("cmd:{id}"), hotkey.clone());
                            }
                        }
                        s.modal = None;
                        s.reload_hotkeys(tx);
                        s.show_toast(format!("Hotkey set to {}", hotkey.display()), tx);
                    }
                }
            }
            true
        }
        ModalState::AliasInput { preference_key, .. } => match &key {
            Key::Escape => {
                s.modal = None;
                s.focus_after_modal(tx);
                true
            }
            Key::Enter if is_unmodified(mods) => {
                let alias = s.alias_input.text.clone();
                s.core.set_alias(&preference_key, &alias);
                s.modal = None;
                s.refresh_settings_entries();
                s.focus_after_modal(tx);
                s.show_toast("Alias saved".to_string(), tx);
                true
            }
            _ => false,
        },
        ModalState::ClipboardRename { id, .. } => match &key {
            Key::Escape => {
                s.modal = None;
                s.focus_after_modal(tx);
                true
            }
            Key::Enter if is_unmodified(mods) => {
                let name = s.clipboard_rename_input.text.clone();
                s.modal = None;
                let now = now_secs();
                let effects = s
                    .core
                    .execute(&ActionCommand::ClipboardRename { id, name }, "", now);
                s.apply_effects(effects, tx);
                s.focus_after_modal(tx);
                true
            }
            _ => false,
        },
        ModalState::FileRename { path, title, .. } => match &key {
            Key::Escape => {
                s.modal = None;
                s.focus_after_modal(tx);
                true
            }
            Key::Enter if is_unmodified(mods) => {
                let name = s.file_rename_input.text.clone();
                if let Err(error) = super::files::validate_rename_input(&path, &name) {
                    s.modal = Some(ModalState::FileRename {
                        path,
                        title,
                        error: Some(error),
                    });
                    return true;
                }
                s.modal = None;
                let now = now_secs();
                let effects = s.core.execute(
                    &ActionCommand::RenameFile {
                        path,
                        new_name: name,
                    },
                    "",
                    now,
                );
                s.apply_effects(effects, tx);
                s.focus_after_modal(tx);
                true
            }
            _ => false,
        },
        ModalState::RecycleConfirm { path, .. } => match &key {
            Key::Escape => {
                s.modal = None;
                s.focus_after_modal(tx);
                true
            }
            Key::Enter if is_unmodified(mods) => {
                s.modal = None;
                let now = now_secs();
                let effects = s.core.execute(&ActionCommand::RecyclePath(path), "", now);
                s.apply_effects(effects, tx);
                s.focus_after_modal(tx);
                true
            }
            // Capture all other keys so they cannot affect the list behind the modal.
            _ => true,
        },
        ModalState::CalculatorHistory { .. } => {
            let ctrl = is_ctrl(mods);
            let ch = shortcut_char(event);
            match &key {
                Key::Escape => {
                    s.close_calculator_history(tx);
                    true
                }
                Key::Up => {
                    s.move_calculator_history_selection(-1);
                    true
                }
                Key::Down => {
                    s.move_calculator_history_selection(1);
                    true
                }
                Key::Enter if ctrl && !mods.shift => {
                    s.put_calculator_history_in_search(tx);
                    true
                }
                Key::Enter if is_unmodified(mods) => {
                    s.confirm_calculator_history(tx);
                    true
                }
                Key::Delete | Key::Backspace => {
                    s.delete_calculator_history_entry(tx);
                    true
                }
                _ if ctrl && mods.shift && ch == Some('x') => {
                    s.clear_calculator_history(tx);
                    true
                }
                _ => false,
            }
        }
    }
}

#[allow(dead_code)]
fn _unused_entry(_: &EntryPayload, _: Option<String>) {
    let _ = single_text;
}
