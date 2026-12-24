use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use async_channel::Sender;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, WPARAM};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PostThreadMessageW, SetForegroundWindow, ShowWindow, MSG, SW_HIDE, SW_RESTORE,
    SW_SHOW, SW_SHOWNORMAL, WM_HOTKEY, WM_QUIT,
};

use crate::core::hotkey::{Hotkey, HotkeyModifiers};
use crate::core::SystemActionKind;

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}

fn shell_execute(operation: &str, target: &OsStr, parameters: Option<&OsStr>) -> Result<(), String> {
    let operation = wide(OsStr::new(operation));
    let target = wide(target);
    let parameters = parameters.map(wide);
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            target.as_ptr(),
            parameters
                .as_ref()
                .map(|value| value.as_ptr())
                .unwrap_or(std::ptr::null()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "ShellExecuteW failed for {} ({})",
            target_lossy(target.as_ptr()),
            result as isize
        ))
    }
}

fn target_lossy(ptr: *const u16) -> String {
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

pub fn open_path(path: &Path) -> Result<(), String> {
    shell_execute("open", path.as_os_str(), None)
}

pub fn open_url(url: &str) -> Result<(), String> {
    shell_execute("open", OsStr::new(url), None)
}

pub fn reveal_path(path: &Path) -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn run_system_action(kind: SystemActionKind) -> Result<(), String> {
    match kind {
        SystemActionKind::OpenSettings => open_url("ms-settings:"),
        SystemActionKind::OpenTaskManager => shell_execute("open", OsStr::new("taskmgr.exe"), None),
        SystemActionKind::OpenFileExplorer => shell_execute("open", OsStr::new("explorer.exe"), None),
        SystemActionKind::OpenTerminal => {
            shell_execute("open", OsStr::new("wt.exe"), None)
                .or_else(|_| shell_execute("open", OsStr::new("cmd.exe"), None))
        }
        SystemActionKind::LockScreen => {
            let locked = unsafe { LockWorkStation() };
            if locked != 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error().to_string())
            }
        }
    }
}

pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    let wide_text: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide_text.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let _ = EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if memory.is_null() {
            CloseClipboard();
            return Err("GlobalAlloc failed".to_string());
        }
        let pointer = GlobalLock(memory) as *mut u16;
        if pointer.is_null() {
            GlobalFree(memory);
            CloseClipboard();
            return Err("GlobalLock failed".to_string());
        }
        std::ptr::copy_nonoverlapping(wide_text.as_ptr(), pointer, wide_text.len());
        GlobalUnlock(memory);
        if SetClipboardData(CF_UNICODETEXT as u32, memory).is_null() {
            GlobalFree(memory);
            CloseClipboard();
            return Err("SetClipboardData failed".to_string());
        }
        CloseClipboard();
    }
    Ok(())
}

pub fn window_hwnd(window: &gpui_kit::Window) -> Option<isize> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as isize),
        _ => None,
    }
}

pub fn show_window(hwnd: isize) {
    unsafe {
        ShowWindow(hwnd as HWND, SW_SHOW);
        ShowWindow(hwnd as HWND, SW_RESTORE);
        SetForegroundWindow(hwnd as HWND);
    }
}

pub fn hide_window(hwnd: isize) {
    unsafe {
        ShowWindow(hwnd as HWND, SW_HIDE);
    }
}

fn to_win32(hotkey: &Hotkey) -> Option<(u32, u32)> {
    let modifiers = hotkey_modifiers(hotkey.modifiers);
    let vk = virtual_key(&hotkey.key)?;
    Some((modifiers, vk))
}

fn hotkey_modifiers(modifiers: HotkeyModifiers) -> u32 {
    let mut result = MOD_NOREPEAT;
    if modifiers.ctrl {
        result |= MOD_CONTROL;
    }
    if modifiers.alt {
        result |= MOD_ALT;
    }
    if modifiers.shift {
        result |= MOD_SHIFT;
    }
    if modifiers.win {
        result |= MOD_WIN;
    }
    result
}

fn virtual_key(key: &str) -> Option<u32> {
    if key.chars().count() == 1 {
        let ch = key.chars().next()?;
        if ch.is_ascii_alphanumeric() {
            return Some(ch.to_ascii_uppercase() as u32);
        }
        return match ch {
            '.' => Some(0xBE),
            ',' => Some(0xBC),
            ';' => Some(0xBA),
            '=' => Some(0xBB),
            '-' => Some(0xBD),
            '[' => Some(0xDB),
            ']' => Some(0xDD),
            '/' => Some(0xBF),
            '\\' => Some(0xDC),
            '`' => Some(0xC0),
            '\'' => Some(0xDE),
            _ => None,
        };
    }
    let named = match key {
        "Space" => Some(0x20),
        "Enter" => Some(0x0D),
        "Tab" => Some(0x09),
        "Escape" => Some(0x1B),
        "Backspace" => Some(0x08),
        "Delete" => Some(0x2E),
        "Insert" => Some(0x2D),
        "Home" => Some(0x24),
        "End" => Some(0x23),
        "PageUp" => Some(0x21),
        "PageDown" => Some(0x22),
        "Up" => Some(0x26),
        "Down" => Some(0x28),
        "Left" => Some(0x25),
        "Right" => Some(0x27),
        _ => None,
    };
    if let Some(named) = named {
        return Some(named);
    }
    let lower = key.to_lowercase();
    let number = lower.strip_prefix('f')?.parse::<u32>().ok()?;
    if (1..=24).contains(&number) {
        Some(0x70 + number - 1)
    } else {
        None
    }
}

pub struct GlobalHotkey {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl GlobalHotkey {
    pub fn register(
        hotkey: &Hotkey,
        event_id: u32,
        sender: Sender<u32>,
    ) -> Result<Self, String> {
        let (modifiers, vk) = to_win32(hotkey)
            .ok_or_else(|| format!("Unsupported hotkey {}", hotkey.display()))?;
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let join = thread::spawn(move || {
            let thread_id = unsafe { GetCurrentThreadId() };
            let registered = unsafe { RegisterHotKey(std::ptr::null_mut(), 1, modifiers, vk) };
            if registered == 0 {
                let _ = ready_tx.send(Err(std::io::Error::last_os_error().to_string()));
                return;
            }
            let _ = ready_tx.send(Ok(thread_id));
            let mut message: MSG = unsafe { std::mem::zeroed() };
            loop {
                let result = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
                if result <= 0 {
                    break;
                }
                if message.message == WM_HOTKEY {
                    let _ = sender.try_send(event_id);
                }
            }
            unsafe {
                UnregisterHotKey(std::ptr::null_mut(), 1);
            }
        });

        match ready_rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                join: Some(join),
            }),
            Ok(Err(error)) => {
                let _ = join.join();
                Err(error)
            }
            Err(_) => Err("hotkey thread stopped before registering".to_string()),
        }
    }
}

impl Drop for GlobalHotkey {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0 as WPARAM, 0 as LPARAM);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
