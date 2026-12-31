use rune::{El, ScrollSpec, Transition, Tx, col, el, row, text};
use rune_kit::{
    Badge, BadgeVariant, Callout, ControlSize, Dialog, Kit, ListRow, TextInput,
};

use crate::core::hotkey::HotkeyTarget;
use crate::core::{EntryPayload, Icon as CoreIcon};
use crate::ui::{self, ACTION_ICON_SIZE, ACTION_PANEL_BOTTOM, FOOTER_HEIGHT, HEADER_HEIGHT};

use super::super::{ModalState, PaletteRow, PaletteView};
use super::widgets::{
    action_icon, entry_icon, inline_icon, keybind, mono_core_icon, section_header_icon,
    shortcut_symbol,
};

pub(super) fn render_results(s: &PaletteView) -> El {
    let k = &s.kit;
    if s.rows.is_empty() {
        return col()
            .grow(1.0)
            .min_h(0.0)
            .center()
            .gap(ui::sp(8.0))
            .padding(ui::sp(16.0))
            .child(inline_icon(CoreIcon::Search, k.c.text_faint))
            .child(text("No results").font(k.ty.ui).color(k.c.text_muted));
    }
    let mut list = col()
        .key("results-list")
        .px(ui::sp(12.0))
        .pb(ui::sp(FOOTER_HEIGHT))
        .gap(ui::sp(2.0))
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .h_full()
        .scroll(ScrollSpec::default());
    for row_item in &s.rows {
        match row_item {
            PaletteRow::Header { title } => {
                list = list.child(
                    row()
                        .items_center()
                        .gap(ui::sp(8.0))
                        .px(ui::sp(8.0))
                        .pt(ui::sp(12.0))
                        .pb(ui::sp(6.0))
                        .child(section_header_icon(title, k))
                        .child(
                            text(*title)
                                .font(k.ty.small_medium)
                                .color(k.c.text_muted),
                        ),
                );
            }
            PaletteRow::Entry { entry_index } => {
                list = list.child(render_entry_row(s, *entry_index, k));
            }
        }
    }
    list
}

fn render_entry_row(s: &PaletteView, entry_index: usize, k: &Kit) -> El {
    let Some(ranked) = s.flat_entries.get(entry_index) else {
        return el();
    };
    let entry = &ranked.entry;
    let selected = entry_index == s.selected;
    let key = format!("entry-row-{entry_index}");

    if let EntryPayload::Calculator {
        expression, answer, ..
    } = &entry.payload
    {
        let expression = expression.clone();
        let answer = answer.clone();
        let muted = k.c.text_muted;
        let answer_font = k.ty.ui_medium;
        return ListRow::new(entry.name.clone())
            .key(key)
            .selected(selected)
            .leading(entry_icon(s, entry, k))
            .title_with(move |font, ink| {
                row()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(ui::sp(8.0))
                    .child(
                        text(expression)
                            .font(font)
                            .color(muted)
                            .grow(1.0)
                            .min_w(0.0)
                            .truncate(),
                    )
                    .child(text(answer).font(answer_font).color(ink))
            })
            .on_press(move |s: &mut PaletteView, tx: &mut Tx| {
                s.selected = entry_index;
                s.confirm_selected(tx);
            })
            .build(k);
    }

    let alias = s
        .core
        .settings
        .aliases
        .get(&entry.preference_key)
        .cloned();
    let hotkey = s
        .core
        .settings
        .entry_hotkeys
        .get(&entry.preference_key)
        .map(|hotkey| hotkey.display());
    let favorite = s.core.settings.is_favorite(&entry.preference_key);

    let mut list_row = ListRow::new(entry.name.clone())
        .key(key)
        .selected(selected)
        .leading(entry_icon(s, entry, k));
    if favorite {
        list_row = list_row.trailing_accessory(inline_icon(CoreIcon::Star, k.c.warning.fg));
    }
    if let Some(alias) = alias {
        list_row = list_row.trailing_accessory(
            Badge::new(alias)
                .variant(BadgeVariant::Accent)
                .build(k),
        );
    }
    if let Some(hotkey) = hotkey {
        let symbols: Vec<String> = hotkey
            .split('+')
            .map(|key| shortcut_symbol(key).to_string())
            .collect();
        list_row = list_row.trailing_accessory(keybind(&symbols, k));
    }
    list_row = list_row.trailing_accessory(
        Badge::new(entry.kind.descriptor().label)
            .variant(BadgeVariant::Subtle)
            .build(k),
    );
    list_row
        .on_press(move |s: &mut PaletteView, tx: &mut Tx| {
            s.selected = entry_index;
            s.confirm_selected(tx);
        })
        .build(k)
}

