use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    self, AtomEnum, ConfigureWindowAux, ConnectionExt as _, InputFocus, StackMode,
    Window as XWindow,
};

use super::x11;
use super::{agent_dry_run, find_program};

fn previous_window() -> &'static Mutex<Option<u32>> {
    static PREVIOUS: OnceLock<Mutex<Option<u32>>> = OnceLock::new();
    PREVIOUS.get_or_init(|| Mutex::new(None))
}

fn store_previous_window(window: u32) {
    if let Ok(mut guard) = previous_window().lock() {
        *guard = Some(window);
    }
}

fn take_previous_window() -> Option<u32> {
    previous_window()
        .lock()
        .ok()
        .and_then(|mut guard| guard.take())
}

pub fn window_hwnd(window: &gpui_kit::Window) -> Option<isize> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Xcb(handle) => Some(handle.window.get() as isize),
        RawWindowHandle::Xlib(handle) => Some(handle.window as isize),
        _ => None,
    }
}

pub fn show_window(window: &gpui_kit::Window) {
    if crate::runtime::is_agent() {
        return;
    }
    if let Some(hwnd) = window_hwnd(window) {
        let _ = x11_show_window(hwnd as XWindow);
    } else {
        window.activate_window();
    }
}

fn x11_show_window(window: XWindow) -> Result<(), String> {
    let conn = x11::connect()?;
    let root = x11::root(&conn);
    let active = x11::intern(&conn, "_NET_ACTIVE_WINDOW")?;
    let previous = x11::get_property_32(&conn, false, root, active, AtomEnum::WINDOW)
        .ok()
        .flatten()
        .and_then(|values| values.first().copied())
        .filter(|value| *value != 0 && *value != window)
        .or_else(|| {
            conn.get_input_focus()
                .ok()?
                .reply()
                .ok()
                .map(|reply| reply.focus)
                .filter(|focus| *focus > 2 && *focus != window)
        });
    if let Some(previous) = previous {
        store_previous_window(previous);
    }
    let override_redirect = conn
        .get_window_attributes(window)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|attributes| attributes.override_redirect)
        .unwrap_or(false);
    conn.map_window(window).map_err(|error| error.to_string())?;
    let _ = conn.configure_window(
        window,
        &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE),
    );
    if override_redirect {
        let _ = conn.set_input_focus(InputFocus::POINTER_ROOT, window, 0u32);
    } else {
        let event = xproto::ClientMessageEvent::new(32, window, active, [2u32, 0, 0, 0, 0]);
        let _ = x11::send_client_message(&conn, root, event);
    }
    conn.flush().map_err(|error| error.to_string())
}

pub fn hide_window(window: &gpui_kit::Window) {
    if let Some(hwnd) = window_hwnd(window) {
        let x_window = hwnd as XWindow;
        if let Ok(conn) = x11::connect() {
            let was_focused = conn
                .get_input_focus()
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .map(|reply| reply.focus == x_window)
                .unwrap_or(false);
            let _ = conn.unmap_window(x_window);
            let _ = conn.flush();
            if was_focused {
                if let Some(previous) = take_previous_window() {
                    if let Ok(active) = x11::intern(&conn, "_NET_ACTIVE_WINDOW") {
                        let root = x11::root(&conn);
                        let event = xproto::ClientMessageEvent::new(
                            32,
                            previous,
                            active,
                            [1u32, 0, 0, 0, 0],
                        );
                        let _ = x11::send_client_message(&conn, root, event);
                    }
                    let _ = conn.set_input_focus(InputFocus::POINTER_ROOT, previous, 0u32);
                    let _ = conn.flush();
                }
            }
        }
        return;
    }
    // Wayland clients cannot unmap a toplevel directly. Minimizing is the
    // closest equivalent and activation restores it.
    window.minimize_window();
}

pub fn move_window(window: &gpui_kit::Window, origin: gpui_kit::Point<gpui_kit::Pixels>) {
    if crate::runtime::is_agent() {
        return;
    }
    let Some(hwnd) = window_hwnd(window) else {
        return;
    };
    let scale = window.scale_factor();
    let x = (origin.x.as_f32() * scale).round() as i32;
    let y = (origin.y.as_f32() * scale).round() as i32;
    if let Ok(conn) = x11::connect() {
        let _ = conn.configure_window(
            hwnd as XWindow,
            &ConfigureWindowAux::new().x(x).y(y),
        );
        let _ = conn.flush();
    }
}

