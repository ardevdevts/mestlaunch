use rune::{El, ScrollSpec, SurfaceFit, Transition, Tx, col, el, row, text};
use rune_kit::{
    Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, ListRow, Select,
    SelectAppearance, TextInput,
};

use crate::core::clipboard::{
    color_hex, file_name, fit_dimensions, parse_color, ClipboardFilter, ClipboardItem,
    ClipboardKind,
};
use crate::core::Icon as CoreIcon;
use crate::platform;
use crate::ui::{self, HEADER_HEIGHT, RADIUS_SM};

use super::super::{ClipboardRow, PaletteView};
use super::widgets::{
    clipboard_filter_title, clipboard_info_row, clipboard_row_icon, mono_core_icon, panel_icon,
};

pub(super) fn render_clipboard_header(s: &PaletteView, layer: &mut Vec<El>) -> El {
    let k = &s.kit;
    let back = IconButton::new(ui::mono_icon(CoreIcon::ChevronLeft))
        .variant(IconButtonVariant::Outline)
        .control_size(ControlSize::Regular)
        .label("Back")
        .on_press(|s: &mut PaletteView, tx: &mut Tx| {
            s.close_clipboard_view(tx);
        })
        .build(k)
        .key("clipboard-back")
        .no_window_drag();
    let search = TextInput::new(&s.search_input)
        .label("Filter clipboard entries")
        .placeholder("Type to filter entries...")
        .plain()
        .leading_icon(&k.glyph.search)
        .height(ui::sp(40.0))
        .width(None)
        .on_edit(|s: &mut PaletteView| &mut s.search_input)
        .on_change(super::on_search_change)
        .build(k)
        .key("search-input");
    let labels: Vec<String> = ClipboardFilter::ALL
        .iter()
        .map(|filter| clipboard_filter_title(*filter).to_string())
        .collect();
    let highlighted = ClipboardFilter::ALL
        .get(s.clipboard_filter_selected)
        .copied()
        .unwrap_or(ClipboardFilter::All);
    let filter_select = Select::new("clipboard-filter", &labels)
        .current(Some(clipboard_filter_title(s.clipboard_filter)))
        .highlighted(Some(clipboard_filter_title(highlighted)))
        .label("Clipboard filter")
        .appearance(SelectAppearance::Field)
        .width(ui::sp(150.0))
        .open(s.clipboard_filter_open)
        .on_toggle_tx(|s: &mut PaletteView, _tx: &mut Tx| {
            s.toggle_clipboard_filter_dropdown();
        })
        .on_close_tx(|s: &mut PaletteView, _tx: &mut Tx| {
            s.clipboard_filter_open = false;
        })
        .on_choose(|s: &mut PaletteView, value: &str, _tx: &mut Tx| {
            if let Some(filter) = ClipboardFilter::ALL
                .iter()
                .copied()
                .find(|filter| clipboard_filter_title(*filter) == value)
            {
                s.set_clipboard_filter(filter);
            }
        })
        .build(k, layer);
    row()
        .key("clipboard-header")
        .items_center()
        .gap(ui::sp(8.0))
        .h(ui::sp(HEADER_HEIGHT))
        .px(ui::sp(12.0))
        .border_sides([0.0, 0.0, ui::sp(1.0), 0.0], k.c.border_base)
        .window_drag_thresholded()
        .child(back)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .no_window_drag()
                .child(search),
        )
        .child(
            row()
                .no_window_drag()
                .child(filter_select),
        )
        .transition(
            Transition::offset(ui::sp(6.0), 0.0).combined(Transition::opacity()),
        )
        .transition_motion(k.motion.control, k.motion.control)
}


pub(super) fn render_clipboard_body(s: &PaletteView) -> El {
    row()
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .clip_rounded(0.0)
        .child(render_clipboard_list(s))
        .child(render_clipboard_preview(s))
}

