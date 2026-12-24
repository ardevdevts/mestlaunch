use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::thread::{self, JoinHandle};

use async_channel::Sender;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetClassNameW, GetCursorPos, GetForegroundWindow,
    GetMessageW, GetSystemMetrics, LoadImageW, PostMessageW, PostQuitMessage,
    PostThreadMessageW, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
    TrackPopupMenu, TranslateMessage, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, MF_SEPARATOR, MF_STRING,
    MSG, SM_CXSMICON, SM_CYSMICON, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP,
    WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_QUIT, WM_RBUTTONUP,
    WNDCLASSW,
};

use crate::platform::TrayEvent;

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
