use rune::{El, ScrollSpec, Tx, col, text};
use rune_kit::{Badge, BadgeVariant, ControlSize, ListRow};

use crate::app::now_secs;
use crate::core::{ActionCommand, EntryKind, Icon as CoreIcon};
use crate::ui;

use super::super::PaletteView;
use super::widgets::{
    button_el, entry_icon, inline_icon, kbd_chip, search_box, switch,
};

fn on_settings_search_change(s: &mut PaletteView, tx: &mut Tx) {
    s.settings_query = s.settings_search_input.text.clone();
    s.settings_selected = 0;
    s.open_select = None;
    s.refresh_settings_entries();
    if s.settings_tab == crate::core::SettingsTab::Applications {
        tx.scroll_into_view("app-settings-row-0");
    } else {
        tx.scroll_into_view("settings-entry-0");
    }
}

pub(super) fn render_settings_shortcuts(s: &PaletteView) -> El {
    let k = &s.kit;
    let mut rows = col().padding(ui::sp(4.0)).gap(ui::sp(2.0));
    for (index, entry) in s.settings_entries.iter().enumerate() {
        let selected = index == s.settings_selected;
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
        let preference_key = entry.preference_key.clone();
        let title = entry.name.clone();
        let entry_id = entry.id.clone();

        let mut list_row = ListRow::new(entry.name.clone())
            .key(format!("settings-entry-{index}"))
            .selected(selected)
            .leading(entry_icon(s, entry, k))
            .control_size(ControlSize::Large)
            .on_press(move |s: &mut PaletteView, tx: &mut Tx| {
                s.settings_selected = index;
                let action = ActionCommand::OpenEntry(entry_id.clone());
                let now = now_secs();
                let effects = s.core.execute(&action, "", now);
                s.apply_effects(effects, tx);
            });

        let key = preference_key.clone();
        let name = title.clone();
        if let Some(alias) = alias {
            list_row = list_row.trailing(button_el(
                format!("alias-button-{index}"),
                alias,
                Some(CoreIcon::Tag),
                false,
                false,
                k,
                move |s: &mut PaletteView, tx: &mut Tx| {
                    s.execute_action(
                        ActionCommand::SetAlias {
                            preference_key: key.clone(),
                            title: name.clone(),
                        },
                        tx,
                    );
                },
            ));
            let key_clear = preference_key.clone();
            list_row = list_row.trailing(button_el(
                format!("clear-alias-{index}"),
                "",
                Some(CoreIcon::X),
                false,
                true,
                k,
                move |s: &mut PaletteView, tx: &mut Tx| {
                    let now = now_secs();
                    let effects = s.core.execute(
                        &ActionCommand::ClearAlias {
                            preference_key: key_clear.clone(),
                        },
                        "",
                        now,
                    );
                    s.apply_effects(effects, tx);
                },
            ));
        } else {
            let key = preference_key.clone();
            let name = title.clone();
            list_row = list_row.trailing(button_el(
                format!("set-alias-{index}"),
                "Set Alias",
                Some(CoreIcon::Tag),
                false,
                false,
                k,
                move |s: &mut PaletteView, tx: &mut Tx| {
                    s.execute_action(
                        ActionCommand::SetAlias {
                            preference_key: key.clone(),
                            title: name.clone(),
                        },
                        tx,
                    );
                },
            ));
        }

        if let Some(hotkey) = hotkey {
            let key = preference_key.clone();
            let name = title.clone();
            list_row = list_row.trailing(button_el(
                format!("hotkey-button-{index}"),
                hotkey,
                Some(CoreIcon::Keyboard),
                false,
                false,
                k,
                move |s: &mut PaletteView, tx: &mut Tx| {
                    s.execute_action(
                        ActionCommand::SetHotkey {
                            preference_key: key.clone(),
                            title: name.clone(),
                        },
                        tx,
                    );
                },
            ));
            let key_clear = preference_key.clone();
            list_row = list_row.trailing(button_el(
                format!("clear-hotkey-{index}"),
                "",
                Some(CoreIcon::X),
                false,
                true,
                k,
                move |s: &mut PaletteView, tx: &mut Tx| {
                    let now = now_secs();
                    let effects = s.core.execute(
                        &ActionCommand::ClearHotkey {
                            preference_key: key_clear.clone(),
                        },
                        "",
                        now,
                    );
                    s.apply_effects(effects, tx);
                },
            ));
        } else {
            let key = preference_key.clone();
            let name = title.clone();
            list_row = list_row.trailing(button_el(
                format!("set-hotkey-{index}"),
                "Set Hotkey",
                Some(CoreIcon::Keyboard),
                false,
                false,
                k,
                move |s: &mut PaletteView, tx: &mut Tx| {
                    s.execute_action(
                        ActionCommand::SetHotkey {
                            preference_key: key.clone(),
                            title: name.clone(),
                        },
                        tx,
                    );
                },
            ));
        }
        rows = rows.child(list_row.build(k));
    }
    if s.settings_entries.is_empty() {
        rows = rows.child(
            col()
                .center()
                .gap(ui::sp(8.0))
                .padding(ui::sp(16.0))
                .child(inline_icon(CoreIcon::Search, k.c.text_faint))
                .child(
                    text("No entries match your search")
                        .font(k.ty.ui)
                        .color(k.c.text_muted),
                ),
        );
    }

    col()
        .key("settings-shortcuts")
        .grow(1.0)
        .min_h(0.0)
        .gap(ui::sp(12.0))
        .px(ui::sp(16.0))
        .pb(ui::sp(24.0))
        .child(search_box(
            s,
            "Search commands and applications…",
            on_settings_search_change,
            k,
        ))
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .radius(k.radius.md)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_base)
                .clip_rounded(k.radius.md)
                .child(
                    col()
                        .key("settings-list")
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(ScrollSpec::default())
                        .child(rows),
                ),
        )
}

