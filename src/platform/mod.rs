#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(windows))]
mod fallback {
    use std::path::Path;

    use async_channel::Sender;

    use crate::core::hotkey::Hotkey;
    use crate::core::SystemActionKind;

    pub fn init_process() {}

    pub fn apply_window_effects(
        _hwnd: isize,
        _material: crate::core::settings::BackgroundMaterial,
    ) {
    }

    pub fn extract_icon_png(_path: &Path) -> Option<Vec<u8>> {
        None
    }

    pub fn open_path(_path: &Path) -> Result<(), String> {
        Err("opening paths is only implemented on Windows".to_string())
    }

    pub fn open_url(_url: &str) -> Result<(), String> {
        Err("opening URLs is only implemented on Windows".to_string())
    }

    pub fn reveal_path(_path: &Path) -> Result<(), String> {
        Err("revealing paths is only implemented on Windows".to_string())
    }

    pub fn run_system_action(_kind: SystemActionKind) -> Result<(), String> {
        Err("system actions are only implemented on Windows".to_string())
    }

    pub fn copy_to_clipboard(_text: &str) -> Result<(), String> {
        Err("clipboard is only implemented on Windows".to_string())
    }

    pub fn window_hwnd(_window: &gpui_kit::Window) -> Option<isize> {
        None
    }

    pub fn show_window(_hwnd: isize) {}

    pub fn hide_window(_hwnd: isize) {}

    pub struct GlobalHotkey;

    impl GlobalHotkey {
        pub fn register(
            _hotkey: &Hotkey,
            _event_id: u32,
            _sender: Sender<u32>,
        ) -> Result<Self, String> {
            Err("global hotkeys are only implemented on Windows".to_string())
        }
    }
}

#[cfg(not(windows))]
pub use fallback::*;
