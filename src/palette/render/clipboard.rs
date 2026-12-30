use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::input::Input;
use gpui_kit::component::label::Label;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::core::clipboard::{
    color_hex, file_name, fit_dimensions, parse_color, ClipboardFilter, ClipboardItem,
    ClipboardKind,
};
use crate::core::Icon as CoreIcon;
use crate::platform;
use crate::ui::{PaletteTheme, HEADER_HEIGHT, RADIUS_MD, RADIUS_SM, ROW_HEIGHT, sp};

use super::super::{ClipboardRow, PaletteView};
use super::widgets::{
    clipboard_filter_title, clipboard_info_row, clipboard_row_icon, inline_icon, panel_icon,
};

impl PaletteView {
    pub(super) fn render_clipboard_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        h_flex()
            .id("clipboard-header")
            .items_center()
            .gap_2()
            .h(sp(HEADER_HEIGHT))
            .px_4()
            .flex_shrink_0()
            .cursor(CursorStyle::OpenHand)
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, _| {
                this.window_drag_armed = !window.default_prevented();
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| {
                this.window_drag_armed = false;
            }))
            .on_mouse_down_out(cx.listener(|this, _, _, _| {
                this.window_drag_armed = false;
            }))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    this.window_drag_armed = false;
                    return;
                }
                if this.window_drag_armed {
                    this.begin_window_drag(window, cx);
                }
            }))
            .border_b_1()
            .border_color(theme.window_border)
            .child(
                div()
                    .id("clipboard-back")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(sp(26.))
                    .rounded_full()
                    .flex_shrink_0()
                    .cursor_pointer()
                    .bg(theme.search_bg)
                    .border_1()
                    .border_color(theme.search_border)
                    .hover(|style| style.bg(theme.row_hover))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_clipboard_view(window, cx);
                    }))
                    .child(inline_icon(IconName::ChevronLeft, theme.muted))
                    .test_support(),
            )
            .child(
                Input::new(&self.search_input)
                    .appearance(false)
                    .cleanable(false)
                    .flex_1(),
            )
            .child(
                h_flex()
                    .id("clipboard-filter-button")
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .w(sp(150.))
                    .px_3()
                    .py_2()
                    .rounded(sp(RADIUS_MD))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .bg(theme.search_bg)
                    .border_1()
                    .border_color(if self.clipboard_filter_open {
                        theme.accent
                    } else {
                        theme.search_border
                    })
                    .hover(|style| style.bg(theme.row_hover))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.toggle_clipboard_filter_dropdown(cx);
                    }))
                    .child(
                        Label::new(clipboard_filter_title(self.clipboard_filter))
                            .text_sm()
                            .text_color(theme.foreground),
                    )
                    .child(inline_icon(IconName::ChevronDown, theme.muted))
                    .test_support(),
            )
            .into_any_element()
    }

    pub(super) fn render_clipboard_filter_dropdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let mut items: Vec<AnyElement> = Vec::new();
        for (index, filter) in ClipboardFilter::ALL.iter().copied().enumerate() {
            let selected = index == self.clipboard_filter_selected;
            let active = filter == self.clipboard_filter;
            items.push(
                h_flex()
                    .id(("clipboard-filter-option", index))
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_2()
                    .rounded(sp(RADIUS_SM))
                    .cursor_pointer()
                    .whitespace_nowrap()
                    .when(selected, |this| this.bg(theme.row_selected))
                    .hover(|style| style.bg(theme.row_hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_clipboard_filter(filter, cx);
                    }))
                    .child(
                        Label::new(clipboard_filter_title(filter))
                            .text_sm()
                            .text_color(theme.foreground),
                    )
                    .when(active, |this| {
                        this.child(inline_icon(IconName::Check, theme.accent))
                    })
                    .test_support()
                    .into_any_element(),
            );
        }
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom_0()
            .child(
                div()
                    .id("clipboard-filter-backdrop")
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clipboard_filter_open = false;
                        cx.notify();
                    })),
            )
            .child(
                v_flex()
                    .id("clipboard-filter-dropdown")
                    .absolute()
                    .top(sp(HEADER_HEIGHT))
                    .right(sp(16.))
                    .w(sp(150.))
                    .p_1()
                    .gap_1()
                    .rounded(sp(RADIUS_MD))
                    .bg(theme.panel_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .shadow_lg()
                    .occlude()
                    .children(items)
                    .test_support(),
            )
            .into_any_element()
    }

    pub(super) fn render_clipboard_body(&self, cx: &mut Context<Self>) -> AnyElement {
        let list = self.render_clipboard_list(cx);
        let preview = self.render_clipboard_preview(cx);
        div()
            .relative()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(list)
            .child(preview)
            .into_any_element()
    }

    pub(super) fn render_clipboard_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        if self.clipboard_items.is_empty() {
            let empty_title = if self.query.trim().is_empty()
                && self.clipboard_filter == ClipboardFilter::All
            {
                "No clipboard history yet"
            } else {
                "No matching clipboard items"
            };
            return v_flex()
                .w(sp(300.))
                .flex_shrink_0()
                .h_full()
                .items_center()
                .justify_center()
                .gap_2()
                .p_4()
                .border_r_1()
                .border_color(theme.window_border)
                .child(panel_icon(CoreIcon::ClipboardList, &theme))
                .child(
                    Label::new(empty_title)
                        .text_sm()
                        .text_color(theme.muted),
                )
                .child(
                    Label::new("Copy text, links, images, or files and they'll appear here.")
                        .text_xs()
                        .text_color(theme.subtle),
                )
                .into_any_element();
        }
        let mut rows: Vec<AnyElement> = Vec::new();
        for row in &self.clipboard_rows {
            match row {
                ClipboardRow::Header { title } => {
                    rows.push(
                        div()
                            .px_2()
                            .pt_3()
                            .pb_2()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .text_xs()
                            .font_semibold()
                            .text_color(theme.muted)
                            .child(*title)
                            .into_any_element(),
                    );
                }
                ClipboardRow::Item { index } => {
                    let index = *index;
                    let Some(item) = self.clipboard_items.get(index) else {
                        continue;
                    };
                    let selected = index == self.clipboard_selected;
                    rows.push(
                        h_flex()
                            .id(("clipboard-row", index))
                            .items_center()
                            .gap_2()
                            .h(sp(ROW_HEIGHT))
                            .px_2()
                            .whitespace_nowrap()
                            .flex_shrink_0()
                            .rounded(sp(RADIUS_MD))
                            .cursor_pointer()
                            .when(selected, |this| this.bg(theme.row_selected))
                            .hover(|style| style.bg(theme.row_hover))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.clipboard_filter_open = false;
                                if this.clipboard_selected == index {
                                    this.confirm_clipboard_selection(window, cx);
                                } else {
                                    this.clipboard_selected = index;
                                    this.load_clipboard_preview_image();
                                    let row = this.clipboard_row_for_item(index);
                                    this.clipboard_scroll_handle.scroll_to_item(row);
                                    cx.notify();
                                }
                            }))
                            .child(clipboard_row_icon(item, &theme))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .child(
                                        Label::new(item.display_title())
                                            .text_sm()
                                            .text_color(theme.foreground)
                                            .truncate(),
                                    ),
                            )
                            .test_support()
                            .into_any_element(),
                    );
                }
            }
        }
        div()
            .id("clipboard-list")
            .flex()
            .flex_col()
            .w(sp(300.))
            .flex_shrink_0()
            .h_full()
            .min_h_0()
            .px_2()
            .pt_2()
            .pb_2()
            .gap_1()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(theme.window_border)
            .track_scroll(&self.clipboard_scroll_handle)
            .children(rows)
            .test_support()
            .into_any_element()
    }

    pub(super) fn render_clipboard_preview(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = PaletteTheme::dark();
        let Some(item) = self.clipboard_items.get(self.clipboard_selected) else {
            return v_flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .h_full()
                .items_center()
                .justify_center()
                .gap_2()
                .p_4()
                .child(panel_icon(CoreIcon::Clipboard, &theme))
                .child(
                    Label::new("Select an item to preview")
                        .text_sm()
                        .text_color(theme.muted),
                )
                .into_any_element();
        };
        let content = match item.kind {
            ClipboardKind::Image => self.render_clipboard_image_preview(item, &theme),
            ClipboardKind::Files => self.render_clipboard_files_preview(item, &theme),
            ClipboardKind::Color => self.render_clipboard_color_preview(item, &theme),
            _ => self.render_clipboard_text_preview(item, &theme),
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
        let primary_label = self.core.settings.clipboard_primary_action.label();
        v_flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .p_4()
                    .overflow_hidden()
                    .child(content),
            )
            .child(div().h(sp(1.)).mx_4().bg(theme.window_border))
            .child(
                v_flex()
                    .flex_shrink_0()
                    .gap_2()
                    .px_4()
                    .pt_3()
                    .pb_2()
                    .child(
                        Label::new("Information")
                            .text_xs()
                            .font_semibold()
                            .text_color(theme.muted),
                    )
                    .child(clipboard_info_row(
                        "Application",
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(sp(16.))
                                    .rounded(sp(RADIUS_SM))
                                    .bg(theme.tile_bg)
                                    .child(
                                        Icon::new(IconName::AppWindow)
                                            .size(sp(10.))
                                            .text_color(theme.muted),
                                    ),
                            )
                            .child(
                                Label::new(source_app)
                                    .text_sm()
                                    .text_color(theme.foreground),
                            )
                            .into_any_element(),
                        &theme,
                    ))
                    .child(clipboard_info_row(
                        "Content type",
                        Label::new(item.kind_label())
                            .text_sm()
                            .text_color(theme.foreground)
                            .into_any_element(),
                        &theme,
                    ))
                    .child(clipboard_info_row(
                        "Times copied",
                        Label::new(item.copy_count.max(1).to_string())
                            .text_sm()
                            .text_color(theme.foreground)
                            .into_any_element(),
                        &theme,
                    ))
                    .child(clipboard_info_row(
                        "Last copied",
                        Label::new(platform::format_local_datetime(item.captured_at))
                            .text_sm()
                            .text_color(theme.foreground)
                            .into_any_element(),
                        &theme,
                    ))
                    .child(clipboard_info_row(
                        "First copied",
                        Label::new(platform::format_local_datetime(first_copied))
                            .text_sm()
                            .text_color(theme.foreground)
                            .into_any_element(),
                        &theme,
                    )),
            )
            .child(
                h_flex()
                    .flex_shrink_0()
                    .justify_end()
                    .px_4()
                    .pb_3()
                    .pt_2()
                    .child(
                        h_flex()
                            .id("clipboard-primary-split")
                            .items_center()
                            .rounded(sp(RADIUS_MD))
                            .border_1()
                            .border_color(theme.pill_border)
                            .bg(theme.pill_bg)
                            .overflow_hidden()
                            .child(
                                div()
                                    .id("clipboard-primary-action")
                                    .px_2()
                                    .py_1()
                                    .cursor_pointer()
                                    .whitespace_nowrap()
                                    .hover(|style| style.bg(theme.row_hover))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_clipboard_selection(window, cx);
                                    }))
                                    .child(
                                        Label::new(primary_label)
                                            .text_sm()
                                            .text_color(theme.foreground),
                                    )
                                    .test_support(),
                            )
                            .child(div().w(sp(1.)).h(sp(14.)).bg(theme.window_border))
                            .child(
                                div()
                                    .id("clipboard-primary-actions")
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .px_2()
                                    .py_1()
                                    .cursor_pointer()
                                    .hover(|style| style.bg(theme.row_hover))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_clipboard_action_panel(window, cx);
                                    }))
                                    .child(inline_icon(IconName::ChevronRight, theme.muted))
                                    .test_support(),
                            ),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_clipboard_text_preview(
        &self,
        item: &ClipboardItem,
        theme: &PaletteTheme,
    ) -> AnyElement {
        let text = item.text.clone().unwrap_or_default();
        let preview = crate::core::clipboard::truncate_chars(&text, 20_000);
        let color = if item.kind == ClipboardKind::Link {
            theme.accent
        } else {
            theme.foreground
        };
        div()
            .id("clipboard-preview-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                Label::new(preview)
                    .text_sm()
                    .text_color(color)
                    .whitespace_normal(),
            )
            .into_any_element()
    }

    pub(super) fn render_clipboard_color_preview(
        &self,
        item: &ClipboardItem,
        theme: &PaletteTheme,
    ) -> AnyElement {
        let text = item.text.clone().unwrap_or_default();
        let mut content = v_flex()
            .size_full()
            .gap_3()
            .items_center()
            .justify_center();
        if let Some(rgb) = parse_color(&text) {
            content = content
                .child(
                    div()
                        .size(sp(84.))
                        .rounded_full()
                        .bg(rgba((rgb << 8) | 0xFF))
                        .border_1()
                        .border_color(theme.window_border),
                )
                .child(
                    Label::new(color_hex(rgb))
                        .text_lg()
                        .font_semibold()
                        .text_color(theme.foreground),
                );
        } else {
            content = content.child(
                Label::new(text)
                    .text_sm()
                    .text_color(theme.foreground),
            );
        }
        content.into_any_element()
    }

    pub(super) fn render_clipboard_image_preview(
        &self,
        item: &ClipboardItem,
        theme: &PaletteTheme,
    ) -> AnyElement {
        let Some((id, bytes)) = &self.clipboard_preview_image else {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    Label::new("Image preview unavailable")
                        .text_sm()
                        .text_color(theme.muted),
                )
                .into_any_element();
        };
        if id != &item.id {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(
                    Label::new("Loading preview…")
                        .text_sm()
                        .text_color(theme.muted),
                )
                .into_any_element();
        }
        let (width, height) = fit_dimensions(item.image_width, item.image_height, 420.0, 260.0);
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .child(
                img(Arc::new(Image::from_bytes(
                    ImageFormat::Png,
                    bytes.as_ref().clone(),
                )))
                .w(sp(width.max(1.0)))
                .h(sp(height.max(1.0)))
                .rounded(sp(RADIUS_MD))
                .border_1()
                .border_color(theme.window_border)
                .object_fit(ObjectFit::Contain),
            )
            .into_any_element()
    }

    pub(super) fn render_clipboard_files_preview(
        &self,
        item: &ClipboardItem,
        theme: &PaletteTheme,
    ) -> AnyElement {
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, file) in item.files.iter().enumerate() {
            let name = file_name(file);
            let parent = std::path::Path::new(file)
                .parent()
                .map(|parent| parent.display().to_string())
                .unwrap_or_default();
            rows.push(
                h_flex()
                    .id(("clipboard-file", index))
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_2()
                    .rounded(sp(RADIUS_SM))
                    .bg(theme.tile_bg)
                    .border_1()
                    .border_color(theme.window_border)
                    .child(panel_icon(CoreIcon::FileText, &theme))
                    .child(
                        v_flex()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(
                                Label::new(name)
                                    .text_sm()
                                    .text_color(theme.foreground)
                                    .truncate(),
                            )
                            .child(
                                Label::new(parent)
                                    .text_xs()
                                    .text_color(theme.muted)
                                    .truncate(),
                            ),
                    )
                    .into_any_element(),
            );
        }
        div()
            .id("clipboard-files-scroll")
            .size_full()
            .flex()
            .flex_col()
            .gap_1()
            .overflow_y_scroll()
            .children(rows)
            .into_any_element()
    }
}
