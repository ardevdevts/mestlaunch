use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::thread::{self, JoinHandle};

use async_channel::Sender;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{
    CloseHandle, GlobalFree, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_MAINWINDOW, DWMSBT_NONE,
    DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
    RemoveClipboardFormatListener, SetClipboardData,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, SendInput, UnregisterHotKey, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_CONTROL, VK_V,
};
use windows_sys::Win32::UI::Shell::{
    DragQueryFileW, DROPFILES, HDROP, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW, SHGetFileInfoW, ShellExecuteW, Shell_NotifyIconW, SHFILEINFOW, SHGFI_ICON,
    SHGFI_LARGEICON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetClassNameW, GetCursorPos, GetForegroundWindow, GetIconInfo,
    GetMessageW,
    GetSystemMetrics, GetWindowThreadProcessId, LoadImageW, PostMessageW, PostQuitMessage,
    PostThreadMessageW, RegisterClassW, RegisterWindowMessageW, SendMessageW, SetForegroundWindow,
    ShowWindow, TrackPopupMenu, TranslateMessage, HICON, HWND_MESSAGE, ICONINFO, ICON_BIG,
    ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, MF_SEPARATOR, MF_STRING, MSG, SM_CXICON, SM_CXSMICON,
    SM_CYICON, SM_CYSMICON, SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, TPM_BOTTOMALIGN,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLIPBOARDUPDATE, WM_CONTEXTMENU, WM_DESTROY,
    WM_HOTKEY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_QUIT, WM_RBUTTONUP, WM_SETICON,
    WNDCLASSW,
};

use crate::core::clipboard::{fingerprint_image, ClipboardPayload};
use crate::core::hotkey::{Hotkey, HotkeyModifiers};
use crate::core::SystemActionKind;
use crate::platform::TrayEvent;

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

pub fn init_process() {
    unsafe {
        let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
    }
}

pub fn apply_window_effects(hwnd: isize, material: crate::core::settings::BackgroundMaterial) {
    use crate::core::settings::BackgroundMaterial;

    let hwnd = hwnd as HWND;
    unsafe {
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            &dark as *const _ as *const _,
            std::mem::size_of_val(&dark) as u32,
        );
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
        let border: u32 = 0x00303030;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &border as *const _ as *const _,
            std::mem::size_of_val(&border) as u32,
        );
        let backdrop = match material {
            BackgroundMaterial::Acrylic => DWMSBT_TRANSIENTWINDOW,
            BackgroundMaterial::Mica => DWMSBT_MAINWINDOW,
            BackgroundMaterial::MicaAlt => DWMSBT_TABBEDWINDOW,
            BackgroundMaterial::None => DWMSBT_NONE,
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            &backdrop as *const _ as *const _,
            std::mem::size_of_val(&backdrop) as u32,
        );
        let margins = if material == BackgroundMaterial::None {
            MARGINS {
                cxLeftWidth: 0,
                cxRightWidth: 0,
                cyTopHeight: 0,
                cyBottomHeight: 0,
            }
        } else {
            MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            }
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

pub fn apply_window_icon(hwnd: isize) {
    const APP_ICON_RESOURCE_ID: usize = 1;

    let hwnd = hwnd as HWND;
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        if module.is_null() {
            return;
        }
        let resource = APP_ICON_RESOURCE_ID as *const u16;
        let big = LoadImageW(
            module,
            resource,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
            LR_DEFAULTCOLOR,
        );
        if !big.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as WPARAM, big as LPARAM);
        }
        let small = LoadImageW(
            module,
            resource,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        );
        if !small.is_null() {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as WPARAM, small as LPARAM);
        }
    }
}

pub fn extract_icon_png(path: &Path) -> Option<Vec<u8>> {
    let is_lnk = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("lnk"))
        .unwrap_or(false);
    if is_lnk {
        if let Some(target) = resolve_lnk_target(path) {
            if let Some(png) = extract_icon_from_file(&target) {
                return Some(png);
            }
        }
    }
    extract_icon_from_file(path)
}