pub(super) fn render_action_panel(s: &PaletteView) -> Option<El> {
    let panel = s.action_panel.as_ref()?;
    let k = &s.kit;
    let actions = panel.filtered_actions();
    let level_key = format!(
        "action-level-{}-{}",
        panel.levels.len(),
        panel.current_level().title
    );
    let mut action_rows = col()
        .key(level_key)
        .w_full()
        .transition(
            Transition::offset(0.0, ui::sp(4.0)).combined(Transition::opacity()),
        )
        .transition_motion(k.motion.control, k.motion.control);
    if actions.is_empty() {
        action_rows = action_rows.child(
            el()
                .padding(ui::sp(16.0))
                .child(text("No matching actions").font(k.ty.small).color(k.c.text_muted)),
        );
    }
    for (index, action) in actions.into_iter().enumerate() {
        let selected = index == panel.selected;
        let danger = action.dangerous;
        let title_color = if danger {
            k.c.danger.fg
        } else {
            k.c.text_base
        };
        let title = action.title.clone();
        let has_children = !action.children.is_empty();
        let mut list_row = ListRow::new(action.title.clone())
            .key(format!("action-row-{index}"))
            .selected(selected)
            .control_size(ControlSize::Regular)
            .leading(action_icon(action.icon, danger, k))
            .title_with(move |font, _ink| {
                text(title.clone())
                    .font(font)
                    .color(title_color)
                    .truncate()
                    .w_full()
            });
        if let Some(shortcut) = action.shortcut {
            let symbols: Vec<String> = shortcut
                .split('+')
                .map(|key| shortcut_symbol(key).to_string())
                .collect();
            list_row = list_row.trailing_accessory(keybind(&symbols, k));
        }
        if has_children {
            list_row = list_row.trailing_accessory(mono_core_icon(
                CoreIcon::ChevronRight,
                ACTION_ICON_SIZE,
                k.c.text_muted,
            ));
        }
        action_rows = action_rows.child(
            list_row
                .on_press(move |s: &mut PaletteView, tx: &mut Tx| {
                    if let Some(panel) = s.action_panel.as_mut() {
                        panel.selected = index;
                    }
                    s.confirm_action_panel(tx);
                })
                .build(k),
        );
    }
    let action_list = col()
        .key("action-list")
        .px(ui::sp(6.0))
        .pt(ui::sp(4.0))
        .pb(ui::sp(6.0))
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(action_rows);

    let panel_width = (s.core.settings.window_width * 0.4).clamp(200.0, 280.0);
    let panel_max_height = (s.core.settings.window_height
        - HEADER_HEIGHT
        - ACTION_PANEL_BOTTOM
        - 8.0)
        .max(120.0);
    let search = TextInput::new(&s.action_search_input)
        .label("Search for actions")
        .placeholder("Search for actions…")
        .plain()
        .width(None)
        .on_edit(|s: &mut PaletteView| &mut s.action_search_input)
        .on_change(super::on_action_search_change)
        .build(k)
        .key("action-search-input");
    let panel_el = col()
        .key("action-panel")
        .pin(
            None,
            None,
            Some(ui::sp(16.0)),
            Some(ui::sp(ACTION_PANEL_BOTTOM)),
        )
        .w(ui::sp(panel_width))
        .max_h(ui::sp(panel_max_height))
        .radius(k.radius.lg)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .clip_rounded(k.radius.lg)
        .raise()
        .transition(
            Transition::offset(0.0, ui::sp(6.0)).combined(Transition::opacity()),
        )
        .transition_motion(k.motion.overlay, k.motion.control)
        .child(
            row()
                .px(ui::sp(12.0))
                .pt(ui::sp(8.0))
                .pb(ui::sp(6.0))
                .child(
                    text(panel.current_level().title.clone())
                        .font(k.ty.small_medium)
                        .color(k.c.text_muted)
                        .grow(1.0)
                        .min_w(0.0)
                        .truncate(),
                ),
        )
        .child(action_list)
        .child(
            col()
                .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_base)
                .child(
                    row()
                        .px(ui::sp(8.0))
                        .py(ui::sp(4.0))
                        .child(search),
                ),
        );
    Some(k.elevate(panel_el, &k.elevation.floating))
}

