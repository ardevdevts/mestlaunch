use rune::{El, ScrollSpec, Tx, col};
use rune_kit::{Kit, ListRow, TextInput};

use crate::core::Icon as CoreIcon;
use crate::ui;

use super::super::PaletteView;
use super::super::settings_controls::SelectKind;
use super::widgets::{
    button_el, outline_button, settings_card_rows, settings_row_item,
    settings_row_with_leading, settings_section, settings_select_button, switch,
};

fn render_setting_switch(
    _s: &PaletteView,
    id: &'static str,
    title: &'static str,
    description: &'static str,
    checked: bool,
    k: &Kit,
    on_press: impl Fn(&mut PaletteView, &mut Tx) + 'static,
) -> El {
    settings_row_item(
        title,
        description,
        switch(id, title, checked, k, on_press),
        k,
    )
}

pub(in crate::palette) fn render_settings_clipboard(
    s: &PaletteView,
    layer: &mut Vec<El>,
) -> El {
    let k = &s.kit;
    let settings = &s.core.settings;
    let history_path = crate::storage::clipboard_path().display().to_string();

    let history_rows = vec![
        render_setting_switch(
            s,
            "clipboard-enabled",
            "Enable clipboard history",
            "Record copied text, links, emails, colors, images, and files",
            settings.clipboard_enabled,
            k,
            |s, tx| {
                let enabled = !s.core.settings.clipboard_enabled;
                s.set_clipboard_enabled(enabled, tx);
            },
        ),
        settings_row_item(
            "Keep history for",
            "Pinned entries are kept until you unpin or delete them",
            settings_select_button(
                s,
                SelectKind::ClipboardRetention,
                180.0,
                "Keep history for",
                false,
                k,
                layer,
            ),
            k,
        ),
        settings_row_item(
            "Max items",
            "Oldest unpinned entries are removed first",
            settings_select_button(
                s,
                SelectKind::ClipboardMaxItems,
                180.0,
                "Max items",
                false,
                k,
                layer,
            ),
            k,
        ),
        render_setting_switch(
            s,
            "clipboard-images",
            "Capture images",
            "Store copied images and screenshots with a preview",
            settings.clipboard_capture_images,
            k,
            |s, _tx| {
                let enabled = !s.core.settings.clipboard_capture_images;
                s.set_clipboard_capture_images(enabled);
            },
        ),
        render_setting_switch(
            s,
            "clipboard-confidential",
            "Ignore confidential content",
            "Skip clipboard content marked by password managers",
            settings.clipboard_ignore_confidential,
            k,
            |s, _tx| {
                let enabled = !s.core.settings.clipboard_ignore_confidential;
                s.set_clipboard_ignore_confidential(enabled);
            },
        ),
        render_setting_switch(
            s,
            "clipboard-plain",
            "Prefer pasting as plain text",
            "Strip rich formatting when pasting from history",
            settings.clipboard_prefer_plain_text,
            k,
            |s, _tx| {
                let enabled = !s.core.settings.clipboard_prefer_plain_text;
                s.set_clipboard_prefer_plain_text(enabled);
            },
        ),
        settings_row_item(
            "Primary action",
            "What pressing Enter does on a selected entry",
            settings_select_button(
                s,
                SelectKind::ClipboardPrimaryAction,
                200.0,
                "Primary action",
                false,
                k,
                layer,
            ),
            k,
        ),
    ];

    let ignore_input = TextInput::new(&s.clipboard_ignore_input)
        .label("Ignored app name")
        .placeholder("App name, e.g. KeePassXC")
        .width(Some(ui::sp(220.0)))
        .on_edit(|s: &mut PaletteView| &mut s.clipboard_ignore_input)
        .on_submit(|s: &mut PaletteView, _tx: &mut Tx| {
            s.add_ignored_app();
        })
        .build(k)
        .key("clipboard-ignore-input");
    let mut ignored_rows = vec![settings_row_with_leading(
        "Add ignored app",
        "Clipboard content copied from these apps is not recorded",
        vec![],
        vec![
            ignore_input,
            outline_button(
                "clipboard-add-ignored",
                "Add",
                None,
                false,
                k,
                |s, _tx| s.add_ignored_app(),
            ),
        ],
        k,
    )];
    if settings.clipboard_ignored_apps.is_empty() {
        ignored_rows.push(
            ListRow::new("No ignored apps yet")
                .control_size(rune_kit::ControlSize::Regular)
                .build(k),
        );
    } else {
        for (index, app) in settings.clipboard_ignored_apps.iter().enumerate() {
            let app_name = app.clone();
            ignored_rows.push(
                ListRow::new(app.clone())
                    .control_size(rune_kit::ControlSize::Large)
                    .trailing(button_el(
                        format!("ignored-app-remove-{index}"),
                        "",
                        Some(CoreIcon::X),
                        false,
                        true,
                        k,
                        move |s: &mut PaletteView, _tx: &mut Tx| {
                            s.remove_ignored_app(&app_name);
                        },
                    ))
                    .build(k),
            );
        }
    }

    let summary = format!(
        "{} items · {} pinned",
        s.core.clipboard.len(),
        s.core.clipboard.pinned_count()
    );
    let history_row = settings_row_with_leading(
        &summary,
        &history_path,
        vec![],
        vec![
            outline_button(
                "clipboard-reveal-history",
                "Show in Folder",
                Some(CoreIcon::FolderOpen),
                false,
                k,
                |s, tx| {
                    let path = crate::storage::clipboard_path();
                    let now = crate::app::now_secs();
                    let effects = s
                        .core
                        .execute(&crate::core::ActionCommand::RevealPath(path), "", now);
                    s.apply_effects(effects, tx);
                },
            ),
            outline_button(
                "clipboard-clear-history",
                "Clear History",
                Some(CoreIcon::Trash),
                false,
                k,
                |s, tx| s.clear_clipboard_from_settings(tx),
            ),
        ],
        k,
    );

    let inner = col()
        .w_full()
        .max_w(ui::sp(760.0))
        .gap(ui::sp(12.0))
        .child(settings_section(
            CoreIcon::Clipboard,
            "Clipboard History",
            settings_card_rows(history_rows, k),
            k,
        ))
        .child(settings_section(
            CoreIcon::EyeOff,
            "Ignored apps",
            settings_card_rows(ignored_rows, k),
            k,
        ))
        .child(settings_section(
            CoreIcon::Eraser,
            "History",
            settings_card_rows(vec![history_row], k),
            k,
        ));

    col()
        .key("settings-clipboard")
        .grow(1.0)
        .min_h(0.0)
        .px(ui::sp(16.0))
        .pb(ui::sp(24.0))
        .scroll(ScrollSpec::default())
        .child(inner)
}