fn extract_icon_from_file(path: &Path) -> Option<Vec<u8>> {
    let wide_path = wide(path.as_os_str());
    let mut info: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let result = unsafe {
        SHGetFileInfoW(
            wide_path.as_ptr(),
            0,
            &mut info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if result == 0 || info.hIcon.is_null() {
        return None;
    }
    let png = unsafe { hicon_to_png(info.hIcon) };
    unsafe {
        DestroyIcon(info.hIcon);
    }
    png
}

fn resolve_lnk_target(path: &Path) -> Option<std::path::PathBuf> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{GUID, HSTRING, Interface};
    use windows::Win32::System::Com::{
        CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ,
    };
    use windows::Win32::UI::Shell::IShellLinkW;

    const CLSID_SHELL_LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    let wide_path: Vec<u16> = path.as_os_str().encode_wide().collect();
    unsafe {
        let shell_link: IShellLinkW =
            CoCreateInstance(&CLSID_SHELL_LINK, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = shell_link.cast().ok()?;
        persist
            .Load(&HSTRING::from_wide(&wide_path), STGM_READ)
            .ok()?;
        let mut buffer = [0u16; 1024];
        shell_link
            .GetPath(&mut buffer, std::ptr::null_mut(), 0)
            .ok()?;
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        if len == 0 {
            return None;
        }
        Some(std::path::PathBuf::from(String::from_utf16_lossy(
            &buffer[..len],
        )))
    }
}

unsafe fn hicon_to_png(hicon: *mut std::ffi::c_void) -> Option<Vec<u8>> {
    unsafe {

        let mut icon_info: ICONINFO = std::mem::zeroed();
        if GetIconInfo(hicon, &mut icon_info) == 0 {
            return None;
        }
        let result = (|| {
            if icon_info.hbmColor.is_null() {
                return None;
            }
            let mut bitmap: BITMAP = std::mem::zeroed();
            if GetObjectW(
                icon_info.hbmColor,
                std::mem::size_of::<BITMAP>() as i32,
                &mut bitmap as *mut _ as *mut _,
            ) == 0
            {
                return None;
            }
            let width = bitmap.bmWidth;
            let height = bitmap.bmHeight;
            if width <= 0 || height <= 0 || width > 256 || height > 256 {
                return None;
            }
            let hdc = GetDC(std::ptr::null_mut());
            if hdc.is_null() {
                return None;
            }
            let memdc = CreateCompatibleDC(hdc);
            if memdc.is_null() {
                ReleaseDC(std::ptr::null_mut(), hdc);
                return None;
            }
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = width;
            bmi.bmiHeader.biHeight = -height;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB;
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            let lines = GetDIBits(
                memdc,
                icon_info.hbmColor,
                0,
                height as u32,
                pixels.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            );
            DeleteDC(memdc);
            ReleaseDC(std::ptr::null_mut(), hdc);
            if lines == 0 {
                return None;
            }
            let mut has_alpha = false;
            for chunk in pixels.chunks_exact_mut(4) {
                chunk.swap(0, 2);
                if chunk[3] != 0 {
                    has_alpha = true;
                }
            }
            if !has_alpha {
                for chunk in pixels.chunks_exact_mut(4) {
                    chunk[3] = 255;
                }
            }
            let image = image::RgbaImage::from_raw(width as u32, height as u32, pixels)?;
            let mut png = Vec::new();
            image::DynamicImage::ImageRgba8(image)
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .ok()?;
            Some(png)
        })();
        if !icon_info.hbmColor.is_null() {
            DeleteObject(icon_info.hbmColor);
        }
        if !icon_info.hbmMask.is_null() {
            DeleteObject(icon_info.hbmMask);
        }
        result
    }
}
fn register_format(name: &str) -> u32 {
    let wide_name: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { RegisterClipboardFormatW(wide_name.as_ptr()) }
}

fn open_clipboard_with_retry() -> Result<(), String> {
    for attempt in 0..8 {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(8 + attempt * 4));
    }
    Err(std::io::Error::last_os_error().to_string())
}

fn clipboard_bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(format);
        if handle.is_null() {
            return None;
        }
        let pointer = GlobalLock(handle);
        if pointer.is_null() {
            return None;
        }
        let size = GlobalSize(handle);
        let bytes = if size > 0 {
            std::slice::from_raw_parts(pointer as *const u8, size).to_vec()
        } else {
            Vec::new()
        };
        GlobalUnlock(handle);
        Some(bytes)
    }
}

