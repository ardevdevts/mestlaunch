mod clipboard;
mod datetime;
mod hotkey;
mod icon;
mod shell;
mod tray;
mod window;

pub use clipboard::{copy_to_clipboard, read_clipboard, write_clipboard, ClipboardWatcher};
pub use datetime::format_local_datetime;
pub use hotkey::GlobalHotkey;
pub use icon::extract_icon_png;
pub use shell::{open_path, open_url, reveal_path, run_system_action};
pub use tray::{is_tray_foreground, take_tray_foreground, TrayIcon};
pub use window::{
    apply_window_effects, apply_window_icon, foreground_app_name, foreground_window, hide_window,
    paste_to_window, show_window, window_hwnd,
};

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}

pub(super) fn target_lossy(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0;
    unsafe {
        while *ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len))
    }
}

pub fn init_process() {
    unsafe {
        let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
    }
}
