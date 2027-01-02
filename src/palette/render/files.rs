use rune::{El, ScrollSpec, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, ListRow, TextInput};

use crate::core::Icon as CoreIcon;
use crate::platform;
use crate::ui::{self, RADIUS_MD, ColorIcon, HEADER_HEIGHT, color_icon_for};

use super::super::files::FilesEmptyState;
use super::super::{FileDetail, FileRow, PaletteView, decode_png_to_pixels};
use super::widgets::{color_icon, entry_icon_sized, kbd_symbol_chip, panel_icon, shortcut_symbol};

pub(super) fn render_files_header(s: &PaletteView) -> El {
    let k = &s.kit;
    let back = IconButton::new(ui::mono_icon(CoreIcon::ChevronLeft))
        .variant(IconButtonVariant::Outline)
        .control_size(ControlSize::Regular)
        .label("Back")
        .on_press(|s: &mut PaletteView, tx: &mut Tx| {
            s.close_files_view(tx);
        })
        .build(k)
        .key("files-back");
    let search = TextInput::new(&s.search_input)
        .label("Search files")
        .placeholder("Search files…")
        .plain()
        .leading_icon(&k.glyph.search)
        .height(ui::sp(40.0))
        .width(None)
        .on_edit(|s: &mut PaletteView| &mut s.search_input)
        .on_change(super::on_search_change)
        .build(k)
        .key("search-input");
    row()
        .key("files-header")
        .items_center()
        .gap(ui::sp(8.0))
        .h(ui::sp(HEADER_HEIGHT))
        .shrink_by(0.0)
        .px(ui::sp(12.0))
        .window_drag_thresholded()
        .border_sides([0.0, 0.0, ui::sp(1.0), 0.0], k.c.border_base)
        .child(back)
        .child(row().grow(1.0).min_w(0.0).child(search))
}

pub(super) fn render_files_body(s: &PaletteView, show_detail: bool) -> El {
    let mut body = row()
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .clip_rounded(0.0)
        .child(render_files_list(s));
    if show_detail {
        body = body.child(render_files_detail(s));
    }
    body
}

fn render_files_list(s: &PaletteView) -> El {
    let k = &s.kit;
    let mut list = col()
        .key("files-list")
        .w(ui::sp(300.0))
        .h_full()
        .min_h(0.0)
        .px(ui::sp(6.0))
        .py(ui::sp(6.0))
        .gap(ui::sp(2.0))
        .scroll(ScrollSpec::default())
        .border_sides([0.0, ui::sp(1.0), 0.0, 0.0], k.c.border_base);
    if let Some(empty_state) = s.files_empty_state() {
        return list.child(render_files_empty_state(empty_state, s.query.trim().is_empty(), k));
    }
    for (index, file) in s.files_rows.iter().enumerate() {
        let key = format!("files-row-{index}");
        let subtitle = file.entry.subtitle.clone().unwrap_or_default();
        let leading = files_row_icon(s, file);
        list = list.child(
            ListRow::new(file.entry.name.clone())
                .key(key)
                .selected(index == s.files_selected)
                .description(subtitle)
                .leading(leading)
                .control_size(ControlSize::Regular)
                .on_press(move |s: &mut PaletteView, tx: &mut Tx| {
                    if s.files_selected == index {
                        s.confirm_files_selection(tx);
                    } else {
                        s.set_files_selection(index, tx);
                    }
                })
                .build(k),
        );
    }
    list
}

fn render_files_empty_state(state: FilesEmptyState, empty_query: bool, k: &Kit) -> El {
    let (icon, title, subtitle) = match state {
        FilesEmptyState::NoScopes => (
            CoreIcon::FolderOpen,
            "Add folders to search",
            "Add search scopes in Settings → Files to start indexing.",
        ),
        FilesEmptyState::Indexing => (
            CoreIcon::RefreshCw,
            "Indexing files…",
            "Scanning your folders in the background.",
        ),
        FilesEmptyState::NoResults => (
            CoreIcon::Search,
            "No results",
            if empty_query {
                "No recently opened files or folders yet."
            } else {
                "No files match your search."
            },
        ),
    };
    col()
        .grow(1.0)
        .min_h(0.0)
        .center()
        .gap(ui::sp(8.0))
        .padding(ui::sp(16.0))
        .child(panel_icon(icon, k))
        .child(text(title).font(k.ty.ui).color(k.c.text_muted))
        .child(text(subtitle).font(k.ty.small).color(k.c.text_faint))
}

