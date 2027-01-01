use std::sync::Arc;

use rune::{Color, El, GrowthSpec, ScrollSpec, TextStyle, Transition, Tx, col, row, text};
use rune_kit::{
    ControlSize, IconButton, IconButtonVariant, Kit, Select, SelectAppearance, TextInput,
};

use crate::core::Icon as CoreIcon;
use crate::core::settings::EmojiSkinTone;
use crate::features::emoji::EmojiFilter;
use crate::ui::{self, FOOTER_HEIGHT, HEADER_HEIGHT};

use super::super::emoji::{
    EMOJI_CELL_HEIGHT, EMOJI_GRID_GAP, EMOJI_GRID_PADDING, EMOJI_SECTION_HEADER_HEIGHT,
    EmojiGridRow, emoji_columns_for_width,
};
use super::super::{EmojiItem, PaletteView};
use super::widgets::panel_icon;

pub(super) fn render_emoji_header(s: &PaletteView, layer: &mut Vec<El>) -> El {
    let k = &s.kit;
    let back = IconButton::new(ui::mono_icon(CoreIcon::ChevronLeft))
        .variant(IconButtonVariant::Outline)
        .control_size(ControlSize::Regular)
        .label("Back")
        .on_press(|s: &mut PaletteView, tx: &mut Tx| {
            s.close_emoji_view(tx);
        })
        .build(k)
        .key("emoji-back");
    let search = TextInput::new(&s.search_input)
        .label("Search emoji")
        .placeholder("Search emoji by name, keyword, or :shortcode:…")
        .plain()
        .leading_icon(&k.glyph.search)
        .height(ui::sp(40.0))
        .width(None)
        .on_edit(|s: &mut PaletteView| &mut s.search_input)
        .on_change(super::on_search_change)
        .build(k)
        .key("search-input");

    let filter_labels: Vec<String> = EmojiFilter::ALL
        .iter()
        .map(|filter| filter.title().to_string())
        .collect();
    let highlighted_filter = EmojiFilter::ALL
        .get(s.emoji_filter_selected)
        .copied()
        .unwrap_or(EmojiFilter::All);
    let filter_select = Select::new("emoji-filter", &filter_labels)
        .current(Some(s.emoji_filter.title()))
        .highlighted(Some(highlighted_filter.title()))
        .label("Emoji category")
        .appearance(SelectAppearance::Field)
        .width(ui::sp(172.0))
        .open(s.emoji_filter_open)
        .on_toggle_tx(|s: &mut PaletteView, _tx: &mut Tx| {
            s.toggle_emoji_filter_dropdown();
        })
        .on_close_tx(|s: &mut PaletteView, _tx: &mut Tx| {
            s.emoji_filter_open = false;
        })
        .on_choose(|s: &mut PaletteView, value: &str, _tx: &mut Tx| {
            if let Some(filter) = EmojiFilter::ALL
                .iter()
                .copied()
                .find(|filter| filter.title() == value)
            {
                s.set_emoji_filter(filter);
            }
        })
        .build(k, layer);

    let skin_labels: Vec<String> = EmojiSkinTone::ALL
        .iter()
        .map(|tone| tone.display_label().to_string())
        .collect();
    let highlighted_skin = EmojiSkinTone::ALL
        .get(s.emoji_skin_selected)
        .copied()
        .unwrap_or_default();
    let skin_select = Select::new("emoji-skin", &skin_labels)
        .current(Some(s.core.settings.emoji_skin_tone.display_label()))
        .highlighted(Some(highlighted_skin.display_label()))
        .label("Skin tone")
        .appearance(SelectAppearance::Field)
        .width(ui::sp(148.0))
        .open(s.emoji_skin_open)
        .on_toggle_tx(|s: &mut PaletteView, _tx: &mut Tx| {
            s.toggle_emoji_skin_dropdown();
        })
        .on_close_tx(|s: &mut PaletteView, _tx: &mut Tx| {
            s.emoji_skin_open = false;
        })
        .on_choose(|s: &mut PaletteView, value: &str, tx: &mut Tx| {
            if let Some(index) = EmojiSkinTone::ALL
                .iter()
                .position(|tone| tone.display_label() == value)
            {
                s.emoji_skin_selected = index;
                s.apply_emoji_skin_selection(tx);
            }
        })
        .build(k, layer);

    row()
        .key("emoji-header")
        .items_center()
        .gap(ui::sp(8.0))
        .h(ui::sp(HEADER_HEIGHT))
        .px(ui::sp(12.0))
        .border_sides([0.0, 0.0, ui::sp(1.0), 0.0], k.c.border_base)
        .window_drag_thresholded()
        .child(back)
        .child(row().grow(1.0).min_w(0.0).child(search))
        .child(row().child(filter_select))
        .child(row().child(skin_select))
        .transition(Transition::offset(ui::sp(6.0), 0.0).combined(Transition::opacity()))
        .transition_motion(k.motion.control, k.motion.control)
}