fn render_clipboard_list(s: &PaletteView) -> El {
    let k = &s.kit;
    if s.clipboard_items.is_empty() {
        let empty_title = if s.query.trim().is_empty() && s.clipboard_filter == ClipboardFilter::All
        {
            "No clipboard history yet"
        } else {
            "No matching clipboard items"
        };
        return col()
            .w(ui::sp(300.0))
            .h_full()
            .center()
            .gap(ui::sp(8.0))
            .padding(ui::sp(16.0))
            .border_sides([0.0, ui::sp(1.0), 0.0, 0.0], k.c.border_base)
            .child(panel_icon(CoreIcon::ClipboardList, k))
            .child(text(empty_title).font(k.ty.ui).color(k.c.text_muted))
            .child(
                text("Copy text, links, images, or files and they'll appear here.")
                    .font(k.ty.small)
                    .color(k.c.text_faint),
            );
    }
    let mut list = col()
        .key("clipboard-list")
        .w(ui::sp(300.0))
        .h_full()
        .min_h(0.0)
        .px(ui::sp(6.0))
        .py(ui::sp(6.0))
        .gap(ui::sp(2.0))
        .scroll(ScrollSpec::default())
        .border_sides([0.0, ui::sp(1.0), 0.0, 0.0], k.c.border_base);
    for row_item in &s.clipboard_rows {
        match row_item {
            ClipboardRow::Header { title } => {
                list = list.child(
                    el()
                        .px(ui::sp(8.0))
                        .pt(ui::sp(10.0))
                        .pb(ui::sp(6.0))
                        .child(
                            text(*title)
                                .font(k.ty.small_medium)
                                .color(k.c.text_muted),
                        ),
                );
            }
            ClipboardRow::Item { index } => {
                let index = *index;
                let Some(item) = s.clipboard_items.get(index) else {
                    continue;
                };
                let selected = index == s.clipboard_selected;
                list = list.child(
                    ListRow::new(item.display_title())
                        .key(format!("clipboard-row-{index}"))
                        .selected(selected)
                        .leading(clipboard_row_icon(item, k))
                        .control_size(ControlSize::Regular)
                        .on_press(move |s: &mut PaletteView, tx: &mut Tx| {
                            s.clipboard_filter_open = false;
                            if s.clipboard_selected == index {
                                s.confirm_clipboard_selection(tx);
                            } else {
                                s.clipboard_selected = index;
                                s.load_clipboard_preview_image();
                                tx.scroll_into_view(format!("clipboard-row-{index}"));
                            }
                        })
                        .build(k),
                );
            }
        }
    }
    list
}

fn render_clipboard_preview(s: &PaletteView) -> El {
    let k = &s.kit;
    let Some(item) = s.clipboard_items.get(s.clipboard_selected) else {
        return col()
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .h_full()
            .center()
            .gap(ui::sp(8.0))
            .padding(ui::sp(16.0))
            .child(panel_icon(CoreIcon::Clipboard, k))
            .child(
                text("Select an item to preview")
                    .font(k.ty.ui)
                    .color(k.c.text_muted),
            );
    };
    let content = match item.kind {
        ClipboardKind::Image => render_image_preview(s, item, k),
        ClipboardKind::Files => render_files_preview(item, k),
        ClipboardKind::Color => render_color_preview(item, k),
        _ => render_text_preview(item, k),
    };
    let source_app = item
        .source_app
        .clone()
        .filter(|app| !app.trim().is_empty())
        .unwrap_or_else(|| "Unknown".to_string());
    let first_copied = if item.first_copied_at > 0.0 {
        item.first_copied_at
    } else {
        item.captured_at
    };
    let primary_label = s.core.settings.clipboard_primary_action.label();
    let primary_button = Button::new(primary_label)
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Regular)
        .on_press(|s: &mut PaletteView, tx: &mut Tx| {
            s.confirm_clipboard_selection(tx);
        })
        .build(k)
        .key("clipboard-primary-action");
    let more_button = IconButton::new(ui::mono_icon(CoreIcon::ChevronRight))
        .variant(IconButtonVariant::Outline)
        .control_size(ControlSize::Regular)
        .label("More actions")
        .on_press(|s: &mut PaletteView, tx: &mut Tx| {
            s.open_clipboard_action_panel(tx);
        })
        .build(k)
        .key("clipboard-primary-actions");

    col()
        .key(format!("clipboard-preview-{}", item.id))
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .h_full()
        .transition(
            Transition::offset(0.0, ui::sp(4.0)).combined(Transition::opacity()),
        )
        .transition_motion(k.motion.control, k.motion.control)
        .child(
            el()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .padding(ui::sp(16.0))
                .clip_rounded(0.0)
                .child(content),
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
                .child(clipboard_info_row(
                    "Application",
                    row()
                        .items_center()
                        .gap(ui::sp(8.0))
                        .child(
                            el()
                                .center()
                                .size(ui::sp(16.0), ui::sp(16.0))
                                .radius(ui::sp(RADIUS_SM))
                                .fill(k.c.layer_02)
                                .child(mono_core_icon(CoreIcon::App, 10.0, k.c.text_muted)),
                        )
                        .child(text(source_app).font(k.ty.ui).color(k.c.text_base)),
                    k,
                ))
                .child(clipboard_info_row(
                    "Content type",
                    text(item.kind_label())
                        .font(k.ty.ui)
                        .color(k.c.text_base),
                    k,
                ))
                .child(clipboard_info_row(
                    "Times copied",
                    text(item.copy_count.max(1).to_string())
                        .font(k.ty.ui)
                        .color(k.c.text_base),
                    k,
                ))
                .child(clipboard_info_row(
                    "Last copied",
                    text(platform::format_local_datetime(item.captured_at))
                        .font(k.ty.ui)
                        .color(k.c.text_base),
                    k,
                ))
                .child(clipboard_info_row(
                    "First copied",
                    text(platform::format_local_datetime(first_copied))
                        .font(k.ty.ui)
                        .color(k.c.text_base),
                    k,
                )),
        )
        .child(
            row()
                .justify_end()
                .gap(ui::sp(6.0))
                .px(ui::sp(16.0))
                .pb(ui::sp(12.0))
                .pt(ui::sp(8.0))
                .child(primary_button)
                .child(more_button),
        )
}


