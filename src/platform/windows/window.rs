use std::ffi::c_void;
use std::path::Path;

use rune::raw_window_handle::RawWindowHandle;
use windows::Win32::Foundation::HWND as WinHwnd;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL, VK_V,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

/// Disable DWM transitions for the palette window so showing, hiding, and closing it are instant.
pub fn prepare_launcher_window(
    window: &rune::WindowHandle,
    _width: f32,
    _initial_height: f32,
    _expanded_height: f32,
    _saved_position: Option<(i32, i32)>,
) {
    let Some(hwnd) = window
        .with_raw_handle(|handle| match handle.as_raw() {
            RawWindowHandle::Win32(raw) => Some(raw.hwnd.get()),
            _ => None,
        })
        .ok()
        .flatten()
    else {
        return;
    };
    let disabled: i32 = 1;
    unsafe {
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            hwnd as _,
            windows_sys::Win32::Graphics::Dwm::DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            (&raw const disabled).cast(),
            4,
        );
    }
}

pub fn finish_launcher_window(_window: &rune::WindowHandle) {}

pub fn prepare_launcher_window_hide(_window: &rune::WindowHandle) {}

pub fn remember_foreground_window() {}

pub fn restore_foreground_window() {}

pub fn move_launcher_to_current_desktop(window: &rune::WindowHandle) {
    if super::agent_dry_run("move launcher to current desktop", "launcher") {
        return;
    }
    let Some(hwnd) = window
        .with_raw_handle(|handle| match handle.as_raw() {
            RawWindowHandle::Win32(raw) => Some(raw.hwnd.get()),
            _ => None,
        })
        .ok()
        .flatten()
    else {
        return;
    };
    let foreground = unsafe { GetForegroundWindow() };
    if foreground.is_null() || foreground as isize == hwnd {
        return;
    }
    let Ok(manager) = (unsafe {
        CoCreateInstance::<_, IVirtualDesktopManager>(&VirtualDesktopManager, None, CLSCTX_ALL)
    }) else {
        return;
    };
    let Ok(desktop_id) =
        (unsafe { manager.GetWindowDesktopId(WinHwnd(foreground)) })
    else {
        return;
    };
    let target = WinHwnd(hwnd as *mut c_void);
    let _ = unsafe { manager.MoveWindowToDesktop(target, &desktop_id) };
}

pub fn foreground_window() -> Option<isize> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        None
    } else {
        Some(hwnd as isize)
    }
}

pub fn foreground_app_name() -> Option<String> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == 0 || pid == unsafe { GetCurrentProcessId() } {
        return None;
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut buffer = [0u16; 1024];
    let mut size = buffer.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) };
    unsafe {
        CloseHandle(process);
    }
    if ok == 0 || size == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buffer[..size as usize]);
    Path::new(&path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(|stem| stem.to_string())
}

pub fn paste_to_window(hwnd: isize) -> Result<(), String> {
    if super::agent_dry_run("paste to window", &format!("hwnd={hwnd}")) {
        return Ok(());
    }
    if hwnd != 0 {
        unsafe {
            SetForegroundWindow(hwnd as _);
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(70));
    let make = |vk: u16, flags: u32| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [
        make(VK_CONTROL, 0),
        make(VK_V, 0),
        make(VK_V, KEYEVENTF_KEYUP),
        make(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        )
    };
    if sent == 0 {
        Err("SendInput failed".to_string())
    } else {
        Ok(())
    }
}