pub(super) fn render_emoji_body(s: &PaletteView) -> El {
    let k = &s.kit;
    if s.emoji_items.is_empty() {
        let recent_empty = matches!(s.emoji_filter, EmojiFilter::Recent)
            && s.query.trim().is_empty()
            && s.core.emoji_history.is_empty();
        let (title, hint) = if recent_empty {
            (
                "No recently used emoji yet",
                "Paste or copy an emoji and it will appear here.",
            )
        } else {
            (
                "No emojis found",
                "Try another name, keyword, or :shortcode:.",
            )
        };
        return col()
            .key("emoji-empty")
            .grow(1.0)
            .min_h(0.0)
            .center()
            .gap(ui::sp(8.0))
            .padding(ui::sp(16.0))
            .child(panel_icon(CoreIcon::Smiley, k))
            .child(text(title).font(k.ty.ui).color(k.c.text_muted))
            .child(text(hint).font(k.ty.small).color(k.c.text_faint));
    }

    let window_width = ui::sp(s.core.settings.window_width);
    let columns = emoji_columns_for_width(window_width).max(1);
    let gap = ui::sp(EMOJI_GRID_GAP);
    let inner_width = (window_width - ui::sp(EMOJI_GRID_PADDING * 2.0)).max(1.0);
    let cell_width =
        ((inner_width - gap * (columns.saturating_sub(1) as f32)) / columns as f32).max(1.0);

    let rows = Arc::new(s.emoji_grid_rows());
    let row_count = rows.len();
    let rows_for_build = rows.clone();
    let rows_for_heights = rows.clone();
    let header_height = ui::sp(EMOJI_SECTION_HEADER_HEIGHT);
    let cells_row_height = ui::sp(EMOJI_CELL_HEIGHT + EMOJI_GRID_GAP);

    col()
        .key("emoji-grid")
        .w_full()
        .h_full()
        .px(ui::sp(EMOJI_GRID_PADDING))
        .pb(ui::sp(FOOTER_HEIGHT))
        .scroll(ScrollSpec::default())
        .child(
            col()
                .key("emoji-rows")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    row_count,
                    cells_row_height,
                    |_s: &PaletteView, index| format!("emoji-row-{index}").into(),
                    move |s: &PaletteView, index| {
                        let Some(row) = rows_for_build.get(index).copied() else {
                            return row();
                        };
                        match row {
                            EmojiGridRow::SectionHeader { title, len } => {
                                render_emoji_section_header(title, len, header_height, &s.kit)
                            }
                            EmojiGridRow::Cells { start, count } => render_emoji_cells_row(
                                s,
                                start,
                                count,
                                cell_width,
                                gap,
                                cells_row_height,
                                &s.kit,
                            ),
                        }
                    },
                )
                .virtual_row_heights(move |_s: &PaletteView, index| {
                    Some(match rows_for_heights.get(index).copied() {
                        Some(EmojiGridRow::SectionHeader { .. }) | None => header_height,
                        Some(EmojiGridRow::Cells { .. }) => cells_row_height,
                    })
                }),
        )
}

fn render_emoji_section_header(
    title: &'static str,
    len: usize,
    height: f32,
    k: &Kit,
) -> El {
    row()
        .w_full()
        .h(height)
        .items_center()
        .justify_between()
        .px(ui::sp(4.0))
        .child(
            text(title)
                .font(k.ty.small_medium)
                .color(k.c.text_muted),
        )
        .child(
            text(len.to_string())
                .font(k.ty.text_xsmall)
                .color(k.c.text_faint),
        )
}

fn render_emoji_cells_row(
    s: &PaletteView,
    start: usize,
    count: usize,
    cell_width: f32,
    gap: f32,
    height: f32,
    k: &Kit,
) -> El {
    let end = (start + count).min(s.emoji_items.len());
    let mut row_el = row().w_full().h(height).gap(gap).items_start();
    for index in start..end {
        let item = &s.emoji_items[index];
        row_el = row_el.child(render_emoji_cell(s, index, item, cell_width, k));
    }
    row_el
}

fn render_emoji_cell(s: &PaletteView, index: usize, item: &EmojiItem, width: f32, k: &Kit) -> El {
    let selected = index == s.emoji_selected;
    let glyph = item.glyph.to_string();
    let name = item.def().name;
    let glyph_style = TextStyle {
        size: k.ty.ui.size * 1.75,
        ..k.ty.ui
    };
    let fill = if selected {
        k.c.layer_02
    } else {
        Color::srgba(0x00000000)
    };
    let border = if selected {
        k.c.border_focus
    } else {
        Color::srgba(0x00000000)
    };
    col()
        .key(format!("emoji-cell-{index}"))
        .w(ui::sp(width))
        .h(ui::sp(EMOJI_CELL_HEIGHT))
        .center()
        .gap(ui::sp(2.0))
        .padding(ui::sp(4.0))
        .radius(k.radius.md)
        .fill(fill)
        .hover(k.c.layer_01)
        .border(ui::sp(1.0), border)
        .on_press(move |s: &mut PaletteView, tx: &mut Tx| {
            s.emoji_filter_open = false;
            s.emoji_skin_open = false;
            if s.emoji_selected == index {
                s.confirm_emoji_selection(tx);
            } else {
                s.emoji_selected = index;
                s.scroll_emoji_selection_into_view(tx);
            }
        })
        .child(text(glyph).font(glyph_style).color(k.c.text_base))
        .child(
            text(name)
                .font(k.ty.text_xsmall)
                .color(if selected {
                    k.c.text_base
                } else {
                    k.c.text_muted
                })
                .truncate()
                .w_full(),
        )
}