fn clipboard_wide_text(format: u32) -> Option<String> {
    let bytes = clipboard_bytes(format)?;
    if bytes.len() < 2 {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .collect();
    let len = units
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(units.len());
    Some(String::from_utf16_lossy(&units[..len]))
}

fn clipboard_named_text(name: &str) -> Option<String> {
    let format = register_format(name);
    if format == 0 || unsafe { IsClipboardFormatAvailable(format) } == 0 {
        return None;
    }
    let bytes = clipboard_bytes(format)?;
    let end = bytes.iter().position(|&byte| byte == 0).unwrap_or(bytes.len());
    if end == 0 {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes[..end]).to_string())
}

fn clipboard_is_confidential() -> bool {
    let exclude = register_format("ExcludeClipboardContentFromMonitorProcessing");
    if exclude != 0 && unsafe { IsClipboardFormatAvailable(exclude) } != 0 {
        return true;
    }
    let can_include = register_format("CanIncludeInClipboardHistory");
    if can_include != 0 && unsafe { IsClipboardFormatAvailable(can_include) } != 0 {
        if let Some(bytes) = clipboard_bytes(can_include) {
            if bytes.len() >= 4 {
                let value = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                if value == 0 {
                    return true;
                }
            }
        }
    }
    false
}

fn read_clipboard_files() -> Option<Vec<String>> {
    unsafe {
        let handle = GetClipboardData(CF_HDROP as u32);
        if handle.is_null() {
            return None;
        }
        let hdrop = handle as HDROP;
        let count = DragQueryFileW(hdrop, u32::MAX, std::ptr::null_mut(), 0);
        let mut files = Vec::new();
        for index in 0..count {
            let len = DragQueryFileW(hdrop, index, std::ptr::null_mut(), 0);
            if len == 0 {
                continue;
            }
            let mut buffer = vec![0u16; (len + 1) as usize];
            let written = DragQueryFileW(hdrop, index, buffer.as_mut_ptr(), len + 1);
            if written > 0 {
                files.push(String::from_utf16_lossy(&buffer[..written as usize]));
            }
        }
        Some(files)
    }
}

fn mask_channel(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = (mask >> shift) as u64;
    if max == 0 {
        return 0;
    }
    let value = ((pixel & mask) >> shift) as u64;
    ((value * 255 + max / 2) / max) as u8
}

fn dib_to_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.len() < 40 {
        return None;
    }
    let read_u32 = |offset: usize| -> Option<u32> {
        bytes
            .get(offset..offset + 4)
            .map(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
    };
    let read_i32 = |offset: usize| -> Option<i32> {
        bytes
            .get(offset..offset + 4)
            .map(|chunk| i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
    };
    let bi_size = read_u32(0)? as usize;
    let width = read_i32(4)?;
    let height_raw = read_i32(8)?;
    let planes = bytes
        .get(12..14)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))?;
    let bit_count = bytes
        .get(14..16)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))?;
    let compression = read_u32(16)?;
    let clr_used = read_u32(32)?;
    if bi_size < 40 || width <= 0 || height_raw == 0 || planes != 1 {
        return None;
    }
    if bit_count != 24 && bit_count != 32 {
        return None;
    }
    let top_down = height_raw < 0;
    let width = width as u32;
    let height = height_raw.unsigned_abs();
    let header_size = bi_size.min(bytes.len());
    let mut pixel_offset = header_size;
    let mut masks: Option<(u32, u32, u32)> = None;
    if compression == 3 {
        if bi_size >= 40 {
            masks = Some((read_u32(40)?, read_u32(44)?, read_u32(48)?));
            if bi_size == 40 {
                pixel_offset += 12;
            }
        } else {
            return None;
        }
    } else if compression != 0 {
        return None;
    }
    if bit_count <= 8 {
        let palette_entries = if clr_used == 0 {
            1usize << bit_count
        } else {
            clr_used as usize
        };
        pixel_offset += palette_entries * 4;
    }
    let stride = ((width as usize * bit_count as usize + 31) / 32) * 4;
    let needed = pixel_offset + stride * height as usize;
    if bytes.len() < needed {
        return None;
    }
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    let mut any_alpha = false;
    for y in 0..height as usize {
        let src_y = if top_down {
            y
        } else {
            height as usize - 1 - y
        };
        let row_start = pixel_offset + src_y * stride;
        let row = &bytes[row_start..row_start + stride];
        for x in 0..width as usize {
            let dst = (y * width as usize + x) * 4;
            if bit_count == 24 {
                rgba[dst] = row[x * 3 + 2];
                rgba[dst + 1] = row[x * 3 + 1];
                rgba[dst + 2] = row[x * 3];
                rgba[dst + 3] = 255;
            } else if let Some((red_mask, green_mask, blue_mask)) = masks {
                let pixel = u32::from_le_bytes([
                    row[x * 4],
                    row[x * 4 + 1],
                    row[x * 4 + 2],
                    row[x * 4 + 3],
                ]);
                rgba[dst] = mask_channel(pixel, red_mask);
                rgba[dst + 1] = mask_channel(pixel, green_mask);
                rgba[dst + 2] = mask_channel(pixel, blue_mask);
                rgba[dst + 3] = 255;
            } else {
                let alpha = row[x * 4 + 3];
                rgba[dst] = row[x * 4 + 2];
                rgba[dst + 1] = row[x * 4 + 1];
                rgba[dst + 2] = row[x * 4];
                rgba[dst + 3] = alpha;
                if alpha != 0 {
                    any_alpha = true;
                }
            }
        }
    }
    if bit_count == 32 && masks.is_none() && !any_alpha {
        for chunk in rgba.chunks_exact_mut(4) {
            chunk[3] = 255;
        }
    }
    Some((width, height, rgba))
}

