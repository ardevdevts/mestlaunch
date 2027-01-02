use rune::{El, ScrollSpec, Tx, col, text};
use rune_kit::{ControlSize, ListRow, TextInput};

use crate::core::path::path_key;
use crate::core::Icon as CoreIcon;
use crate::ui;

use super::super::settings_files::parse_ignore_patterns;
use super::super::PaletteView;
use super::widgets::{
    button_el, outline_button, settings_card_rows, settings_row_item,
    settings_row_with_leading, settings_section, switch,
};

pub(in crate::palette) fn render_settings_files(
    s: &PaletteView,
    _layer: &mut Vec<El>,
) -> El {
    let k = &s.kit;
    let settings = &s.core.settings;
    let status = s.core.files_index().map(|index| index.status());
    let offline_scopes: Vec<&std::path::PathBuf> = status
        .as_ref()
        .map(|status| status.offline_scopes.iter().collect())
        .unwrap_or_default();

    let mut scope_rows = Vec::new();
    if settings.files_scopes.is_empty() {
        scope_rows.push(
            ListRow::new("No search scopes")
                .description("Add a folder to start indexing files")
                .control_size(ControlSize::Regular)
                .build(k)
                .key("files-scopes-empty"),
        );
    } else {
        for (index, scope) in settings.files_scopes.iter().enumerate() {
            let scope_key = path_key(scope);
            let offline = offline_scopes
                .iter()
                .any(|offline| path_key(offline) == scope_key);
            let description = if offline {
                "Disconnected — rescanned when reconnected"
            } else {
                "Indexed when available"
            };
            let mut row = ListRow::new(scope.display().to_string())
                .description(description)
                .control_size(ControlSize::Large);
            if offline {
                row = row.trailing(
                    text("Offline")
                        .font(k.ty.small)
                        .color(k.c.danger.fg),
                );
            }
            row = row.trailing(button_el(
                format!("files-scope-remove-{index}"),
                "",
                Some(CoreIcon::X),
                false,
                true,
                k,
                move |s: &mut PaletteView, tx: &mut Tx| s.remove_files_scope(index, tx),
            ));
            scope_rows.push(row.build(k).key(format!("files-scope-row-{index}")));
        }
    }
    scope_rows.push(settings_row_item(
        "Add search scope",
        "Choose a local or connected external folder",
        outline_button(
            "files-scope-add",
            "Add folder…",
            Some(CoreIcon::FolderOpen),
            false,
            k,
            |s, tx| s.add_files_scope(tx),
        ),
        k,
    ));

    let (status_title, status_description) = match status.as_ref() {
        Some(status) if status.indexing => (
            "Indexing files…".to_string(),
            format!(
                "{} {} indexed so far",
                status.records,
                if status.records == 1 { "file" } else { "files" }
            ),
        ),
        Some(status) if status.started => (
            format!(
                "Indexed {} {}{}",
                status.records,
                if status.records == 1 { "file" } else { "files" },
                if status.truncated {
                    " (memory-safe cap reached)"
                } else {
                    ""
                }
            ),
            match status.scanned_at {
                Some(timestamp) => format!(
                    "Last scan: {}",
                    crate::platform::format_local_datetime(timestamp as f64)
                ),
                None => "Waiting for first scan".to_string(),
            },
        ),
        _ => (
            "Index not started".to_string(),
            "Indexing starts on first file search, or use Index Files".to_string(),
        ),
    };
    let indexing = status.as_ref().is_some_and(|status| status.indexing);
    let index_rows = vec![
        ListRow::new(status_title)
            .description(status_description)
            .control_size(ControlSize::Large)
            .build(k)
            .key("files-index-status"),
        settings_row_with_leading(
            "Index controls",
            "Force a fresh scan or cancel an in-flight scan",
            vec![],
            vec![
                outline_button(
                    "files-index-now",
                    "Index Files",
                    Some(CoreIcon::RefreshCw),
                    false,
                    k,
                    |s, tx| s.execute_action(crate::core::ActionCommand::IndexFiles, tx),
                ),
                outline_button(
                    "files-index-stop",
                    "Stop Indexing",
                    Some(CoreIcon::X),
                    !indexing,
                    k,
                    |s, tx| s.execute_action(crate::core::ActionCommand::StopIndexing, tx),
                ),
            ],
            k,
        ),
    ];

    let ignore_input = TextInput::new(&s.files_ignore_input)
        .label("Ignore patterns")
        .placeholder("*.log, build/**")
        .width(Some(ui::sp(260.0)))
        .on_edit(|s: &mut PaletteView| &mut s.files_ignore_input)
        .on_submit(|s: &mut PaletteView, tx: &mut Tx| {
            let raw = s.files_ignore_input.text.clone();
            s.set_files_ignore_patterns(&raw, tx);
        })
        .build(k)
        .key("files-ignore-patterns-input");
    let ignore_dirty =
        parse_ignore_patterns(&s.files_ignore_input.text) != settings.files_ignore_patterns;
    let max_input = TextInput::new(&s.files_max_results_input)
        .label("Max results")
        .placeholder("10–200")
        .width(Some(ui::sp(110.0)))
        .on_edit(|s: &mut PaletteView| &mut s.files_max_results_input)
        .on_submit(|s: &mut PaletteView, tx: &mut Tx| {
            let raw = s.files_max_results_input.text.clone();
            s.set_files_max_results(&raw, tx);
        })
        .build(k)
        .key("files-max-results-input");
    let max_dirty =
        s.files_max_results_input.text.trim() != settings.files_max_results.to_string();
    let filter_rows = vec![
        settings_row_item(
            "Include Hidden Files",
            "Index hidden and system files in addition to visible ones",
            switch(
                "files-include-hidden",
                "Include Hidden Files",
                settings.files_include_hidden,
                k,
                |s, tx| {
                    let enabled = !s.core.settings.files_include_hidden;
                    s.set_files_include_hidden(enabled, tx);
                },
            ),
            k,
        ),
        settings_row_item(
            "Ignore Code & Data Files",
            "Skip source, config, and database files (*.ts, *.js, *.json, *.db, ...)",
            switch(
                "files-ignore-code-files",
                "Ignore Code & Data Files",
                settings.files_ignore_code_files,
                k,
                |s, tx| {
                    let enabled = !s.core.settings.files_ignore_code_files;
                    s.set_files_ignore_code_files(enabled, tx);
                },
            ),
            k,
        ),
        settings_row_item(
            "Ignore SDK Folders",
            "Skip installed toolkits like Android, Flutter, JDK, Dart, .NET, and Unity",
            switch(
                "files-ignore-sdk-folders",
                "Ignore SDK Folders",
                settings.files_ignore_sdk_folders,
                k,
                |s, tx| {
                    let enabled = !s.core.settings.files_ignore_sdk_folders;
                    s.set_files_ignore_sdk_folders(enabled, tx);
                },
            ),
            k,
        ),
        settings_row_with_leading(
            "Ignore patterns",
            "Comma or newline separated globs applied over built-in exclusions",
            vec![],
            vec![
                ignore_input,
                outline_button(
                    "files-ignore-patterns-apply",
                    "Apply",
                    None,
                    !ignore_dirty,
                    k,
                    |s, tx| {
                        let raw = s.files_ignore_input.text.clone();
                        s.set_files_ignore_patterns(&raw, tx);
                    },
                ),
            ],
            k,
        ),
        settings_row_item(
            "Reset to Defaults",
            "Restore the default scope, filters, and root search settings",
            outline_button(
                "files-reset",
                "Reset to Defaults",
                Some(CoreIcon::RotateCcw),
                false,
                k,
                |s, tx| s.reset_files_settings(tx),
            ),
            k,
        ),
    ];
    let root_rows = vec![
        settings_row_item(
            "Include Files in Root Search",
            "Show top file matches below apps and commands",
            switch(
                "files-inline-in-root",
                "Include Files in Root Search",
                settings.files_inline_in_root,
                k,
                |s, tx| {
                    let enabled = !s.core.settings.files_inline_in_root;
                    s.set_files_inline_in_root(enabled, tx);
                },
            ),
            k,
        ),
        settings_row_with_leading(
            "Max results",
            "Cap file results shown in the Files view (10–200)",
            vec![],
            vec![
                max_input,
                outline_button(
                    "files-max-results-apply",
                    "Apply",
                    None,
                    !max_dirty,
                    k,
                    |s, tx| {
                        let raw = s.files_max_results_input.text.clone();
                        s.set_files_max_results(&raw, tx);
                    },
                ),
            ],
            k,
        ),
    ];

    let inner = col()
        .w_full()
        .max_w(ui::sp(760.0))
        .gap(ui::sp(12.0))
        .child(settings_section(
            CoreIcon::Folder,
            "Search scopes",
            settings_card_rows(scope_rows, k),
            k,
        ))
        .child(settings_section(
            CoreIcon::RefreshCw,
            "Index",
            settings_card_rows(index_rows, k),
            k,
        ))
        .child(settings_section(
            CoreIcon::EyeOff,
            "Filters",
            settings_card_rows(filter_rows, k),
            k,
        ))
        .child(settings_section(
            CoreIcon::Search,
            "Root Search",
            settings_card_rows(root_rows, k),
            k,
        ));

    col()
        .key("settings-files")
        .grow(1.0)
        .min_h(0.0)
        .px(ui::sp(16.0))
        .pb(ui::sp(24.0))
        .scroll(ScrollSpec::default())
        .child(inner)
}