pub(super) fn render_modal(s: &PaletteView, modal: ModalState, layer: &mut Vec<El>) {
    let k = &s.kit;
    let dialog = match modal {
        ModalState::HotkeyRecorder {
            target,
            title,
            conflict,
        } => {
            let current = match &target {
                HotkeyTarget::ToggleLauncher => {
                    Some(s.core.settings.launcher_hotkey.display())
                }
                HotkeyTarget::OpenEntry(key) => s
                    .core
                    .settings
                    .entry_hotkeys
                    .get(key)
                    .map(|hotkey| hotkey.display()),

                HotkeyTarget::RunCommand(id) => s
                    .core
                    .settings
                    .entry_hotkeys
                    .get(&format!("cmd:{id}"))
                    .map(|hotkey| hotkey.display()),
            };
            let mut dialog = Dialog::new("hotkey-recorder", title)
                .open(true)
                .description("Press keys to assign a hotkey")
                .fit()
                .width(420.0)
                .close_button(false)
                .click_outside(false)
                .on_close_tx(|s: &mut PaletteView, tx: &mut Tx| {
                    s.modal = None;
                    s.focus_after_modal(tx);
                });
            if let Some(current) = current {
                dialog = dialog.child(
                    row()
                        .gap(ui::sp(8.0))
                        .items_center()
                        .child(text("Current:").font(k.ty.ui).color(k.c.text_muted))
                        .child(super::widgets::kbd_chip(current, k)),
                );
            }
            if let Some(conflict) = conflict {
                dialog = dialog.child(
                    Callout::danger()
                        .title(conflict)
                        .build(k),
                );
            }
            dialog.child(
                text("Enter saves automatically · Backspace clears · Esc cancels")
                    .font(k.ty.small)
                    .color(k.c.text_muted),
            )
        }
        ModalState::AliasInput {
            preference_key,
            title,
        } => {
            let current = s.core.settings.aliases.get(&preference_key).cloned();
            let mut dialog = Dialog::new("alias-input-dialog", format!("Set Alias — {title}"))
                .open(true)
                .description("Type a short keyword and press Enter")
                .fit()
                .width(420.0)
                .close_button(false)
                .click_outside(false)
                .on_close_tx(|s: &mut PaletteView, tx: &mut Tx| {
                    s.modal = None;
                    s.focus_after_modal(tx);
                });
            if let Some(current) = current {
                dialog = dialog.child(
                    text(format!("Current alias: {current}"))
                        .font(k.ty.small)
                        .color(k.c.text_muted),
                );
            }
            dialog
                .child(
                    TextInput::new(&s.alias_input)
                        .label("Alias")
                        .placeholder("Type an alias…")
                        .width(None)
                        .on_edit(|s: &mut PaletteView| &mut s.alias_input)
                        .build(k)
                        .key("alias-input"),
                )
                .child(text("Esc cancels").font(k.ty.small).color(k.c.text_muted))
        }
        ModalState::ClipboardRename { id, title } => {
            let current = s
                .core
                .clipboard
                .get(&id)
                .and_then(|item| item.custom_name.clone());
            let mut dialog = Dialog::new(
                "clipboard-rename-dialog",
                format!("Rename Entry — {title}"),
            )
            .open(true)
            .description("Type a name and press Enter")
            .fit()
            .width(420.0)
            .close_button(false)
            .click_outside(false)
            .on_close_tx(|s: &mut PaletteView, tx: &mut Tx| {
                s.modal = None;
                s.focus_after_modal(tx);
            });
            if let Some(current) = current {
                dialog = dialog.child(
                    text(format!("Current name: {current}"))
                        .font(k.ty.small)
                        .color(k.c.text_muted),
                );
            }
            dialog
                .child(
                    TextInput::new(&s.clipboard_rename_input)
                        .label("Name")
                        .placeholder("Type a name for this entry…")
                        .width(None)
                        .on_edit(|s: &mut PaletteView| &mut s.clipboard_rename_input)
                        .build(k)
                        .key("clipboard-rename-input"),
                )
                .child(text("Esc cancels").font(k.ty.small).color(k.c.text_muted))
        }
        ModalState::FileRename {
            path: _,
            title,
            error,
        } => {
            let mut dialog = Dialog::new("file-rename-dialog", format!("Rename — {title}"))
                .open(true)
                .description("Type a new name and press Enter")
                .fit()
                .width(420.0)
                .close_button(false)
                .click_outside(false)
                .on_close_tx(|s: &mut PaletteView, tx: &mut Tx| {
                    s.modal = None;
                    s.focus_after_modal(tx);
                });
            if let Some(error) = error {
                dialog = dialog.child(Callout::danger().title(error).build(k));
            }
            dialog
                .child(
                    TextInput::new(&s.file_rename_input)
                        .label("Name")
                        .placeholder("Type a new name…")
                        .width(None)
                        .on_edit(|s: &mut PaletteView| &mut s.file_rename_input)
                        .on_change(super::on_file_rename_change)
                        .build(k)
                        .key("file-rename-input"),
                )
                .child(text("Enter confirms · Esc cancels").font(k.ty.small).color(k.c.text_muted))
        }
        ModalState::RecycleConfirm { title, .. } => {
            let target = crate::core::file_actions::trash_label();
            Dialog::new("recycle-confirm-dialog", format!("Move to {target}?"))
                .open(true)
                .description(format!("This moves the item to {target} (recoverable)"))
                .fit()
                .width(420.0)
                .close_button(false)
                .click_outside(false)
                .on_close_tx(|s: &mut PaletteView, tx: &mut Tx| {
                    s.modal = None;
                    s.focus_after_modal(tx);
                })
                .child(
                    text(title.clone())
                        .font(k.ty.ui_medium)
                        .color(k.c.danger.fg)
                        .truncate(),
                )
                .child(
                    Callout::danger()
                        .title(format!("'{title}' will be moved to {target}, not permanently deleted"))
                        .build(k),
                )
                .child(
                    text("Enter confirms · Esc cancels")
                        .font(k.ty.small)
                        .color(k.c.text_muted),
                )
        }
        ModalState::CalculatorHistory { selected } => {
            let entries = &s.core.calculator_history.entries;
            let mut list = col()
                .key("calc-history-list")
                .gap(ui::sp(2.0))
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec::default());
            if entries.is_empty() {
                list = list.child(
                    el()
                        .padding(ui::sp(16.0))
                        .child(
                            text("No calculations yet")
                                .font(k.ty.ui)
                                .color(k.c.text_muted),
                        ),
                );
            } else {
                for (index, entry) in entries.iter().enumerate() {
                    let active = index == selected;
                    let expression = entry.expression.clone();
                    let answer = entry.answer.clone();
                    let muted = k.c.text_muted;
                    let answer_font = k.ty.ui_medium;
                    list = list.child(
                        ListRow::new(entry.answer.clone())
                            .key(format!("calc-history-row-{index}"))
                            .selected(active)
                            .title_with(move |font, ink| {
                                row()
                                    .grow(1.0)
                                    .min_w(0.0)
                                    .gap(ui::sp(12.0))
                                    .child(
                                        text(expression.clone())
                                            .font(font)
                                            .color(muted)
                                            .grow(1.0)
                                            .min_w(0.0)
                                            .truncate(),
                                    )
                                    .child(
                                        text(answer.clone())
                                            .font(answer_font)
                                            .color(ink),
                                    )
                            })
                            .on_press(move |s: &mut PaletteView, tx: &mut Tx| {
                                if let Some(ModalState::CalculatorHistory { selected }) =
                                    s.modal.as_mut()
                                {
                                    *selected = index;
                                }
                                s.confirm_calculator_history(tx);
                            })
                            .build(k),
                    );
                }
            }
            Dialog::new("calculator-history-dialog", "Calculator History")
                .open(true)
                .description(format!("{} entries", entries.len()))
                .width(560.0)
                .height(460.0)
                .close_button(false)
                .click_outside(false)
                .on_close_tx(|s: &mut PaletteView, tx: &mut Tx| {
                    s.modal = None;
                    s.focus_after_modal(tx);
                })
                .child(list)
                .child(
                    text("Enter copies · Ctrl+Enter puts answer in search · Delete removes · Ctrl+Shift+X clears · Esc closes")
                        .font(k.ty.small)
                        .color(k.c.text_muted),
                )
        }
    };
    dialog.build(k, layer);
}

