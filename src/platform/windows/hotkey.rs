use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use async_channel::Sender;
use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PostThreadMessageW, MSG, WM_HOTKEY, WM_QUIT,
};

use crate::core::hotkey::{Hotkey, HotkeyModifiers};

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
                    eprintln!("DBG WM_HOTKEY id={}", event_id);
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