pub(super) fn render_settings_applications(s: &PaletteView) -> El {
    let k = &s.kit;
    let mut rows = col().padding(ui::sp(4.0)).gap(ui::sp(2.0));
    for (index, entry) in s.settings_entries.iter().enumerate() {
        let selected = index == s.settings_selected;
        let preference_key = entry.preference_key.clone();
        let favorite = s.core.settings.is_favorite(&preference_key);
        let enabled = !s
            .core
            .settings
            .disabled_entries
            .contains(&preference_key)
            && !s
                .core
                .settings
                .disabled_kinds
                .contains(&EntryKind::Application);
        let hotkey = s
            .core
            .settings
            .entry_hotkeys
            .get(&preference_key)
            .map(|hotkey| hotkey.display());
        let alias = s
            .core
            .settings
            .aliases
            .get(&preference_key)
            .cloned();

        let mut list_row = ListRow::new(entry.name.clone())
            .key(format!("app-settings-row-{index}"))
            .selected(selected)
            .leading(entry_icon(s, entry, k))
            .control_size(ControlSize::Large)
            .on_press(move |s: &mut PaletteView, _tx: &mut Tx| {
                s.settings_selected = index;
            });
        if let Some(subtitle) = &entry.subtitle {
            list_row = list_row.description(subtitle.clone());
        }
        if let Some(alias) = alias {
            list_row = list_row.trailing_accessory(
                Badge::new(alias)
                    .variant(BadgeVariant::Accent)
                    .build(k),
            );
        }
        if let Some(hotkey) = hotkey {
            list_row = list_row.trailing_accessory(kbd_chip(hotkey, k));
        }
        let key_fav = preference_key.clone();
        list_row = list_row.trailing(button_el(
            format!("app-favorite-{index}"),
            "",
            Some(CoreIcon::Star),
            favorite,
            false,
            k,
            move |s: &mut PaletteView, tx: &mut Tx| {
                let now = now_secs();
                let effects = s.core.execute(
                    &ActionCommand::ToggleFavorite {
                        preference_key: key_fav.clone(),
                    },
                    "",
                    now,
                );
                s.apply_effects(effects, tx);
            },
        ));
        list_row = list_row.trailing(switch(
            format!("app-enabled-{index}"),
            &entry.name,
            enabled,
            k,
            move |s: &mut PaletteView, tx: &mut Tx| {
                let key = preference_key.clone();
                if s.core.settings.disabled_entries.contains(&key) {
                    s.core.settings.disabled_entries.remove(&key);
                } else {
                    s.core.settings.disabled_entries.insert(key);
                }
                s.core.save();
                s.reload_hotkeys(tx);
                s.refresh_results();
                s.refresh_settings_entries();
            },
        ));
        rows = rows.child(list_row.build(k));
    }
    if s.settings_entries.is_empty() {
        rows = rows.child(
            col()
                .center()
                .gap(ui::sp(8.0))
                .padding(ui::sp(16.0))
                .child(inline_icon(CoreIcon::Search, k.c.text_faint))
                .child(
                    text("No applications match your search")
                        .font(k.ty.ui)
                        .color(k.c.text_muted),
                ),
        );
    }

    col()
        .key("settings-applications")
        .grow(1.0)
        .min_h(0.0)
        .gap(ui::sp(12.0))
        .px(ui::sp(16.0))
        .pb(ui::sp(24.0))
        .child(search_box(
            s,
            "Search commands and applications…",
            on_settings_search_change,
            k,
        ))
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .radius(k.radius.md)
                .fill(k.c.layer_01)
                .border(1.0, k.c.border_base)
                .clip_rounded(k.radius.md)
                .child(
                    col()
                        .key("app-settings-list")
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(ScrollSpec::default())
                        .child(rows),
                ),
        )
}