fn rgba_to_png(width: u32, height: u32, rgba: Vec<u8>) -> Option<Vec<u8>> {
    let image = image::RgbaImage::from_raw(width, height, rgba)?;
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(image)
        .write_to(
            &mut std::io::Cursor::new(&mut png),
            image::ImageFormat::Png,
        )
        .ok()?;
    Some(png)
}

fn read_clipboard_image(format: u16) -> Option<ClipboardPayload> {
    let bytes = clipboard_bytes(format as u32)?;
    let (width, height, rgba) = dib_to_rgba(&bytes)?;
    let fingerprint = fingerprint_image(width, height, &rgba);
    let png = rgba_to_png(width, height, rgba)?;
    Some(ClipboardPayload::Image {
        png,
        width,
        height,
        fingerprint,
    })
}

pub fn read_clipboard(ignore_confidential: bool) -> Result<Option<ClipboardPayload>, String> {
    open_clipboard_with_retry()?;
    let result = (|| {
        if ignore_confidential && clipboard_is_confidential() {
            return Ok(None);
        }
        if unsafe { IsClipboardFormatAvailable(CF_HDROP as u32) } != 0 {
            if let Some(files) = read_clipboard_files() {
                if !files.is_empty() {
                    return Ok(Some(ClipboardPayload::Files(files)));
                }
            }
        }
        let has_dibv5 = unsafe { IsClipboardFormatAvailable(CF_DIBV5 as u32) } != 0;
        let has_dib = unsafe { IsClipboardFormatAvailable(CF_DIB as u32) } != 0;
        if has_dibv5 || has_dib {
            let format = if has_dibv5 { CF_DIBV5 } else { CF_DIB };
            if let Some(payload) = read_clipboard_image(format) {
                return Ok(Some(payload));
            }
        }
        if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT as u32) } != 0 {
            if let Some(text) = clipboard_wide_text(CF_UNICODETEXT as u32) {
                if !text.is_empty() {
                    let html = clipboard_named_text("HTML Format");
                    let rtf = clipboard_named_text("Rich Text Format");
                    return Ok(Some(ClipboardPayload::Text { text, html, rtf }));
                }
            }
        }
        Ok(None)
    })();
    unsafe {
        CloseClipboard();
    }
    result
}

