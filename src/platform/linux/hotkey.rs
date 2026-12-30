use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use async_channel::Sender;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, GrabMode, ModMask};
use x11rb::rust_connection::RustConnection;

use crate::core::hotkey::{Hotkey, HotkeyModifiers};

use super::x11;

pub struct GlobalHotkey {
    inner: Inner,
}

enum Inner {
    X11 {
        stop: Arc<AtomicBool>,
        join: Option<JoinHandle<()>>,
    },
    Portal {
        stop: Option<Sender<()>>,
        join: Option<JoinHandle<()>>,
    },
    KGlobalAccel {
        stop: Option<Sender<()>>,
        join: Option<JoinHandle<()>>,
    },
}

impl GlobalHotkey {
    pub fn register(hotkey: &Hotkey, event_id: u32, sender: Sender<u32>) -> Result<Self, String> {
        if is_kde_session() {
            return register_kglobalaccel(hotkey, event_id, sender);
        }
        if x11::is_wayland_session() {
            register_portal(hotkey, event_id, sender)
        } else {
            register_x11(hotkey, event_id, sender)
        }
    }
}

impl Drop for GlobalHotkey {
    fn drop(&mut self) {
        match &mut self.inner {
            Inner::X11 { stop, join } => {
                stop.store(true, Ordering::Relaxed);
                if let Some(join) = join.take() {
                    let _ = join.join();
                }
            }
            Inner::Portal { stop, join } | Inner::KGlobalAccel { stop, join } => {
                if let Some(stop) = stop.take() {
                    let _ = stop.try_send(());
                }
                if let Some(join) = join.take() {
                    let _ = join.join();
                }
            }
        }
    }
}