pub fn window_frame_padding() -> f32 {
    if !crate::platform::uses_x11_window() {
        return 40.0;
    }
    let Ok(conn) = x11::connect() else {
        return 0.0;
    };
    let root = x11::root(&conn);
    let Ok(atoms) = x11::intern_many(&conn, &["_NET_SUPPORTED", "_GTK_FRAME_EXTENTS"]) else {
        return 0.0;
    };
    let supported = x11::get_property_32(&conn, false, root, atoms[0], AtomEnum::ATOM)
        .ok()
        .flatten()
        .unwrap_or_default();
    if !supported.contains(&atoms[1]) {
        return 0.0;
    }
    let mut compositor = false;
    for name in ["_NET_WM_CM_S0".to_string(), format!("_NET_WM_CM_S{root}")] {
        if let Ok(atom) = x11::intern(&conn, &name) {
            if let Ok(cookie) = conn.get_selection_owner(atom) {
                if let Ok(reply) = cookie.reply() {
                    compositor = reply.owner != 0;
                }
            }
        }
        if compositor {
            break;
        }
    }
    if !compositor {
        if let Ok(atom) = x11::intern(&conn, "_NET_WM_CM_OWNER") {
            if let Ok(cookie) = conn.get_property(false, root, atom, AtomEnum::WINDOW, 0, 1) {
                if let Ok(reply) = cookie.reply() {
                    compositor = reply.value_len > 0;
                }
            }
        }
    }
    if compositor { 40.0 } else { 0.0 }
}

pub fn hide_from_taskbar(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let window = hwnd as XWindow;
    let Ok(conn) = x11::connect() else {
        return;
    };
    let override_redirect = conn
        .get_window_attributes(window)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|attributes| attributes.override_redirect)
        .unwrap_or(false);
    if override_redirect {
        return;
    }
    let root = x11::root(&conn);
    let Ok(atoms) = x11::intern_many(
        &conn,
        &[
            "_NET_WM_STATE",
            "_NET_WM_STATE_SKIP_TASKBAR",
            "_NET_WM_STATE_SKIP_PAGER",
            "_NET_WM_WINDOW_TYPE",
            "_NET_WM_WINDOW_TYPE_UTILITY",
        ],
    ) else {
        return;
    };
    let state_atom = atoms[0];
    let skip_taskbar = atoms[1];
    let skip_pager = atoms[2];
    let window_type = atoms[3];
    let utility = atoms[4];
    let _ = x11::change_property_32(&conn, window, window_type, AtomEnum::ATOM, &[utility]);
    let mut states = x11::get_property_32(&conn, false, window, state_atom, AtomEnum::ATOM)
        .ok()
        .flatten()
        .unwrap_or_default();
    for atom in [skip_taskbar, skip_pager] {
        if !states.contains(&atom) {
            states.push(atom);
        }
    }
    let _ = x11::change_property_32(&conn, window, state_atom, AtomEnum::ATOM, &states);
    for atom in [skip_taskbar, skip_pager] {
        let event = xproto::ClientMessageEvent::new(32, window, state_atom, [1u32, atom, 0, 1, 0]);
        let _ = x11::send_client_message(&conn, root, event);
    }
}

pub fn apply_window_effects(_hwnd: isize, _material: crate::core::settings::BackgroundMaterial) {
    // Linux compositors map materials to GPU background appearance through
    // GPUI's window background API rather than a per-window effect call.
}

pub fn apply_window_icon(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    const ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");
    let Ok(image) = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png) else {
        return;
    };
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    let mut property = Vec::with_capacity(2 + (width * height) as usize);
    property.push(width);
    property.push(height);
    for pixel in rgba.pixels() {
        let [r, g, b, a] = pixel.0;
        property.push(((a as u32) << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32);
    }
    let Ok(conn) = x11::connect() else {
        return;
    };
    let Ok(atom) = x11::intern(&conn, "_NET_WM_ICON") else {
        return;
    };
    let _ = x11::change_property_32(&conn, hwnd as XWindow, atom, AtomEnum::CARDINAL, &property);
    let _ = conn.flush();
}

pub fn foreground_window() -> Option<isize> {
    let conn = x11::connect().ok()?;
    let root = x11::root(&conn);
    let active = x11::intern(&conn, "_NET_ACTIVE_WINDOW").ok()?;
    let values = x11::get_property_32(&conn, false, root, active, AtomEnum::WINDOW)
        .ok()
        .flatten()?;
    let window = *values.first()?;
    (window != 0).then_some(window as isize)
}

pub fn foreground_app_name() -> Option<String> {
    let window = foreground_window()? as XWindow;
    let conn = x11::connect().ok()?;
    let pid_atom = x11::intern(&conn, "_NET_WM_PID").ok()?;
    let pid = x11::get_property_32(&conn, false, window, pid_atom, AtomEnum::CARDINAL)
        .ok()
        .flatten()
        .and_then(|values| values.first().copied());
    if let Some(pid) = pid {
        if pid == std::process::id() {
            return None;
        }
        if pid != 0 {
            if let Ok(comm) = std::fs::read_to_string(format!("/proc/{pid}/comm")) {
                let comm = comm.trim();
                if !comm.is_empty() {
                    if comm.eq_ignore_ascii_case("mestlauch") {
                        return None;
                    }
                    return Some(comm.to_string());
                }
            }
        }
    }
    let class_atom = x11::intern(&conn, "WM_CLASS").ok()?;
    let (_, _, value) =
        x11::get_property_raw(&conn, false, window, class_atom, AtomEnum::STRING, 1024)
            .ok()
            .flatten()?;
    let parts: Vec<&[u8]> = value
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .collect();
    let name = parts.last()?;
    let name = String::from_utf8_lossy(name).trim().to_string();
    if name.is_empty() || name.eq_ignore_ascii_case("mestlauch") {
        None
    } else {
        Some(name)
    }
}

