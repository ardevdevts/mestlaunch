mod app;
mod core;
mod features;
mod palette;
mod platform;
mod storage;
mod ui;

use gpui_kit::*;

fn main() {
    platform::init_process();
    application()
        .with_assets(assets::AllAssets)
        .run(|cx| {
            init(cx);
            palette::open_palette(cx);
        });
}