fn set_clipboard_bytes(format: u32, bytes: &[u8]) -> Result<(), String> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1));
        if memory.is_null() {
            return Err("GlobalAlloc failed".to_string());
        }
        let pointer = GlobalLock(memory);
        if pointer.is_null() {
            GlobalFree(memory);
            return Err("GlobalLock failed".to_string());
        }
        if !bytes.is_empty() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer as *mut u8, bytes.len());
        }
        GlobalUnlock(memory);
        if SetClipboardData(format, memory).is_null() {
            GlobalFree(memory);
            return Err("SetClipboardData failed".to_string());
        }
    }
    Ok(())
}

fn wide_bytes(text: &str) -> Vec<u8> {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    units.push(0);
    let mut bytes = Vec::with_capacity(units.len() * 2);
    for unit in units {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

fn rgba_to_dib(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let pixel_size = width as usize * height as usize * 4;
    let mut dib = vec![0u8; 40 + pixel_size];
    dib[0..4].copy_from_slice(&40u32.to_le_bytes());
    dib[4..8].copy_from_slice(&(width as i32).to_le_bytes());
    dib[8..12].copy_from_slice(&(height as i32).to_le_bytes());
    dib[12..14].copy_from_slice(&1u16.to_le_bytes());
    dib[14..16].copy_from_slice(&32u16.to_le_bytes());
    dib[16..20].copy_from_slice(&0u32.to_le_bytes());
    dib[20..24].copy_from_slice(&(pixel_size as u32).to_le_bytes());
    for y in 0..height as usize {
        let src_y = height as usize - 1 - y;
        for x in 0..width as usize {
            let src = (src_y * width as usize + x) * 4;
            let dst = 40 + (y * width as usize + x) * 4;
            dib[dst] = rgba[src + 2];
            dib[dst + 1] = rgba[src + 1];
            dib[dst + 2] = rgba[src];
            dib[dst + 3] = 255;
        }
    }
    dib
}

fn build_dropfiles(files: &[String]) -> Vec<u8> {
    let mut wide_paths: Vec<u16> = Vec::new();
    for file in files {
        wide_paths.extend(file.encode_utf16());
        wide_paths.push(0);
    }
    wide_paths.push(0);
    let header_size = std::mem::size_of::<DROPFILES>();
    let mut bytes = vec![0u8; header_size + wide_paths.len() * 2];
    let drop = DROPFILES {
        pFiles: header_size as u32,
        pt: POINT { x: 0, y: 0 },
        fNC: 0,
        fWide: 1,
    };
    unsafe {
        std::ptr::write_unaligned(bytes.as_mut_ptr() as *mut DROPFILES, drop);
    }
    for (index, unit) in wide_paths.iter().enumerate() {
        let offset = header_size + index * 2;
        bytes[offset..offset + 2].copy_from_slice(&unit.to_le_bytes());
    }
    bytes
}

pub fn write_clipboard(payload: &ClipboardPayload) -> Result<(), String> {
    open_clipboard_with_retry()?;
    let result = (|| {
        if unsafe { EmptyClipboard() } == 0 {
            return Err("EmptyClipboard failed".to_string());
        }
        match payload {
            ClipboardPayload::Text { text, html, rtf } => {
                set_clipboard_bytes(CF_UNICODETEXT as u32, &wide_bytes(text))?;
                if let Some(html) = html {
                    let format = register_format("HTML Format");
                    if format != 0 {
                        let mut bytes = html.as_bytes().to_vec();
                        if bytes.last() != Some(&0) {
                            bytes.push(0);
                        }
                        set_clipboard_bytes(format, &bytes)?;
                    }
                }
                if let Some(rtf) = rtf {
                    let format = register_format("Rich Text Format");
                    if format != 0 {
                        let mut bytes = rtf.as_bytes().to_vec();
                        if bytes.last() != Some(&0) {
                            bytes.push(0);
                        }
                        set_clipboard_bytes(format, &bytes)?;
                    }
                }
            }
            ClipboardPayload::Image { png, .. } => {
                let decoded = image::load_from_memory_with_format(png, image::ImageFormat::Png)
                    .map_err(|error| error.to_string())?;
                let rgba = decoded.to_rgba8();
                let (width, height) = rgba.dimensions();
                let dib = rgba_to_dib(width, height, rgba.as_raw());
                set_clipboard_bytes(CF_DIB as u32, &dib)?;
            }
            ClipboardPayload::Files(files) => {
                let bytes = build_dropfiles(files);
                set_clipboard_bytes(CF_HDROP as u32, &bytes)?;
            }
        }
        Ok(())
    })();
    unsafe {
        CloseClipboard();
    }
    result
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
        GetWindowThreadProcessId(hwnd, &mut pid);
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
    if hwnd != 0 {
        unsafe {
            SetForegroundWindow(hwnd as HWND);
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

unsafe extern "system" fn clipboard_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

pub struct ClipboardWatcher {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl ClipboardWatcher {
    pub fn start(sender: Sender<()>) -> Result<Self, String> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let join = thread::spawn(move || {
            let class_name: Vec<u16> = "MestlauchClipboardListener"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let window_name: Vec<u16> = "MestlauchClipboardListener"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
            let window_class = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(clipboard_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            unsafe {
                RegisterClassW(&window_class);
            }
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    window_name.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    std::ptr::null_mut(),
                    hinstance,
                    std::ptr::null(),
                )
            };
            if hwnd.is_null() {
                let _ = ready_tx.send(Err(std::io::Error::last_os_error().to_string()));
                return;
            }
            if unsafe { AddClipboardFormatListener(hwnd) } == 0 {
                let error = std::io::Error::last_os_error().to_string();
                unsafe {
                    DestroyWindow(hwnd);
                }
                let _ = ready_tx.send(Err(error));
                return;
            }
            let thread_id = unsafe { GetCurrentThreadId() };
            let _ = ready_tx.send(Ok(thread_id));
            let mut message: MSG = unsafe { std::mem::zeroed() };
            loop {
                let result = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
                if result <= 0 {
                    break;
                }
                if message.message == WM_CLIPBOARDUPDATE {
                    let _ = sender.try_send(());
                }
            }
            unsafe {
                RemoveClipboardFormatListener(hwnd);
                DestroyWindow(hwnd);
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
            Err(_) => Err("clipboard watcher thread stopped before starting".to_string()),
        }
    }
}

impl Drop for ClipboardWatcher {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

const TRAY_CALLBACK_MESSAGE: u32 = WM_APP + 1;
const TRAY_MENU_OPEN: usize = 1;
const TRAY_MENU_CLIPBOARD: usize = 2;
const TRAY_MENU_SETTINGS: usize = 3;
const TRAY_MENU_QUIT: usize = 4;

static TRAY_SENDER: Mutex<Option<Sender<TrayEvent>>> = Mutex::new(None);
static TRAY_ICON: AtomicIsize = AtomicIsize::new(0);
static TRAY_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static TRAY_FOREGROUND: AtomicIsize = AtomicIsize::new(0);

fn tray_capture_foreground() {
    let foreground = unsafe { GetForegroundWindow() };
    TRAY_FOREGROUND.store(foreground as isize, Ordering::Relaxed);
}

pub fn take_tray_foreground() -> Option<isize> {
    let value = TRAY_FOREGROUND.swap(0, Ordering::Relaxed);
    if value == 0 {
        None
    } else {
        Some(value)
    }
}

pub fn is_tray_foreground(hwnd: Option<isize>) -> bool {
    let Some(hwnd) = hwnd else {
        return false;
    };
    if hwnd == 0 {
        return false;
    }
    let mut buffer = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd as HWND, buffer.as_mut_ptr(), buffer.len() as i32) };
    if len <= 0 {
        return false;
    }
    let class = String::from_utf16_lossy(&buffer[..len as usize]);
    matches!(
        class.as_str(),
        "MestlauchTrayWindow" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

fn tray_send(event: TrayEvent) {
    if let Ok(guard) = TRAY_SENDER.lock() {
        if let Some(sender) = guard.as_ref() {
            let _ = sender.try_send(event);
        }
    }
}

fn tray_add_icon(hwnd: HWND, hicon: HICON) {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = TRAY_CALLBACK_MESSAGE;
    data.hIcon = hicon;
    for (slot, ch) in data.szTip.iter_mut().zip("Mestlauch".encode_utf16()) {
        *slot = ch;
    }
    let added = unsafe { Shell_NotifyIconW(NIM_ADD, &data) };
    if added == 0 {
        eprintln!("mestlauch: failed to add system tray icon");
    }
}

fn tray_remove_icon(hwnd: HWND) {
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

fn tray_show_menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let open: Vec<u16> = "Open Mestlauch"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let clipboard: Vec<u16> = "Clipboard History"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let settings: Vec<u16> = "Settings"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let quit: Vec<u16> = "Quit Mestlauch"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        AppendMenuW(menu, MF_STRING, TRAY_MENU_OPEN, open.as_ptr());
        AppendMenuW(menu, MF_STRING, TRAY_MENU_CLIPBOARD, clipboard.as_ptr());
        AppendMenuW(menu, MF_STRING, TRAY_MENU_SETTINGS, settings.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, TRAY_MENU_QUIT, quit.as_ptr());
        let mut point: POINT = std::mem::zeroed();
        GetCursorPos(&mut point);
        SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            point.x,
            point.y,
            0,
            hwnd,
            std::ptr::null(),
        ) as usize;
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        match command {
            TRAY_MENU_OPEN => tray_send(TrayEvent::Toggle),
            TRAY_MENU_CLIPBOARD => tray_send(TrayEvent::Clipboard),
            TRAY_MENU_SETTINGS => tray_send(TrayEvent::Settings),
            TRAY_MENU_QUIT => tray_send(TrayEvent::Quit),
            _ => {}
        }
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let taskbar_created = TRAY_TASKBAR_CREATED.load(Ordering::Relaxed);
        if taskbar_created != 0 && msg == taskbar_created {
            let hicon = TRAY_ICON.load(Ordering::Relaxed) as HICON;
            if !hicon.is_null() {
                tray_add_icon(hwnd, hicon);
            }
            return 0;
        }
        match msg {
            TRAY_CALLBACK_MESSAGE => {
                let event = (lparam & 0xFFFF) as u32;
                match event {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                        tray_capture_foreground();
                        tray_send(TrayEvent::Toggle);
                    }
                    WM_RBUTTONUP | WM_CONTEXTMENU => {
                        tray_capture_foreground();
                        tray_show_menu(hwnd);
                    }
                    _ => {}
                }
                0
            }
            WM_CONTEXTMENU => {
                tray_capture_foreground();
                tray_show_menu(hwnd);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

pub struct TrayIcon {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl TrayIcon {
    pub fn start(sender: Sender<TrayEvent>) -> Result<Self, String> {
        if let Ok(mut guard) = TRAY_SENDER.lock() {
            *guard = Some(sender);
        }
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let join = thread::spawn(move || {
            let class_name: Vec<u16> = "MestlauchTrayWindow"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let window_name: Vec<u16> = "MestlauchTrayWindow"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
            let window_class = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(tray_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            unsafe {
                RegisterClassW(&window_class);
            }
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class_name.as_ptr(),
                    window_name.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    hinstance,
                    std::ptr::null(),
                )
            };
            if hwnd.is_null() {
                let _ = ready_tx.send(Err(std::io::Error::last_os_error().to_string()));
                return;
            }
            let taskbar_name: Vec<u16> = "TaskbarCreated"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let taskbar_message = unsafe { RegisterWindowMessageW(taskbar_name.as_ptr()) };
            TRAY_TASKBAR_CREATED.store(taskbar_message, Ordering::Relaxed);
            const APP_ICON_RESOURCE_ID: usize = 1;
            let hicon = unsafe {
                LoadImageW(
                    hinstance,
                    APP_ICON_RESOURCE_ID as *const u16,
                    IMAGE_ICON,
                    GetSystemMetrics(SM_CXSMICON),
                    GetSystemMetrics(SM_CYSMICON),
                    LR_DEFAULTCOLOR,
                ) as HICON
            };
            if hicon.is_null() {
                let error = std::io::Error::last_os_error().to_string();
                unsafe {
                    DestroyWindow(hwnd);
                }
                let _ = ready_tx.send(Err(error));
                return;
            }
            TRAY_ICON.store(hicon as isize, Ordering::Relaxed);
            tray_add_icon(hwnd, hicon);
            let thread_id = unsafe { GetCurrentThreadId() };
            let _ = ready_tx.send(Ok(thread_id));
            let mut message: MSG = unsafe { std::mem::zeroed() };
            loop {
                let result = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
                if result <= 0 {
                    break;
                }
                unsafe {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            tray_remove_icon(hwnd);
            unsafe {
                DestroyIcon(hicon);
                DestroyWindow(hwnd);
            }
            TRAY_ICON.store(0, Ordering::Relaxed);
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
            Err(_) => Err("tray icon thread stopped before starting".to_string()),
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn format_local_datetime(timestamp: f64) -> String {
    use crate::core::clipboard::{format_datetime_parts, utc_datetime_parts, DateTimeParts};
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    use windows_sys::Win32::System::Time::FileTimeToSystemTime;

    let to_parts = |time: &SYSTEMTIME| DateTimeParts {
        year: time.wYear as i32,
        month: time.wMonth as u32,
        day: time.wDay as u32,
        hour: time.wHour as u32,
        minute: time.wMinute as u32,
        second: time.wSecond as u32,
    };
    unsafe {
        let mut now_time: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut now_time);
        let filetime_value = ((timestamp.max(0.0) + 11_644_473_600.0) * 10_000_000.0) as u64;
        let utc_filetime = FILETIME {
            dwLowDateTime: (filetime_value & 0xFFFF_FFFF) as u32,
            dwHighDateTime: (filetime_value >> 32) as u32,
        };
        let mut local_filetime: FILETIME = std::mem::zeroed();
        let mut local_time: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToLocalFileTime(&utc_filetime, &mut local_filetime) != 0
            && FileTimeToSystemTime(&local_filetime, &mut local_time) != 0
        {
            format_datetime_parts(to_parts(&local_time), to_parts(&now_time))
        } else {
            format_datetime_parts(
                utc_datetime_parts(timestamp),
                utc_datetime_parts(crate::app::now_secs()),
            )
        }
    }
}

#[cfg(test)]
mod clipboard_tests {
    use super::*;

    #[test]
    fn dib_roundtrip_preserves_pixels() {
        let rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
        ];
        let dib = rgba_to_dib(2, 2, &rgba);
        let (width, height, decoded) = dib_to_rgba(&dib).expect("dib decodes");
        assert_eq!((width, height), (2, 2));
        assert_eq!(decoded, rgba);
    }

    #[test]
    fn dib_decodes_24bpp_bottom_up() {
        let mut dib = vec![0u8; 40 + 8];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&2i32.to_le_bytes());
        dib[8..12].copy_from_slice(&1i32.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());
        dib[40..43].copy_from_slice(&[0, 0, 255]);
        dib[43..46].copy_from_slice(&[0, 255, 0]);
        let (width, height, rgba) = dib_to_rgba(&dib).expect("dib decodes");
        assert_eq!((width, height), (2, 1));
        assert_eq!(rgba, vec![255, 0, 0, 255, 0, 255, 0, 255]);
    }

    #[test]
    fn dib_decodes_top_down_32bpp() {
        let mut dib = vec![0u8; 40 + 8];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&2i32.to_le_bytes());
        dib[8..12].copy_from_slice(&(-1i32).to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib[40..44].copy_from_slice(&[10, 20, 30, 128]);
        dib[44..48].copy_from_slice(&[40, 50, 60, 200]);
        let (width, height, rgba) = dib_to_rgba(&dib).expect("dib decodes");
        assert_eq!((width, height), (2, 1));
        assert_eq!(rgba, vec![30, 20, 10, 128, 60, 50, 40, 200]);
    }

    #[test]
    fn dropfiles_contains_wide_paths() {
        let files = vec!["C:\\one.txt".to_string(), "C:\\two.txt".to_string()];
        let bytes = build_dropfiles(&files);
        let header_size = std::mem::size_of::<DROPFILES>();
        assert_eq!(bytes.len(), header_size + (files[0].len() + 1 + files[1].len() + 1 + 1) * 2);
        let drop = unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const DROPFILES) };
        let p_files = drop.pFiles;
        let f_wide = drop.fWide;
        assert_eq!(p_files as usize, header_size);
        assert_eq!(f_wide, 1);
        let units: Vec<u16> = bytes[header_size..]
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        let text = String::from_utf16_lossy(&units);
        assert!(text.contains("C:\\one.txt"));
        assert!(text.contains("C:\\two.txt"));
    }
}