pub fn paste_to_window(hwnd: isize) -> Result<(), String> {
    if agent_dry_run("paste to window", &format!("hwnd={hwnd}")) {
        return Ok(());
    }
    let mut errors = Vec::new();
    if hwnd != 0 {
        match x11_paste(hwnd as XWindow) {
            Ok(()) => return Ok(()),
            Err(error) => errors.push(error),
        }
    }
    if let Some(wtype) = find_program("wtype") {
        let status = std::process::Command::new(wtype)
            .args(["-M", "ctrl", "-k", "v", "-m", "ctrl"])
            .status();
        if matches!(status, Ok(status) if status.success()) {
            return Ok(());
        }
        errors.push("wtype failed".to_string());
    }
    if let Some(ydotool) = find_program("ydotool") {
        let status = std::process::Command::new(ydotool)
            .args(["key", "29:1", "47:1", "47:0", "29:0"])
            .status();
        if matches!(status, Ok(status) if status.success()) {
            return Ok(());
        }
        errors.push("ydotool failed".to_string());
    }
    if errors.is_empty() {
        Err("automatic paste is not available in this Wayland session; the item is on the clipboard".to_string())
    } else {
        Err(format!(
            "automatic paste failed ({}); the item is on the clipboard",
            errors.join("; ")
        ))
    }
}

fn x11_paste(window: XWindow) -> Result<(), String> {
    let conn = x11::connect()?;
    let root = x11::root(&conn);
    let active = x11::intern(&conn, "_NET_ACTIVE_WINDOW")?;
    let event = xproto::ClientMessageEvent::new(32, window, active, [1u32, 0, 0, 0, 0]);
    let _ = x11::send_client_message(&conn, root, event);
    std::thread::sleep(Duration::from_millis(70));
    let (ctrl, v) = keycodes_for(&conn, &[0xffe3, 0xffe4], &[0x76, 0x56])?;
    let reply = conn
        .xtest_get_version(2, 2)
        .map_err(|error| error.to_string())?
        .reply()
        .map_err(|error| error.to_string())?;
    if reply.major_version == 0 && reply.minor_version == 0 {
        return Err("XTEST extension is unavailable".to_string());
    }
    use x11rb::protocol::xtest::ConnectionExt as _;
    let _ = conn
        .xtest_fake_input(xproto::KEY_PRESS_EVENT, ctrl, 0, root, 0, 0, 0)
        .map_err(|error| error.to_string())?;
    let _ = conn
        .xtest_fake_input(xproto::KEY_PRESS_EVENT, v, 0, root, 0, 0, 0)
        .map_err(|error| error.to_string())?;
    let _ = conn
        .xtest_fake_input(xproto::KEY_RELEASE_EVENT, v, 0, root, 0, 0, 0)
        .map_err(|error| error.to_string())?;
    let _ = conn
        .xtest_fake_input(xproto::KEY_RELEASE_EVENT, ctrl, 0, root, 0, 0, 0)
        .map_err(|error| error.to_string())?;
    conn.flush().map_err(|error| error.to_string())
}

fn keycodes_for(
    conn: &x11rb::rust_connection::RustConnection,
    ctrl_keysyms: &[u32],
    v_keysyms: &[u32],
) -> Result<(u8, u8), String> {
    let setup = conn.setup();
    let min = setup.min_keycode;
    let max = setup.max_keycode;
    let count = max.saturating_sub(min) + 1;
    let reply = conn
        .get_keyboard_mapping(min, count)
        .map_err(|error| error.to_string())?
        .reply()
        .map_err(|error| error.to_string())?;
    let per = reply.keysyms_per_keycode as usize;
    if per == 0 {
        return Err("empty keyboard mapping".to_string());
    }
    let find = |targets: &[u32]| -> Option<u8> {
        for column in 0..per {
            for (index, chunk) in reply.keysyms.chunks_exact(per).enumerate() {
                if targets.contains(&chunk[column]) {
                    let keycode = min as usize + index;
                    if let Ok(keycode) = u8::try_from(keycode) {
                        return Some(keycode);
                    }
                }
            }
        }
        None
    };
    let ctrl = find(ctrl_keysyms).ok_or_else(|| "could not find the Control key".to_string())?;
    let v = find(v_keysyms).ok_or_else(|| "could not find the V key".to_string())?;
    Ok((ctrl, v))
}

