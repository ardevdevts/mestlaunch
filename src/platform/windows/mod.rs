mod clipboard;
mod datetime;
mod hotkey;
mod http;
mod icon;
mod locale;
mod shell;
mod tray;
mod window;

pub use clipboard::{copy_to_clipboard, read_clipboard, write_clipboard, ClipboardWatcher};
pub use datetime::format_local_datetime;
pub use hotkey::GlobalHotkey;
pub use http::http_get;
pub use icon::extract_icon_png;
pub use locale::locale_number_format;
pub use shell::{open_path, open_url, reveal_path, run_system_action};
pub use tray::{is_tray_foreground, take_tray_foreground, TrayIcon};
pub use window::{
    apply_window_effects, apply_window_icon, foreground_app_name, foreground_window,
    hide_from_taskbar, hide_window, move_window, paste_to_window, show_window, start_window_move,
    window_frame_padding, window_hwnd,
};

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::Threading::CreateMutexW;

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

pub struct InstanceLock {
    handle: HANDLE,
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

pub fn acquire_instance_lock() -> Result<InstanceLock, String> {
    let name = format!("Local\\Mestlauch-{}", crate::runtime::instance_key());
    let wide: Vec<u16> = OsStr::new(&name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, wide.as_ptr()) };
    if handle.is_null() {
        return Err(format!(
            "could not create the single-instance lock: {}",
            std::io::Error::last_os_error()
        ));
    }
    let already_running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already_running {
        unsafe {
            CloseHandle(handle);
        }
        return Err(format!(
            "Mestlauch is already running for this profile ({})",
            crate::runtime::profile_label()
        ));
    }
    Ok(InstanceLock { handle })
}

pub(super) fn agent_dry_run(action: &str, detail: &str) -> bool {
    if crate::runtime::is_agent() {
        eprintln!("mestlauch[agent]: skipped {action}: {detail}");
        true
    } else {
        false
    }
}
