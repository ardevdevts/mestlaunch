use gpui_kit::component::input::InputEvent;
use gpui_kit::component::select::SelectEvent;
use gpui_kit::component::v_flex;

use crate::ui::window_surface_radii;

use super::settings_controls::{ChoiceDelegate, SettingsSelects};
use super::*;

pub struct SettingsView {
    palette: Entity<PaletteView>,
    focus_handle: FocusHandle,
    selects: SettingsSelects,
    _subscriptions: Vec<Subscription>,
}

impl SettingsView {
    pub fn new(
        palette: Entity<PaletteView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        if let Some(hwnd) = crate::platform::window_hwnd(window) {
            crate::platform::apply_window_icon(hwnd);
        }
        let focus_handle = cx.focus_handle();
        let mut subscriptions = Vec::new();
        subscriptions.push(cx.observe(&palette, |_, _, cx| cx.notify()));

        let settings = palette.read(cx).core.settings.clone();
        let selects = SettingsSelects::new(window, cx, &settings);

        let settings_search_input = palette.read(cx).settings_search_input.clone();
        subscriptions.push(cx.subscribe_in(
            &settings_search_input,
            window,
            |this: &mut Self, state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = state.read(cx).value().to_string();
                    this.palette.update(cx, |palette, cx| {
                        palette.settings_query = value;
                        palette.settings_selected = 0;
                        palette.refresh_settings_entries();
                        cx.notify();
                    });
                }
            },
        ));

        let font_family_input = palette.read(cx).font_family_input.clone();
        subscriptions.push(cx.subscribe_in(
            &font_family_input,
            window,
            |this: &mut Self, state, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    let family = state.read(cx).value().trim().to_string();
                    this.palette.update(cx, |palette, cx| {
                        palette.set_font_family(family, window, cx);
                    });
                }
            },
        ));

        let clipboard_ignore_input = palette.read(cx).clipboard_ignore_input.clone();
        subscriptions.push(cx.subscribe_in(
            &clipboard_ignore_input,
            window,
            |this: &mut Self, _state, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.palette.update(cx, |palette, cx| {
                        palette.add_ignored_app(window, cx);
                    });
                }
            },
        ));

        subscriptions.push(cx.subscribe_in(
            &selects.ui_scale,
            window,
            |this: &mut Self, _, event: &SelectEvent<ChoiceDelegate<f32>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.palette.update(cx, |palette, cx| {
                        palette.set_ui_scale(*value, window, cx);
                    });
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &selects.font_size,
            window,
            |this: &mut Self, _, event: &SelectEvent<ChoiceDelegate<f32>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.palette.update(cx, |palette, cx| {
                        palette.set_font_size(*value, window, cx);
                    });
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &selects.font_weight,
            window,
            |this: &mut Self, _, event: &SelectEvent<ChoiceDelegate<u16>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.palette.update(cx, |palette, cx| {
                        palette.set_font_weight(*value, window, cx);
                    });
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &selects.background_material,
            window,
            |this: &mut Self,
             _,
             event: &SelectEvent<ChoiceDelegate<crate::core::settings::BackgroundMaterial>>,
             window,
             cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.palette.update(cx, |palette, cx| {
                        palette.set_background_material(*value, window, cx);
                    });
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &selects.background_opacity,
            window,
            |this: &mut Self, _, event: &SelectEvent<ChoiceDelegate<f32>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.palette.update(cx, |palette, cx| {
                        palette.set_background_opacity(*value, window, cx);
                    });
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &selects.window_width,
            window,
            |this: &mut Self, _, event: &SelectEvent<ChoiceDelegate<f32>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.palette.update(cx, |palette, cx| {
                        palette.set_window_width(*value, window, cx);
                    });
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &selects.window_height,
            window,
            |this: &mut Self, _, event: &SelectEvent<ChoiceDelegate<f32>>, window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.palette.update(cx, |palette, cx| {
                        palette.set_window_height(*value, window, cx);
                    });
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &selects.decimal_separator,
            window,
            |this: &mut Self,
             _,
             event: &SelectEvent<ChoiceDelegate<crate::core::settings::DecimalSeparator>>,
             window,
             cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.palette.update(cx, |palette, cx| {
                        palette.set_calculator_decimal_separator(*value, window, cx);
                    });
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &selects.clipboard_retention,
            window,
            |this: &mut Self, _, event: &SelectEvent<ChoiceDelegate<u32>>, _window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.palette.update(cx, |palette, cx| {
                        palette.set_clipboard_retention(*value, cx);
                    });
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &selects.clipboard_max_items,
            window,
            |this: &mut Self, _, event: &SelectEvent<ChoiceDelegate<usize>>, _window, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.palette.update(cx, |palette, cx| {
                        palette.set_clipboard_max_items(*value, cx);
                    });
                }
            },
        ));
        subscriptions.push(cx.subscribe_in(
            &selects.clipboard_primary_action,
            window,
            |this: &mut Self,
             _,
             event: &SelectEvent<ChoiceDelegate<crate::core::settings::ClipboardPrimaryAction>>,
             _window,
             cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    this.palette.update(cx, |palette, cx| {
                        palette.set_clipboard_primary_action(*value, cx);
                    });
                }
            },
        ));

        palette.update(cx, |palette, _| {
            palette.settings_focus_handle = Some(focus_handle.clone());
        });

        let view = Self {
            palette,
            focus_handle,
            selects,
            _subscriptions: subscriptions,
        };

        view.palette.update(cx, |palette, cx| {
            palette.apply_appearance(window, cx);
        });

        let tab = view.palette.read(cx).settings_tab;
        if matches!(tab, SettingsTab::Shortcuts | SettingsTab::Applications) {
            let input = view.palette.read(cx).settings_search_input.clone();
            input.update(cx, |state, cx| state.focus(window, cx));
        } else {
            window.focus(&view.focus_handle, cx);
        }

        view
    }

    fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette.update(cx, |palette, cx| {
            palette.on_settings_key_down(event, window, cx);
        });
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = PaletteTheme::dark();
        let radii = window_surface_radii(window);
        let sidebar = self
            .palette
            .update(cx, |palette, cx| palette.render_settings_sidebar(window, cx));
        let page_header = self
            .palette
            .update(cx, |palette, _| palette.render_settings_page_header());
        let selects = self.selects.clone();
        let body = self
            .palette
            .update(cx, |palette, cx| palette.render_settings_body(&selects, cx));
        let footer = self
            .palette
            .update(cx, |palette, cx| palette.render_settings_footer(cx));
        let modal = self.palette.read(cx).modal.clone();
        let toast = self.palette.read(cx).toast.clone();
        let font_family = self.palette.read(cx).core.settings.font_family.clone();
        let font_weight = FontWeight(self.palette.read(cx).core.settings.font_weight as f32);

        div()
            .relative()
            .flex()
            .flex_row()
            .size_full()
            .overflow_hidden()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .bg(theme.window_bg)
            .text_color(theme.foreground)
            .font_family(font_family)
            .font_weight(font_weight)
            .track_focus(&self.focus_handle)
            .capture_key_down(cx.listener(Self::on_key_down))
            .child(sidebar)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(page_header)
                    .child(body)
                    .child(footer),
            )
            .when_some(toast, |this, (message, _)| {
                this.child(
                    self.palette
                        .update(cx, |palette, _| palette.render_toast(message)),
                )
            })
            .when_some(modal, |this, modal| {
                this.child(
                    self.palette
                        .update(cx, |palette, cx| palette.render_modal(modal, cx)),
                )
            })
    }
}