fn render_text_preview(item: &ClipboardItem, k: &Kit) -> El {
    let text_value = item.text.clone().unwrap_or_default();
    let preview = crate::core::clipboard::truncate_chars(&text_value, 20_000);
    let color = if item.kind == ClipboardKind::Link {
        k.c.text_accent
    } else {
        k.c.text_base
    };
    col()
        .key("clipboard-preview-scroll")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(text(preview).font(k.ty.ui).color(color).wrap())
}

fn render_color_preview(item: &ClipboardItem, k: &Kit) -> El {
    let text_value = item.text.clone().unwrap_or_default();
    let mut content = col().w_full().h_full().gap(ui::sp(12.0)).center();
    if let Some(rgb) = parse_color(&text_value) {
        content = content
            .child(
                el()
                    .size(ui::sp(84.0), ui::sp(84.0))
                    .radius(ui::sp(42.0))
                    .fill(rune::Color::srgb(rgb))
                    .border(ui::sp(1.0), k.c.border_base),
            )
            .child(
                text(color_hex(rgb))
                    .font(k.ty.body_medium)
                    .color(k.c.text_base),
            );
    } else {
        content = content.child(
            text(text_value)
                .font(k.ty.ui)
                .color(k.c.text_base)
                .wrap(),
        );
    }
    content
}

fn render_image_preview(s: &PaletteView, item: &ClipboardItem, k: &Kit) -> El {
    let Some((id, pixels)) = &s.clipboard_preview_image else {
        return col().w_full().h_full().center().child(
            text("Image preview unavailable")
                .font(k.ty.ui)
                .color(k.c.text_muted),
        );
    };
    if id != &item.id {
        return col().w_full().h_full().center().child(
            text("Loading preview…")
                .font(k.ty.ui)
                .color(k.c.text_muted),
        );
    }
    let (width, height) = fit_dimensions(item.image_width, item.image_height, 420.0, 260.0);
    col().w_full().h_full().center().child(
        el()
            .w(ui::sp(width.max(1.0)))
            .h(ui::sp(height.max(1.0)))
            .radius(k.radius.md)
            .border(ui::sp(1.0), k.c.border_base)
            .pixels_fit(pixels, SurfaceFit::Fit),
    )
}

fn render_files_preview(item: &ClipboardItem, k: &Kit) -> El {
    let mut rows = col().gap(ui::sp(4.0));
    for (index, file) in item.files.iter().enumerate() {
        let name = file_name(file);
        let parent = std::path::Path::new(file)
            .parent()
            .map(|parent| parent.display().to_string())
            .unwrap_or_default();
        rows = rows.child(
            ListRow::new(name)
                .key(format!("clipboard-file-{index}"))
                .description(parent)
                .leading(panel_icon(CoreIcon::FileText, k))
                .control_size(ControlSize::Large)
                .build(k),
        );
    }
    col()
        .key("clipboard-files-scroll")
        .w_full()
        .h_full()
        .gap(ui::sp(4.0))
        .scroll(ScrollSpec::default())
        .child(rows)
}

