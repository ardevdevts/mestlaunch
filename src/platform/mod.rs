#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    Toggle,
    Clipboard,
    Settings,
    Quit,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

pub fn uses_x11_window() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("DISPLAY")
            .map(|value| !value.is_empty())
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

pub fn file_manager_name() -> &'static str {
    if cfg!(windows) {
        "File Explorer"
    } else {
        "File Manager"
    }
}

pub fn window_background(
    material: crate::core::settings::BackgroundMaterial,
) -> gpui_kit::WindowBackgroundAppearance {
    use crate::core::settings::BackgroundMaterial;
    #[cfg(windows)]
    {
        match material {
            BackgroundMaterial::None => gpui_kit::WindowBackgroundAppearance::Opaque,
            _ => gpui_kit::WindowBackgroundAppearance::MicaBackdrop,
        }
    }
    #[cfg(target_os = "linux")]
    {
        match material {
            BackgroundMaterial::None => gpui_kit::WindowBackgroundAppearance::Opaque,
            _ => gpui_kit::WindowBackgroundAppearance::Blurred,
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = material;
        gpui_kit::WindowBackgroundAppearance::Opaque
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod fallback {
    use std::path::Path;

    use async_channel::Sender;

    use crate::core::hotkey::Hotkey;
    use crate::core::SystemActionKind;

    pub fn init_process() {}

    pub struct InstanceLock;

    pub fn acquire_instance_lock() -> Result<InstanceLock, String> {
        Ok(InstanceLock)
    }

    pub fn apply_window_effects(
        _hwnd: isize,
        _material: crate::core::settings::BackgroundMaterial,
    ) {
    }

    pub fn apply_window_icon(_hwnd: isize) {}

    pub fn hide_from_taskbar(_hwnd: isize) {}

    pub fn move_window(
        _window: &gpui_kit::Window,
        _origin: gpui_kit::Point<gpui_kit::Pixels>,
    ) {
    }

    pub fn window_frame_padding() -> f32 {
        0.0
    }

    pub fn extract_icon_png(_path: &Path) -> Option<Vec<u8>> {
        None
    }

    pub fn open_path(_path: &Path) -> Result<(), String> {
        Err("opening paths is not implemented on this platform".to_string())
    }

    pub fn open_url(_url: &str) -> Result<(), String> {
        Err("opening URLs is not implemented on this platform".to_string())
    }

    pub fn reveal_path(_path: &Path) -> Result<(), String> {
        Err("revealing paths is not implemented on this platform".to_string())
    }

    pub fn run_system_action(_kind: SystemActionKind) -> Result<(), String> {
        Err("system actions are not implemented on this platform".to_string())
    }

    pub fn copy_to_clipboard(_text: &str) -> Result<(), String> {
        Err("clipboard is not implemented on this platform".to_string())
    }

    pub fn read_clipboard(
        _ignore_confidential: bool,
    ) -> Result<Option<crate::core::clipboard::ClipboardPayload>, String> {
        Err("clipboard is not implemented on this platform".to_string())
    }

    pub fn write_clipboard(
        _payload: &crate::core::clipboard::ClipboardPayload,
    ) -> Result<(), String> {
        Err("clipboard is not implemented on this platform".to_string())
    }

    pub fn foreground_window() -> Option<isize> {
        None
    }

    pub fn foreground_app_name() -> Option<String> {
        None
    }

    pub fn paste_to_window(_hwnd: isize) -> Result<(), String> {
        Err("pasting is not implemented on this platform".to_string())
    }

    pub fn format_local_datetime(timestamp: f64) -> String {
        use crate::core::clipboard::{format_datetime_parts, utc_datetime_parts};
        format_datetime_parts(
            utc_datetime_parts(timestamp),
            utc_datetime_parts(crate::app::now_secs()),
        )
    }

    pub fn http_get(_url: &str) -> Result<String, String> {
        Err("network requests are not implemented on this platform".to_string())
    }

    pub fn locale_number_format() -> (char, char) {
        ('.', ',')
    }

    pub struct ClipboardWatcher;

    impl ClipboardWatcher {
        pub fn start(_sender: Sender<()>) -> Result<Self, String> {
            Err("clipboard watching is not implemented on this platform".to_string())
        }
    }

    pub fn window_hwnd(_window: &gpui_kit::Window) -> Option<isize> {
        None
    }

    pub fn show_window(_window: &gpui_kit::Window) {}

    pub fn hide_window(_window: &gpui_kit::Window) {}

    pub struct GlobalHotkey;

    impl GlobalHotkey {
        pub fn register(
            _hotkey: &Hotkey,
            _event_id: u32,
            _sender: Sender<u32>,
        ) -> Result<Self, String> {
            Err("global hotkeys are not implemented on this platform".to_string())
        }
    }

    pub struct TrayIcon;

    impl TrayIcon {
        pub fn start(_sender: Sender<crate::platform::TrayEvent>) -> Result<Self, String> {
            Err("system tray is not implemented on this platform".to_string())
        }
    }

    pub fn take_tray_foreground() -> Option<isize> {
        None
    }

    pub fn is_tray_foreground(_hwnd: Option<isize>) -> bool {
        false
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
pub use fallback::*;
