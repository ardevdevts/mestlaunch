use gpui_kit::base::{Root, RootPlugin};
use gpui_kit::component::Theme;
use gpui_kit::prelude::Refineable as _;
use gpui_kit::*;

use super::{PaletteTheme, WINDOW_RADIUS, WINDOW_SURFACE_RADIUS, sp};

/// Corner radii of the custom-decorated window frame on platforms where GPUI
/// reports server decorations. Tiled edges on Linux stay square, matching the
/// compositor's tiling rules.
#[cfg(not(target_os = "linux"))]
pub fn window_corner_radii(window: &Window) -> Corners<Pixels> {
    corner_radii(sp(WINDOW_RADIUS), window)
}

/// Corner radii of surfaces inside the custom frame. GPUI clips child
/// backgrounds to a rectangular mask, so surfaces touching a window corner must
/// round that corner themselves.
pub fn window_surface_radii(window: &Window) -> Corners<Pixels> {
    corner_radii(sp(WINDOW_SURFACE_RADIUS), window)
}

fn corner_radii(radius: Pixels, window: &Window) -> Corners<Pixels> {
    #[cfg(target_os = "linux")]
    {
        let Decorations::Client { tiling } = window.window_decorations() else {
            return Corners::default();
        };
        let corner = |rounded: bool| if rounded { radius } else { px(0.0) };
        Corners {
            top_left: corner(!tiling.top && !tiling.left),
            top_right: corner(!tiling.top && !tiling.right),
            bottom_left: corner(!tiling.bottom && !tiling.left),
            bottom_right: corner(!tiling.bottom && !tiling.right),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        Corners::all(radius)
    }
}

/// Keep gpui-component's client window border in step with our theme and UI
/// scale. Call after `Theme::change` or `set_ui_scale` resets global state.
pub fn sync_component_window_theme(cx: &mut App) {
    let theme = Theme::global_mut(cx);
    theme.window_radius = sp(WINDOW_RADIUS);
    theme.window_border = PaletteTheme::dark().window_border;
}

pub fn init(cx: &mut App) {
    sync_component_window_theme(cx);
    Root::register_plugin::<WindowChrome>(cx, |_, cx| WindowChrome::new(cx));
}

struct WindowChrome;

impl WindowChrome {
    fn new(cx: &mut App) -> Self {
        sync_component_window_theme(cx);
        Self
    }
}

impl Render for WindowChrome {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

impl RootPlugin for WindowChrome {
    fn style(&self, surface: &mut Stateful<Div>, window: &mut Window, _cx: &mut App) {
        // GPUI clips overflowing children to a rectangular content mask, so the
        // root surface must round its own corners to follow the custom frame.
        let radii = window_surface_radii(window);
        surface.style().refine(
            &StyleRefinement::default()
                .rounded_tl(radii.top_left)
                .rounded_tr(radii.top_right)
                .rounded_bl(radii.bottom_left)
                .rounded_br(radii.bottom_right),
        );
    }

    #[cfg(not(target_os = "linux"))]
    fn decorate(
        &self,
        surface: AnyElement,
        _root: &Root,
        window: &mut Window,
        _cx: &mut App,
    ) -> impl IntoElement {
        // On non-Linux platforms GPUI reports `Decorations::Server`, so render
        // our own 1-pixel rounded hairline instead of the native DWM border.
        let radii = window_corner_radii(window);
        let theme = PaletteTheme::dark();
        div()
            .id("window-chrome")
            .size_full()
            .overflow_hidden()
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .border(sp(super::BORDER_WIDTH))
            .border_color(theme.window_border)
            .bg(transparent_black())
            .child(surface)
    }

    fn has_open_layers(&self, _cx: &App) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use crate::ui::{
        BORDER_WIDTH, RADIUS_LG, RADIUS_MD, RADIUS_SM, WINDOW_RADIUS, WINDOW_SURFACE_RADIUS,
    };

    #[test]
    fn window_radius_is_concentric_with_the_token_ladder() {
        assert_eq!(WINDOW_RADIUS, 16.0);
        assert_eq!(WINDOW_SURFACE_RADIUS, WINDOW_RADIUS - BORDER_WIDTH);
        assert_eq!(WINDOW_RADIUS - 4.0, RADIUS_LG);
        assert_eq!(WINDOW_RADIUS - 8.0, RADIUS_MD);
        assert_eq!(WINDOW_RADIUS - 10.0, RADIUS_SM);
    }
}
