use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use async_channel::Sender;
use windows_sys::Win32::Foundation::{GlobalFree, HWND, LPARAM, LRESULT, POINT, WPARAM};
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
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetMessageW, PostThreadMessageW,
    RegisterClassW, HWND_MESSAGE, MSG, WM_CLIPBOARDUPDATE, WM_QUIT, WNDCLASSW,
};

use crate::core::clipboard::{fingerprint_image, ClipboardPayload};

pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    if super::agent_dry_run("clipboard copy", &format!("{} chars", text.chars().count())) {
        return Ok(());
    }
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
    if crate::runtime::is_agent() {
        return Ok(None);
    }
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
    let detail = match payload {
        ClipboardPayload::Text { text, .. } => format!("{} chars", text.chars().count()),
        ClipboardPayload::Image { width, height, .. } => format!("{width}x{height} image"),
        ClipboardPayload::Files(files) => format!("{} files", files.len()),
    };
    if super::agent_dry_run("clipboard write", &detail) {
        return Ok(());
    }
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