fn render_files_detail(s: &PaletteView) -> El {
    let k = &s.kit;
    let Some(detail) = &s.files_detail else {
        return col()
            .key("files-detail")
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .h_full()
            .center()
            .gap(ui::sp(8.0))
            .padding(ui::sp(16.0))
            .child(panel_icon(CoreIcon::Files, k))
            .child(
                text("Select a file to see details")
                    .font(k.ty.ui)
                    .color(k.c.text_muted),
            );
    };
    let size = if detail.is_dir {
        "—".to_string()
    } else {
        detail
            .size
            .map(format_bytes)
            .unwrap_or_else(|| "—".to_string())
    };
    let created = detail
        .created
        .map(|timestamp| platform::format_local_datetime(timestamp as f64))
        .unwrap_or_else(|| "—".to_string());
    let modified = detail
        .modified
        .map(|timestamp| platform::format_local_datetime(timestamp as f64))
        .unwrap_or_else(|| "—".to_string());

    col()
        .key("files-detail")
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .h_full()
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .padding(ui::sp(16.0))
                .gap(ui::sp(6.0))
                .child(
                    row()
                        .items_center()
                        .gap(ui::sp(10.0))
                        .child(files_detail_icon(s, detail))
                        .child(
                            text(detail.name.clone())
                                .font(k.ty.body_medium)
                                .color(k.c.text_base)
                                .wrap(),
                        ),
                )
                .child(
                    text(detail.path.display().to_string())
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .wrap(),
                ),
        )
        .child(
            el()
                .h(ui::sp(1.0))
                .mx(ui::sp(16.0))
                .fill(k.c.border_base),
        )
        .child(
            col()
                .gap(ui::sp(8.0))
                .px(ui::sp(16.0))
                .pt(ui::sp(12.0))
                .pb(ui::sp(8.0))
                .child(
                    text("Information")
                        .font(k.ty.small_medium)
                        .color(k.c.text_muted),
                )
                .child(detail_info_row("Kind", text(detail.kind.clone()).font(k.ty.ui).color(k.c.text_base), k))
                .child(detail_info_row("Size", text(size).font(k.ty.ui).color(k.c.text_base), k))
                .child(detail_info_row("Created", text(created).font(k.ty.ui).color(k.c.text_base), k))
                .child(detail_info_row("Modified", text(modified).font(k.ty.ui).color(k.c.text_base), k)),
        )
        .child(
            row()
                .justify_end()
                .px(ui::sp(16.0))
                .pt(ui::sp(8.0))
                .pb(ui::sp(12.0))
                .child(
                    Button::new("Open")
                        .variant(ButtonVariant::Outline)
                        .control_size(ControlSize::Regular)
                        .trailing(kbd_symbol_chip(shortcut_symbol("Enter"), k))
                        .on_press(|s: &mut PaletteView, tx: &mut Tx| {
                            s.confirm_files_selection(tx);
                        })
                        .build(k)
                        .key("files-primary-action"),
                ),
        )
}

fn detail_info_row(label: &str, value: El, k: &Kit) -> El {
    row()
        .items_center()
        .justify_between()
        .gap(ui::sp(12.0))
        .min_h(ui::sp(24.0))
        .child(text(label).font(k.ty.ui).color(k.c.text_muted))
        .child(value)
}

/// Row icon: decoded OS icon bytes when cached, otherwise the `ColorIcon`
/// glyph mapped from `Icon::Folder`/`FileText`/`Image`/`Files`.
fn files_row_icon(s: &PaletteView, file: &FileRow) -> El {
    entry_icon_sized(s, &file.entry, 18.0, &s.kit)
}

fn files_detail_icon(s: &PaletteView, detail: &FileDetail) -> El {
    if let Some(bytes) = s.files_row_icon_bytes(&detail.path) {
        if let Some(pixels) = decode_png_to_pixels(&bytes) {
            return el()
                .size(ui::sp(28.0), ui::sp(28.0))
                .radius(ui::sp(RADIUS_MD))
                .pixels(&pixels);
        }
    }
    let glyph = CoreIcon::file_glyph_icon(detail.is_dir, detail.extension.as_deref());
    color_icon(color_icon_for(glyph).unwrap_or(ColorIcon::Files), 28.0)
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
