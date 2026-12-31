#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

pub fn file_manager_name() -> &'static str {
    if cfg!(windows) {
        "File Explorer"
    } else {
        "File Manager"
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod fallback {
    use std::path::Path;

    use crate::core::SystemActionKind;

    pub fn init_process() {}

    pub struct InstanceLock;

    pub fn acquire_instance_lock() -> Result<InstanceLock, String> {
        Ok(InstanceLock)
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

    pub fn move_launcher_to_current_desktop(_window: &rune::WindowHandle) {}

    pub fn prepare_launcher_window(
        _window: &rune::WindowHandle,
        _width: f32,
        _initial_height: f32,
        _expanded_height: f32,
        _saved_position: Option<(i32, i32)>,
    ) {
    }

    pub fn finish_launcher_window(_window: &rune::WindowHandle) {}

    pub fn prepare_launcher_window_hide(_window: &rune::WindowHandle) {}

    pub fn consume_self_write(_payload: &crate::core::clipboard::ClipboardPayload) -> bool {
        false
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

}

#[cfg(not(any(windows, target_os = "linux")))]
pub use fallback::*;
