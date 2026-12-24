mod app;
mod core;
mod features;
mod palette;
mod platform;
mod storage;
mod ui;

use gpui_kit::*;

fn main() {
    application()
        .with_assets(assets::Assets)
        .run(|cx| {
            init(cx);
            palette::open_palette(cx);
        });
}
