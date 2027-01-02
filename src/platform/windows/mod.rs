mod clipboard;
mod datetime;
mod fs;
mod http;
mod icon;
mod locale;
pub(crate) mod shell;
mod window;

pub use clipboard::{consume_self_write, copy_to_clipboard, read_clipboard, write_clipboard};
pub use datetime::format_local_datetime;
pub use fs::{
    classify_mount, file_metadata, is_cloud_placeholder, is_hidden_or_system, is_symlink,
};
pub use http::http_get;
#[allow(unused_imports)]
pub use icon::extract_icon_png;
#[cfg(not(test))]
pub use icon::extract_file_icon_png as extract_file_icon_png_platform;
pub use locale::locale_number_format;
pub use shell::{open_path, open_url, reveal_path, run_system_action};
pub use window::{
    finish_launcher_window, foreground_app_name, foreground_window,
    move_launcher_to_current_desktop, paste_to_window, prepare_launcher_window,
    prepare_launcher_window_hide, remember_foreground_window, restore_foreground_window,
};

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::Threading::CreateMutexW;

pub(super) fn wide(value: &OsStr) -> Vec<u16> {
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