fn is_kde_session() -> bool {
    if std::env::var_os("KDE_FULL_SESSION").is_some() {
        return true;
    }
    for name in ["XDG_CURRENT_DESKTOP", "DESKTOP_SESSION"] {
        if let Ok(value) = std::env::var(name) {
            let value = value.to_ascii_lowercase();
            if value.contains("kde") || value.contains("plasma") {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// X11 global hotkeys

fn register_x11(
    hotkey: &Hotkey,
    event_id: u32,
    sender: Sender<u32>,
) -> Result<GlobalHotkey, String> {
    let base = x11_modifiers(hotkey.modifiers);
    let keysym = x11_keysym(&hotkey.key)
        .ok_or_else(|| format!("Unsupported hotkey {}", hotkey.display()))?;
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let hotkey_thread = hotkey.clone();
    let join = thread::spawn(move || {
        x11_hotkey_thread(
            hotkey_thread,
            base,
            keysym,
            event_id,
            sender,
            stop_thread,
            ready_tx,
        );
    });
    match ready_rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(GlobalHotkey {
            inner: Inner::X11 {
                stop,
                join: Some(join),
            },
        }),
        Ok(Err(error)) => {
            let _ = join.join();
            Err(error)
        }
        Err(_) => {
            stop.store(true, Ordering::Relaxed);
            Err("hotkey thread stopped before registering".to_string())
        }
    }
}

fn x11_hotkey_thread(
    hotkey: Hotkey,
    base: ModMask,
    keysym: u32,
    event_id: u32,
    sender: Sender<u32>,
    stop: Arc<AtomicBool>,
    ready: mpsc::Sender<Result<(), String>>,
) {
    let conn = match x11::connect() {
        Ok(conn) => conn,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let root = x11::root(&conn);
    let keycode = match keycode_for_keysym(&conn, keysym) {
        Ok(Some(keycode)) => keycode,
        Ok(None) => {
            let _ = ready.send(Err(format!(
                "Could not map {} to a keyboard key",
                hotkey.display()
            )));
            return;
        }
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    // Grab with Caps Lock and Num Lock combinations so lock state does not
    // swallow the shortcut.
    let lock_masks = [
        ModMask::from(0u16),
        ModMask::LOCK,
        ModMask::from(1u16 << 4),
        ModMask::LOCK | ModMask::from(1u16 << 4),
    ];
    for extra in lock_masks {
        let modifiers = base | extra;
        let result = conn
            .grab_key(
                false,
                root,
                modifiers,
                keycode,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
            .map_err(|error| error.to_string())
            .and_then(|cookie| cookie.check().map_err(|error| error.to_string()));
        if let Err(error) = result {
            for extra in lock_masks {
                let _ = conn.ungrab_key(keycode, root, base | extra);
            }
            let _ = conn.flush();
            let message = if error.contains("BadAccess") || error.contains("Access") {
                format!("{} is already in use", hotkey.display())
            } else {
                error
            };
            let _ = ready.send(Err(message));
            return;
        }
    }
    if let Err(error) = conn.flush() {
        let _ = ready.send(Err(error.to_string()));
        return;
    }
    let _ = ready.send(Ok(()));
    while !stop.load(Ordering::Relaxed) {
        match conn.poll_for_event() {
            Ok(Some(x11rb::protocol::Event::KeyPress(event))) => {
                let state = u16::from(event.state);
                let state = state & !(u16::from(ModMask::LOCK) | (1 << 4));
                if event.detail == keycode && state == u16::from(base) {
                    let _ = sender.try_send(event_id);
                }
            }
            Ok(_) => {}
            Err(_) => break,
        }
        thread::sleep(Duration::from_millis(12));
    }
    for extra in lock_masks {
        let _ = conn.ungrab_key(keycode, root, base | extra);
    }
    let _ = conn.flush();
}

fn x11_modifiers(modifiers: HotkeyModifiers) -> ModMask {
    let mut mask = ModMask::from(0u16);
    if modifiers.shift {
        mask |= ModMask::SHIFT;
    }
    if modifiers.ctrl {
        mask |= ModMask::CONTROL;
    }
    if modifiers.alt {
        mask |= ModMask::M1;
    }
    if modifiers.win {
        mask |= ModMask::M4;
    }
    mask
}

fn keycode_for_keysym(conn: &RustConnection, keysym: u32) -> Result<Option<u8>, String> {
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
        return Ok(None);
    }
    let mut alternatives = vec![keysym];
    if (0x61..=0x7a).contains(&keysym) {
        alternatives.push(keysym - 0x20);
    } else if (0x41..=0x5a).contains(&keysym) {
        alternatives.push(keysym + 0x20);
    }
    for column in 0..per {
        for (index, chunk) in reply.keysyms.chunks_exact(per).enumerate() {
            if alternatives.contains(&chunk[column]) {
                let keycode = min as usize + index;
                if keycode <= max as usize {
                    return Ok(Some(keycode as u8));
                }
            }
        }
    }
    Ok(None)
}

fn x11_keysym(key: &str) -> Option<u32> {
    if key.chars().count() == 1 {
        let ch = key.chars().next()?;
        if ch.is_ascii_alphanumeric() {
            return Some(ch.to_ascii_lowercase() as u32);
        }
        return match ch {
            '.' => Some(0x2e),
            ',' => Some(0x2c),
            ';' => Some(0x3b),
            '=' => Some(0x3d),
            '-' => Some(0x2d),
            '[' => Some(0x5b),
            ']' => Some(0x5d),
            '/' => Some(0x2f),
            '\\' => Some(0x5c),
            '`' => Some(0x60),
            '\'' => Some(0x27),
            _ => None,
        };
    }
    let lower = key.to_ascii_lowercase();
    let named = match lower.as_str() {
        "space" => Some(0x20),
        "enter" => Some(0xff0d),
        "tab" => Some(0xff09),
        "escape" => Some(0xff1b),
        "backspace" => Some(0xff08),
        "delete" => Some(0xffff),
        "insert" => Some(0xff63),
        "home" => Some(0xff50),
        "end" => Some(0xff57),
        "pageup" => Some(0xff55),
        "pagedown" => Some(0xff56),
        "up" => Some(0xff52),
        "down" => Some(0xff54),
        "left" => Some(0xff51),
        "right" => Some(0xff53),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let number = lower.strip_prefix('f')?.parse::<u32>().ok()?;
    if (1..=24).contains(&number) {
        Some(0xffbe + number - 1)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// KDE KGlobalAccel global shortcuts (works on both X11 and Wayland sessions)

const KGLOBALACCEL_COMPONENT: &str = "mestlauch";
const KGLOBALACCEL_FRIENDLY: &str = "Mestlauch";

fn qt_key_sequence(hotkey: &Hotkey) -> Option<i32> {
    let mut code = qt_key_code(&hotkey.key)?;
    if hotkey.modifiers.shift {
        code |= 0x0200_0000;
    }
    if hotkey.modifiers.ctrl {
        code |= 0x0400_0000;
    }
    if hotkey.modifiers.alt {
        code |= 0x0800_0000;
    }
    if hotkey.modifiers.win {
        code |= 0x1000_0000;
    }
    Some(code)
}

fn qt_key_code(key: &str) -> Option<i32> {
    if key.chars().count() == 1 {
        let ch = key.chars().next()?;
        if ch.is_ascii_alphanumeric() {
            return Some(ch.to_ascii_uppercase() as i32);
        }
        return match ch {
            ' ' => Some(0x20),
            '.' | ',' | ';' | '=' | '-' | '[' | ']' | '/' | '\\' | '`' | '\'' => Some(ch as i32),
            _ => None,
        };
    }
    let lower = key.to_ascii_lowercase();
    let named = match lower.as_str() {
        "space" => Some(0x20),
        "enter" => Some(0x0100_0004),
        "tab" => Some(0x0100_0001),
        "escape" => Some(0x0100_0000),
        "backspace" => Some(0x0100_0003),
        "delete" => Some(0x0100_0007),
        "insert" => Some(0x0100_0006),
        "home" => Some(0x0100_0010),
        "end" => Some(0x0100_0011),
        "pageup" => Some(0x0100_0016),
        "pagedown" => Some(0x0100_0017),
        "up" => Some(0x0100_0013),
        "down" => Some(0x0100_0015),
        "left" => Some(0x0100_0012),
        "right" => Some(0x0100_0014),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let number = lower.strip_prefix('f')?.parse::<i32>().ok()?;
    if (1..=24).contains(&number) {
        Some(0x0100_0030 + number - 1)
    } else {
        None
    }
}

fn register_kglobalaccel(
    hotkey: &Hotkey,
    event_id: u32,
    sender: Sender<u32>,
) -> Result<GlobalHotkey, String> {
    let key_code = qt_key_sequence(hotkey)
        .ok_or_else(|| format!("Unsupported hotkey {}", hotkey.display()))?;
    let action_unique = if event_id == 0 {
        "open-launcher".to_string()
    } else {
        format!("shortcut-{event_id}")
    };
    let action_name = if event_id == 0 {
        "Open Launcher".to_string()
    } else {
        format!("Mestlauch Shortcut {event_id}")
    };
    let action_id = vec![
        KGLOBALACCEL_COMPONENT.to_string(),
        action_unique.clone(),
        KGLOBALACCEL_FRIENDLY.to_string(),
        action_name,
    ];
    let component_path = format!("/component/{}", KGLOBALACCEL_COMPONENT);
    let hotkey_display = hotkey.display();
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    let (stop_tx, stop_rx) = async_channel::bounded::<()>(1);
    let join = thread::spawn(move || {
        kglobalaccel_thread(
            component_path,
            action_id,
            action_unique,
            hotkey_display,
            key_code,
            event_id,
            sender,
            ready_tx,
            stop_rx,
        );
    });
    match ready_rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(GlobalHotkey {
            inner: Inner::KGlobalAccel {
                stop: Some(stop_tx),
                join: Some(join),
            },
        }),
        Ok(Err(error)) => {
            let _ = stop_tx.try_send(());
            let _ = join.join();
            Err(error)
        }
        Err(_) => {
            let _ = stop_tx.try_send(());
            Err("KGlobalAccel did not respond".to_string())
        }
    }
}

fn kglobalaccel_thread(
    component_path: String,
    action_id: Vec<String>,
    action_unique: String,
    hotkey_display: String,
    key_code: i32,
    event_id: u32,
    sender: Sender<u32>,
    ready: mpsc::Sender<Result<(), String>>,
    stop_rx: async_channel::Receiver<()>,
) {
    use futures_lite::StreamExt as _;
    use futures_lite::future::race;

    futures_lite::future::block_on(async {
        let conn = match zbus::Connection::session().await {
            Ok(conn) => conn,
            Err(error) => {
                let _ = ready.send(Err(format!("could not connect to D-Bus: {error}")));
                return;
            }
        };
        let proxy = match zbus::Proxy::new(
            &conn,
            "org.kde.kglobalaccel",
            "/kglobalaccel",
            "org.kde.KGlobalAccel",
        )
        .await
        {
            Ok(proxy) => proxy,
            Err(error) => {
                let _ = ready.send(Err(format!("KGlobalAccel is unavailable: {error}")));
                return;
            }
        };
        if let Err(error) = proxy
            .call::<_, _, ()>("doRegister", &(action_id.clone(),))
            .await
        {
            let _ = ready.send(Err(format!("could not register the shortcut: {error}")));
            return;
        }
        // Flag bit 2 is required for KWin to arm the shortcut. With flags 0
        // the entry is visible in System Settings, but the component stays
        // inactive and never receives physical key presses.
        let assigned: Result<Vec<i32>, _> = proxy
            .call("setShortcut", &(action_id.clone(), vec![key_code], 2u32))
            .await;
        let assigned = match assigned {
            Ok(assigned) => assigned,
            Err(error) => {
                let _ = proxy
                    .call::<_, _, ()>("unRegister", &(action_id.clone(),))
                    .await;
                let _ = ready.send(Err(format!("could not set the shortcut: {error}")));
                return;
            }
        };
        if !assigned.contains(&key_code) {
            let _ = proxy
                .call::<_, _, ()>("unRegister", &(action_id.clone(),))
                .await;
            let _ = ready.send(Err(format!(
                "{hotkey_display} is already in use or was rejected by KGlobalAccel"
            )));
            return;
        }
        let component_proxy = match zbus::Proxy::new(
            &conn,
            "org.kde.kglobalaccel",
            component_path.as_str(),
            "org.kde.kglobalaccel.Component",
        )
        .await
        {
            Ok(proxy) => proxy,
            Err(error) => {
                let _ = proxy
                    .call::<_, _, ()>("unRegister", &(action_id.clone(),))
                    .await;
                let _ = ready.send(Err(format!("could not watch the shortcut: {error}")));
                return;
            }
        };
        let mut signals = match component_proxy
            .receive_signal("globalShortcutPressed")
            .await
        {
            Ok(signals) => signals,
            Err(error) => {
                let _ = proxy
                    .call::<_, _, ()>("unRegister", &(action_id.clone(),))
                    .await;
                let _ = ready.send(Err(format!("could not listen for the shortcut: {error}")));
                return;
            }
        };
        if ready.send(Ok(())).is_err() {
            let _ = proxy
                .call::<_, _, ()>("unRegister", &(action_id.clone(),))
                .await;
            return;
        }
        loop {
            let message = race(async { Some(signals.next().await) }, async {
                let _ = stop_rx.recv().await;
                None
            })
            .await;
            let Some(message) = message else {
                break;
            };
            let Some(message) = message else {
                break;
            };
            let Ok((component, action, _timestamp)) =
                message.body().deserialize::<(String, String, i64)>()
            else {
                continue;
            };
            if component == KGLOBALACCEL_COMPONENT && action == action_unique {
                let _ = sender.try_send(event_id);
            }
        }
        let _ = proxy
            .call::<_, _, ()>("unRegister", &(action_id.clone(),))
            .await;
    });
}

// ---------------------------------------------------------------------------
// Wayland global shortcuts via xdg-desktop-portal

enum RaceResult<T> {
    Stop,
    Value(T),
}

enum PortalStep {
    Stop,
    Bound(
        Result<
            ashpd::desktop::Request<ashpd::desktop::global_shortcuts::BindShortcuts>,
            ashpd::Error,
        >,
    ),
}

fn portal_trigger(hotkey: &Hotkey) -> String {
    let mut parts = Vec::new();
    if hotkey.modifiers.ctrl {
        parts.push("CTRL".to_string());
    }
    if hotkey.modifiers.alt {
        parts.push("ALT".to_string());
    }
    if hotkey.modifiers.shift {
        parts.push("SHIFT".to_string());
    }
    if hotkey.modifiers.win {
        parts.push("LOGO".to_string());
    }
    let key = if hotkey.key.chars().count() == 1 {
        hotkey.key.to_ascii_lowercase()
    } else {
        let lower = hotkey.key.to_ascii_lowercase();
        match lower.as_str() {
            "space" => "space".to_string(),
            "enter" => "Return".to_string(),
            "tab" => "Tab".to_string(),
            "escape" => "Escape".to_string(),
            "backspace" => "BackSpace".to_string(),
            "delete" => "Delete".to_string(),
            "insert" => "Insert".to_string(),
            "home" => "Home".to_string(),
            "end" => "End".to_string(),
            "pageup" => "Prior".to_string(),
            "pagedown" => "Next".to_string(),
            "up" => "Up".to_string(),
            "down" => "Down".to_string(),
            "left" => "Left".to_string(),
            "right" => "Right".to_string(),
            _ => {
                if let Some(number) = lower.strip_prefix('f') {
                    if number.parse::<u8>().is_ok() {
                        let key = format!("F{number}");
                        return if parts.is_empty() {
                            key
                        } else {
                            format!("{}+{key}", parts.join("+"))
                        };
                    }
                }
                hotkey.key.to_ascii_lowercase()
            }
        }
    };
    let key = match key.as_str() {
        "." => "period".to_string(),
        "," => "comma".to_string(),
        ";" => "semicolon".to_string(),
        "=" => "equal".to_string(),
        "-" => "minus".to_string(),
        "[" => "bracketleft".to_string(),
        "]" => "bracketright".to_string(),
        "/" => "slash".to_string(),
        "\\" => "backslash".to_string(),
        "`" => "grave".to_string(),
        "'" => "apostrophe".to_string(),
        other => other.to_string(),
    };
    if parts.is_empty() {
        key
    } else {
        format!("{}+{}", parts.join("+"), key)
    }
}

fn register_portal(
    hotkey: &Hotkey,
    event_id: u32,
    sender: Sender<u32>,
) -> Result<GlobalHotkey, String> {
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
    let (stop_tx, stop_rx) = async_channel::bounded::<()>(1);
    let hotkey_display = hotkey.display();
    let trigger = portal_trigger(hotkey);
    let join = thread::spawn(move || {
        portal_thread(hotkey_display, trigger, event_id, sender, ready_tx, stop_rx);
    });
    match ready_rx.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(())) => Ok(GlobalHotkey {
            inner: Inner::Portal {
                stop: Some(stop_tx),
                join: Some(join),
            },
        }),
        Ok(Err(error)) => {
            let _ = stop_tx.try_send(());
            let _ = join.join();
            Err(error)
        }
        Err(_) => {
            let _ = stop_tx.try_send(());
            Err("global shortcut portal did not respond".to_string())
        }
    }
}

fn portal_thread(
    hotkey_display: String,
    trigger: String,
    event_id: u32,
    sender: Sender<u32>,
    ready: mpsc::Sender<Result<(), String>>,
    stop_rx: async_channel::Receiver<()>,
) {
    use ashpd::desktop::CreateSessionOptions;
    use ashpd::desktop::global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, NewShortcut};
    use futures_lite::StreamExt as _;
    use futures_lite::future::race;

    futures_lite::future::block_on(async {
        let proxy = match GlobalShortcuts::new().await {
            Ok(proxy) => proxy,
            Err(error) => {
                let _ = ready.send(Err(format!(
                    "Global shortcuts portal is unavailable: {error}"
                )));
                return;
            }
        };
        let session = match proxy.create_session(CreateSessionOptions::default()).await {
            Ok(session) => session,
            Err(error) => {
                let _ = ready.send(Err(format!(
                    "Could not create a global shortcuts session: {error}"
                )));
                return;
            }
        };
        if ready.send(Ok(())).is_err() {
            let _ = session.close().await;
            return;
        }
        let shortcut_id = format!("mestlauch-{event_id}");
        let shortcut = NewShortcut::new(&shortcut_id, format!("Mestlauch: {hotkey_display}"))
            .preferred_trigger(Some(trigger.as_str()));
        let shortcuts = [shortcut];
        let bind = race(
            async {
                let result = proxy
                    .bind_shortcuts(&session, &shortcuts, None, BindShortcutsOptions::default())
                    .await;
                PortalStep::Bound(result)
            },
            async {
                let _ = stop_rx.recv().await;
                PortalStep::Stop
            },
        )
        .await;
        let request = match bind {
            PortalStep::Stop => {
                let _ = session.close().await;
                return;
            }
            PortalStep::Bound(Ok(request)) => request,
            PortalStep::Bound(Err(error)) => {
                eprintln!("mestlauch: failed to bind global shortcut {hotkey_display}: {error}");
                let _ = session.close().await;
                return;
            }
        };
        match request.response() {
            Ok(bound) => {
                if bound.shortcuts().is_empty() {
                    eprintln!(
                        "mestlauch: global shortcut {hotkey_display} was not granted by the desktop"
                    );
                }
            }
            Err(error) => {
                eprintln!("mestlauch: global shortcut {hotkey_display} was not granted: {error}");
                let _ = session.close().await;
                return;
            }
        }
        let mut activated = match proxy.receive_activated().await {
            Ok(stream) => stream,
            Err(error) => {
                eprintln!("mestlauch: could not listen for global shortcuts: {error}");
                let _ = session.close().await;
                return;
            }
        };
        loop {
            let step = race(async { RaceResult::Value(activated.next().await) }, async {
                let _ = stop_rx.recv().await;
                RaceResult::Stop
            })
            .await;
            match step {
                RaceResult::Stop => break,
                RaceResult::Value(Some(activated)) => {
                    if activated.shortcut_id() == shortcut_id {
                        let _ = sender.try_send(event_id);
                    }
                }
                RaceResult::Value(None) => break,
            }
        }
        let _ = session.close().await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_hotkeys_to_x11_keysyms() {
        assert_eq!(x11_keysym("A"), Some(0x61));
        assert_eq!(x11_keysym("Space"), Some(0x20));
        assert_eq!(x11_keysym("F5"), Some(0xffc2));
        assert_eq!(x11_keysym("PageUp"), Some(0xff55));
    }

    #[test]
    fn encodes_qt_key_sequences_for_kglobalaccel() {
        assert_eq!(
            qt_key_sequence(&Hotkey::parse("alt+space").unwrap()),
            Some(134217760)
        );
        assert_eq!(
            qt_key_sequence(&Hotkey::parse("ctrl+alt+t").unwrap()),
            Some(201326676)
        );
        assert_eq!(
            qt_key_sequence(&Hotkey::parse("alt+f2").unwrap()),
            Some(150994993)
        );
        assert_eq!(
            qt_key_sequence(&Hotkey::parse("win+shift+k").unwrap()),
            Some(0x1200_004b)
        );
    }

    #[test]
    fn formats_portal_triggers() {
        let hotkey = Hotkey::parse("ctrl+alt+space").unwrap();
        assert_eq!(portal_trigger(&hotkey), "CTRL+ALT+space");
        let hotkey = Hotkey::parse("win+shift+k").unwrap();
        assert_eq!(portal_trigger(&hotkey), "SHIFT+LOGO+k");
        let hotkey = Hotkey::parse("f5").unwrap();
        assert_eq!(portal_trigger(&hotkey), "F5");
    }
}
