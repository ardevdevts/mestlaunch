//! KWin Wayland places spontaneous window resizes around the window's center. Anchor the
//! launcher with a Plasma shell surface so its top-left stays fixed and it expands downward from
//! the search input instead.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::Duration;

use rune::raw_window_handle::{RawDisplayHandle, RawWindowHandle};
use rune::WindowHandle;
use wayland_client::backend::{Backend, ObjectId};
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{self, AtomEnum};
use x11rb::wrapper::ConnectionExt as _;

use super::x11;
use wayland_client::protocol::{wl_registry, wl_surface};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols_plasma::plasma_shell::client::org_kde_plasma_shell::OrgKdePlasmaShell;
use wayland_protocols_plasma::plasma_shell::client::org_kde_plasma_surface::{
    OrgKdePlasmaSurface, Role as PlasmaRole,
};

#[derive(Default)]
struct ShellRegistry {
    shell: Option<OrgKdePlasmaShell>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for ShellRegistry {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
            && interface == "org_kde_plasma_shell"
        {
            state.shell = Some(registry.bind(name, version.min(8), qh, ()));
        }
    }
}

impl Dispatch<OrgKdePlasmaShell, ()> for ShellRegistry {
    fn event(
        _state: &mut Self,
        _proxy: &OrgKdePlasmaShell,
        _event: <OrgKdePlasmaShell as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<OrgKdePlasmaSurface, ()> for ShellRegistry {
    fn event(
        _state: &mut Self,
        _proxy: &OrgKdePlasmaSurface,
        _event: <OrgKdePlasmaSurface as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

struct LivePlasmaSurface {
    conn: Connection,
    _queue: EventQueue<ShellRegistry>,
    plasma_surface: OrgKdePlasmaSurface,
}

thread_local! {
    static KDE_LAUNCHER_SURFACE: RefCell<Option<LivePlasmaSurface>> =
        const { RefCell::new(None) };
}

struct WindowPositionReceiver {
    sender: Mutex<mpsc::Sender<(f64, f64)>>,
}

#[zbus::interface(name = "org.mestlauch.WindowPosition")]
impl WindowPositionReceiver {
    #[zbus(name = "Report")]
    fn report(&self, x: String, y: String) {
        let (Ok(x), Ok(y)) = (x.parse::<f64>(), y.parse::<f64>()) else {
            return;
        };
        if let Ok(sender) = self.sender.lock() {
            let _ = sender.send((x, y));
        }
    }
}

#[derive(Clone, Debug)]
struct KwinWindowRef {
    internal_id: String,
    pid: i32,
    caption: String,
    resource_class: String,
    resource_name: String,
}

struct WindowFocusReceiver {
    sender: Mutex<mpsc::Sender<KwinWindowRef>>,
}

#[zbus::interface(name = "org.mestlauch.WindowFocus")]
impl WindowFocusReceiver {
    #[zbus(name = "Report")]
    fn report(
        &self,
        internal_id: String,
        pid: String,
        caption: String,
        resource_class: String,
        resource_name: String,
    ) {
        let window = KwinWindowRef {
            internal_id,
            pid: pid.parse().unwrap_or(0),
            caption,
            resource_class,
            resource_name,
        };
        if let Ok(sender) = self.sender.lock() {
            let _ = sender.send(window);
        }
    }
}

struct WindowFocusActivationReceiver {
    sender: Mutex<mpsc::Sender<String>>,
}

#[zbus::interface(name = "org.mestlauch.WindowFocusActivation")]
impl WindowFocusActivationReceiver {
    #[zbus(name = "Report")]
    fn report(&self, result: String) {
        if let Ok(sender) = self.sender.lock() {
            let _ = sender.send(result);
        }
    }
}

static REMEMBERED_KWIN_WINDOW: Mutex<Option<KwinWindowRef>> = Mutex::new(None);
static KWIN_QUERY_ID: AtomicU64 = AtomicU64::new(0);
static KWIN_SCRIPT_ID: AtomicU64 = AtomicU64::new(0);
static KWIN_FOCUS_ID: AtomicU64 = AtomicU64::new(0);

fn is_wayland_session() -> bool {
    std::env::var_os("WAYLAND_DISPLAY")
        .map(|value| !value.is_empty())
        .unwrap_or(false)
        || std::env::var("XDG_SESSION_TYPE")
            .map(|value| value.eq_ignore_ascii_case("wayland"))
            .unwrap_or(false)
}

fn palette_captions_literal() -> String {
    serde_json::to_string(&["Mestlauch", "Clipboard History"])
        .unwrap_or_else(|_| r#"["Mestlauch","Clipboard History"]"#.to_string())
}

fn run_kwin_script(connection: &zbus::blocking::Connection, script: &str) -> bool {
    let script_id = KWIN_SCRIPT_ID.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "mestlauch-kwin-script-{}-{}.js",
        std::process::id(),
        script_id
    ));
    if std::fs::write(&path, script).is_err() {
        return false;
    }
    let plugin_name = format!(
        "mestlauch-script-{}-{}",
        std::process::id(),
        script_id
    );
    let ran = (|| -> Option<()> {
        let reply = connection
            .call_method(
                Some("org.kde.KWin"),
                "/Scripting",
                Some("org.kde.kwin.Scripting"),
                "loadScript",
                &(path.to_string_lossy().as_ref(), plugin_name.as_str()),
            )
            .ok()?;
        let script_id: i32 = reply.body().deserialize().ok()?;
        let script_path = format!("/Scripting/Script{script_id}");
        connection
            .call_method(
                Some("org.kde.KWin"),
                script_path.as_str(),
                Some("org.kde.kwin.Script"),
                "run",
                &(),
            )
            .ok()?;
        Some(())
    })()
    .is_some();
    let _ = connection.call_method(
        Some("org.kde.KWin"),
        "/Scripting",
        Some("org.kde.kwin.Scripting"),
        "unloadScript",
        &(plugin_name.as_str()),
    );
    let _ = std::fs::remove_file(&path);
    ran
}

/// Query a window's frame origin from KWin's scripting API. Wayland doesn't expose a window's
/// position to clients and KWin's old queryWindowInfo D-Bus call asks the user to pick a window,
/// so load a one-shot script that looks the window up by pid and caption and reports it back over
/// a short-lived D-Bus object owned by this process.
fn query_kwin_window_position(pid: u32) -> Option<(i32, i32)> {
    if !is_kde_desktop() {
        return None;
    }
    let query_id = KWIN_QUERY_ID.fetch_add(1, Ordering::Relaxed);
    let bus_name = format!(
        "org.mestlauch.WindowPosition.p{}.q{query_id}",
        std::process::id()
    );
    let (sender, receiver) = mpsc::channel();
    let connection = zbus::blocking::connection::Builder::session()
        .ok()?
        .serve_at(
            "/Position",
            WindowPositionReceiver {
                sender: Mutex::new(sender),
            },
        )
        .ok()?
        .name(bus_name.as_str())
        .ok()?
        .build()
        .ok()?;

    let bus_name_literal = serde_json::to_string(&bus_name).ok()?;
    let captions_literal = palette_captions_literal();
    let script = format!(
        r#"(function() {{
    var pid = {pid};
    var captions = {captions_literal};
    var windows = workspace.stackingOrder;
    if (!windows && typeof workspace.windowList === "function") windows = workspace.windowList();
    if (!windows && typeof workspace.clientList === "function") windows = workspace.clientList();
    windows = windows || [];
    for (var i = 0; i < windows.length; i++) {{
        var w = windows[i];
        if (w.pid === pid && captions.indexOf(w.caption || "") !== -1) {{
            var g = w.frameGeometry;
            callDBus({bus_name_literal}, "/Position", "org.mestlauch.WindowPosition", "Report", String(g.x), String(g.y));
            break;
        }}
    }}
}})();"#
    );
    let path = std::env::temp_dir().join(format!(
        "mestlauch-kwin-position-{}-{}.js",
        std::process::id(),
        query_id
    ));
    std::fs::write(&path, script).ok()?;
    let plugin_name = format!(
        "mestlauch-position-{}-{}",
        std::process::id(),
        query_id
    );

    let result = (|| -> Option<(f64, f64)> {
        let reply = connection
            .call_method(
                Some("org.kde.KWin"),
                "/Scripting",
                Some("org.kde.kwin.Scripting"),
                "loadScript",
                &(path.to_string_lossy().as_ref(), plugin_name.as_str()),
            )
            .ok()?;
        let script_id: i32 = reply.body().deserialize().ok()?;
        let script_path = format!("/Scripting/Script{script_id}");
        let _ = connection.call_method(
            Some("org.kde.KWin"),
            script_path.as_str(),
            Some("org.kde.kwin.Script"),
            "run",
            &(),
        );
        receiver.recv_timeout(Duration::from_millis(500)).ok()
    })();

    let _ = connection.call_method(
        Some("org.kde.KWin"),
        "/Scripting",
        Some("org.kde.kwin.Scripting"),
        "unloadScript",
        &(plugin_name.as_str()),
    );
    let _ = std::fs::remove_file(&path);

    let (x, y) = result?;
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    Some((x.round() as i32, y.round() as i32))
}

/// Remember the active KWin window before the palette takes focus. Wayland clients cannot
/// discover the previously focused surface, and KWin may leave focus on the desktop after the
/// palette closes, so the paste worker explicitly reactivates this window first.
pub fn remember_foreground_window() {
    if cfg!(test) || crate::runtime::is_agent() || !is_kde_desktop() || !is_wayland_session() {
        return;
    }
    let Some(window) = query_kwin_active_window() else {
        eprintln!("mestlauch[paste/focus]: could not remember active KWin window");
        return;
    };
    eprintln!(
        "mestlauch[paste/focus]: remembered KWin window internal_id={:?} pid={} caption={:?} class={:?}",
        window.internal_id, window.pid, window.caption, window.resource_class
    );
    if let Ok(mut slot) = REMEMBERED_KWIN_WINDOW.lock() {
        *slot = Some(window);
    }
}

/// Reactivate the window that was focused before the palette opened, so synthetic paste input
/// reaches the user's text field instead of the desktop or the closed palette.
pub fn restore_foreground_window() {
    if cfg!(test) || crate::runtime::is_agent() || !is_kde_desktop() || !is_wayland_session() {
        return;
    }
    let target = REMEMBERED_KWIN_WINDOW
        .lock()
        .ok()
        .and_then(|mut slot| slot.take());
    let Some(target) = target else {
        eprintln!("mestlauch[paste/focus]: no remembered KWin window to restore");
        return;
    };
    eprintln!(
        "mestlauch[paste/focus]: restoring KWin window internal_id={:?} pid={} caption={:?}",
        target.internal_id, target.pid, target.caption
    );
    match activate_kwin_window(&target) {
        Some(true) => eprintln!("mestlauch[paste/focus]: KWin restored previous window"),
        Some(false) => {
            eprintln!("mestlauch[paste/focus]: previous KWin window was not found for restoration")
        }
        None => eprintln!("mestlauch[paste/focus]: could not run KWin focus restoration script"),
    }
}

fn query_kwin_active_window() -> Option<KwinWindowRef> {
    if !is_kde_desktop() {
        return None;
    }
    let focus_id = KWIN_FOCUS_ID.fetch_add(1, Ordering::Relaxed);
    let bus_name = format!(
        "org.mestlauch.WindowFocus.p{}.q{focus_id}",
        std::process::id()
    );
    let (sender, receiver) = mpsc::channel();
    let connection = zbus::blocking::connection::Builder::session()
        .ok()?
        .serve_at(
            "/Focus",
            WindowFocusReceiver {
                sender: Mutex::new(sender),
            },
        )
        .ok()?
        .name(bus_name.as_str())
        .ok()?
        .build()
        .ok()?;
    let bus_name_literal = serde_json::to_string(&bus_name).ok()?;
    let script = format!(
        r#"(function() {{
    var w = workspace.activeWindow;
    if (!w) return;
    var id = (w.internalId !== undefined && w.internalId !== null) ? String(w.internalId) : "";
    callDBus({bus_name_literal}, "/Focus", "org.mestlauch.WindowFocus", "Report",
        id, String(w.pid), String(w.caption || ""),
        String(w.resourceClass || ""), String(w.resourceName || ""));
}})();"#
    );
    let path = std::env::temp_dir().join(format!(
        "mestlauch-kwin-focus-{}-{}.js",
        std::process::id(),
        focus_id
    ));
    std::fs::write(&path, script).ok()?;
    let plugin_name = format!("mestlauch-focus-{}-{}", std::process::id(), focus_id);

    let result = (|| -> Option<KwinWindowRef> {
        let reply = connection
            .call_method(
                Some("org.kde.KWin"),
                "/Scripting",
                Some("org.kde.kwin.Scripting"),
                "loadScript",
                &(path.to_string_lossy().as_ref(), plugin_name.as_str()),
            )
            .ok()?;
        let script_id: i32 = reply.body().deserialize().ok()?;
        let script_path = format!("/Scripting/Script{script_id}");
        let _ = connection.call_method(
            Some("org.kde.KWin"),
            script_path.as_str(),
            Some("org.kde.kwin.Script"),
            "run",
            &(),
        );
        receiver.recv_timeout(Duration::from_millis(500)).ok()
    })();

    let _ = connection.call_method(
        Some("org.kde.KWin"),
        "/Scripting",
        Some("org.kde.kwin.Scripting"),
        "unloadScript",
        &(plugin_name.as_str()),
    );
    let _ = std::fs::remove_file(&path);

    result
}

fn activate_kwin_window(target: &KwinWindowRef) -> Option<bool> {
    if !is_kde_desktop() {
        return None;
    }
    let focus_id = KWIN_FOCUS_ID.fetch_add(1, Ordering::Relaxed);
    let bus_name = format!(
        "org.mestlauch.WindowFocusActivation.p{}.q{focus_id}",
        std::process::id()
    );
    let (sender, receiver) = mpsc::channel();
    let connection = zbus::blocking::connection::Builder::session()
        .ok()?
        .serve_at(
            "/FocusActivation",
            WindowFocusActivationReceiver {
                sender: Mutex::new(sender),
            },
        )
        .ok()?
        .name(bus_name.as_str())
        .ok()?
        .build()
        .ok()?;
    let bus_name_literal = serde_json::to_string(&bus_name).ok()?;
    let id_literal = serde_json::to_string(&target.internal_id).ok()?;
    let caption_literal = serde_json::to_string(&target.caption).ok()?;
    let class_literal = serde_json::to_string(&target.resource_class).ok()?;
    let resource_literal = serde_json::to_string(&target.resource_name).ok()?;
    let target_pid = target.pid;
    let own_pid = std::process::id();
    let script = format!(
        r#"(function() {{
    var targetId = {id_literal};
    var targetPid = {target_pid};
    var targetCaption = {caption_literal};
    var targetClass = {class_literal};
    var targetName = {resource_literal};
    var ownPid = {own_pid};
    var windows = workspace.stackingOrder;
    if (!windows && typeof workspace.windowList === "function") windows = workspace.windowList();
    if (!windows && typeof workspace.clientList === "function") windows = workspace.clientList();
    windows = windows || [];
    var exact = null;
    var fallback = null;
    for (var i = windows.length - 1; i >= 0; i--) {{
        var w = windows[i];
        if (!w || w.pid === ownPid) continue;
        var id = (w.internalId !== undefined && w.internalId !== null) ? String(w.internalId) : "";
        if (targetId && id === targetId) {{ exact = w; break; }}
        if (!fallback && targetPid && w.pid === targetPid
            && ((targetCaption && (w.caption || "") === targetCaption)
                || (targetClass && (w.resourceClass || "") === targetClass
                    && (w.resourceName || "") === targetName))) {{
            fallback = w;
        }}
    }}
    var chosen = exact || fallback;
    if (chosen) {{
        workspace.activeWindow = chosen;
        callDBus({bus_name_literal}, "/FocusActivation",
            "org.mestlauch.WindowFocusActivation", "Report", "activated");
    }} else {{
        callDBus({bus_name_literal}, "/FocusActivation",
            "org.mestlauch.WindowFocusActivation", "Report", "not-found");
    }}
}})();"#
    );
    let path = std::env::temp_dir().join(format!(
        "mestlauch-kwin-focus-activate-{}-{}.js",
        std::process::id(),
        focus_id
    ));
    std::fs::write(&path, script).ok()?;
    let plugin_name = format!(
        "mestlauch-focus-activate-{}-{}",
        std::process::id(),
        focus_id
    );

    let result = (|| -> Option<bool> {
        let reply = connection
            .call_method(
                Some("org.kde.KWin"),
                "/Scripting",
                Some("org.kde.kwin.Scripting"),
                "loadScript",
                &(path.to_string_lossy().as_ref(), plugin_name.as_str()),
            )
            .ok()?;
        let script_id: i32 = reply.body().deserialize().ok()?;
        let script_path = format!("/Scripting/Script{script_id}");
        let _ = connection.call_method(
            Some("org.kde.KWin"),
            script_path.as_str(),
            Some("org.kde.kwin.Script"),
            "run",
            &(),
        );
        let reported = receiver.recv_timeout(Duration::from_millis(500)).ok()?;
        Some(reported == "activated")
    })();

    let _ = connection.call_method(
        Some("org.kde.KWin"),
        "/Scripting",
        Some("org.kde.kwin.Scripting"),
        "unloadScript",
        &(plugin_name.as_str()),
    );
    let _ = std::fs::remove_file(&path);

    result
}

/// Position of the KDE palette window, in KWin's logical global coordinates. Wayland doesn't
/// expose a window's own position to clients, so KDE Wayland uses this at hide/quit time to
/// remember where the user dragged the launcher.
pub fn active_window_position() -> Option<(i32, i32)> {
    query_kwin_window_position(std::process::id())
}

fn move_launcher_to_current_desktop_via_kwin() -> bool {
    if !is_kde_desktop() {
        return false;
    }
    let Ok(connection) = zbus::blocking::Connection::session() else {
        return false;
    };
    let captions_literal = palette_captions_literal();
    let pid = std::process::id();
    let script = format!(
        r#"(function() {{
    var pid = {pid};
    var captions = {captions_literal};
    var windows = workspace.stackingOrder;
    if (!windows && typeof workspace.windowList === "function") windows = workspace.windowList();
    if (!windows && typeof workspace.clientList === "function") windows = workspace.clientList();
    windows = windows || [];
    var target = workspace.currentDesktop;
    for (var i = 0; i < windows.length; i++) {{
        var w = windows[i];
        if (w.pid === pid && captions.indexOf(w.caption || "") !== -1) {{
            if (typeof target === "number") {{
                w.desktop = target;
            }} else if (target) {{
                if ("onAllDesktops" in w) w.onAllDesktops = false;
                w.desktops = [target];
            }}
            break;
        }}
    }}
}})();"#
    );
    run_kwin_script(&connection, &script)
}

/// On KDE Wayland, move the newly created palette to the virtual desktop the user is currently on.
pub fn move_launcher_to_current_desktop_on_ready(window: &WindowHandle) {
    if wayland_surface(window).is_some() {
        let _ = move_launcher_to_current_desktop_via_kwin();
    }
}

/// Move the palette to the active virtual desktop before showing it where the window handle is
/// available (X11). Wayland handles this in `move_launcher_to_current_desktop_on_ready`.
pub fn move_launcher_to_current_desktop(window: &WindowHandle) {
    let Some(xwindow) = x11_window(window) else {
        return;
    };
    let Ok(conn) = x11::connect() else {
        return;
    };
    let root = x11::root(&conn);
    let Ok(current_atom) = x11::intern(&conn, "_NET_CURRENT_DESKTOP") else {
        return;
    };
    let Ok(Some(values)) = x11::get_property_32(
        &conn,
        false,
        root,
        current_atom,
        AtomEnum::CARDINAL,
    ) else {
        return;
    };
    let Some(&desktop) = values.first() else {
        return;
    };
    let Ok(wm_desktop) = x11::intern(&conn, "_NET_WM_DESKTOP") else {
        return;
    };
    let event = xproto::ClientMessageEvent::new(
        32,
        xwindow,
        wm_desktop,
        [desktop, 1, 0, 0, 0],
    );
    let _ = x11::send_client_message(&conn, root, event);
}

/// Configure the palette window before its first frame so the compositor does not animate
/// opening, closing, or (on Windows) hiding it. On X11 this sets the utility window type and
/// KDE's skip-close-animation hint. On KDE Wayland the Plasma shell surface starts in KWin's
/// non-animated panel role and is pinned at the saved top-left, or where a centered compact
/// launcher starts when there is none; [`finish_launcher_window`] restores the normal role after
/// the first frame lands so the window remains draggable.
pub fn prepare_launcher_window(
    window: &WindowHandle,
    width: f32,
    initial_height: f32,
    expanded_height: f32,
    saved_position: Option<(i32, i32)>,
) {
    if let Some(xwindow) = x11_window(window) {
        disable_x11_window_animations(xwindow);
        return;
    }
    if !is_kde_desktop() {
        return;
    }
    let displays = rune::displays();
    let Some(display) = window.display().or_else(|| {
        displays
            .iter()
            .find(|display| display.primary)
            .or_else(|| displays.first())
            .cloned()
    }) else {
        return;
    };
    let scale = if display.scale.is_finite() && display.scale > 0.0 {
        display.scale
    } else {
        1.0
    };
    let work_x = f64::from(display.position.0);
    let work_y = f64::from(display.position.1);
    let work_w = f64::from(display.size.0) / scale;
    let work_h = f64::from(display.size.1) / scale;
    let width = f64::from(width);
    let initial_height = f64::from(initial_height);
    let expanded_height = f64::from(expanded_height).max(initial_height);

    let x = work_x + ((work_w - width) / 2.0).max(0.0);
    let centered_y = work_y + ((work_h - initial_height) / 2.0).max(0.0);
    let max_y = (work_y + work_h - expanded_height).max(work_y);
    let y = centered_y.min(max_y).max(work_y);
    let (x, y) = saved_position.unwrap_or((x.round() as i32, y.round() as i32));

    let Some(surface_ptr) = wayland_surface(window) else {
        return;
    };
    let Some(display_ptr) = wayland_display(window) else {
        return;
    };

    // On Wayland the native window is destroyed on hide and recreated on each show, so release
    // any Plasma surface bound to the previous wl_surface before wrapping the new one.
    KDE_LAUNCHER_SURFACE.with(|slot| {
        *slot.borrow_mut() = None;
    });

    // SAFETY: both pointers come from Rune's live Wayland window and display handles, and the
    // backend below only borrows them for the duration of this call.
    let backend = unsafe { Backend::from_foreign_display(display_ptr.cast()) };
    let conn = Connection::from_backend(backend);
    let mut queue = conn.new_event_queue::<ShellRegistry>();
    let qh = queue.handle();
    let _registry = conn.display().get_registry(&qh, ());
    let mut state = ShellRegistry::default();
    if queue.roundtrip(&mut state).is_err() {
        return;
    }
    let Some(shell) = state.shell.take() else {
        return;
    };
    // SAFETY: surface_ptr is the live wl_surface owned by Rune's window.
    let Ok(surface_id) = (unsafe {
        ObjectId::from_ptr(wl_surface::WlSurface::interface(), surface_ptr.cast())
    }) else {
        return;
    };
    let Ok(surface) = wl_surface::WlSurface::from_id(&conn, surface_id) else {
        return;
    };
    let plasma_surface = shell.get_surface(&surface, &qh, ());
    plasma_surface.set_role(PlasmaRole::Panel.into());
    plasma_surface.set_panel_takes_focus(1);
    plasma_surface.set_skip_taskbar(1);
    plasma_surface.set_skip_switcher(1);
    plasma_surface.set_position(x, y);
    let _ = conn.flush();
    KDE_LAUNCHER_SURFACE.with(|slot| {
        *slot.borrow_mut() = Some(LivePlasmaSurface {
            conn,
            _queue: queue,
            plasma_surface,
        });
    });
}

/// Restore the normal KWin window role after the first frame has been mapped, keeping header
/// dragging and window placement behavior intact.
pub fn finish_launcher_window(_window: &WindowHandle) {
    KDE_LAUNCHER_SURFACE.with(|slot| {
        if let Some(live) = slot.borrow().as_ref() {
            live.plasma_surface.set_role(PlasmaRole::Normal.into());
            let _ = live.conn.flush();
        }
    });
}

/// Return the palette to KWin's non-animated panel role just before hiding it so closing is
/// instant too.
pub fn prepare_launcher_window_hide(_window: &WindowHandle) {
    KDE_LAUNCHER_SURFACE.with(|slot| {
        if let Some(live) = slot.borrow().as_ref() {
            live.plasma_surface.set_role(PlasmaRole::Panel.into());
            let _ = live.conn.roundtrip();
        }
    });
}

fn disable_x11_window_animations(window: u32) {
    let Ok(conn) = x11::connect() else {
        return;
    };
    let Ok(atoms) = x11::intern_many(
        &conn,
        &[
            "_KDE_NET_WM_SKIP_CLOSE_ANIMATION",
            "_NET_WM_WINDOW_TYPE",
            "_NET_WM_WINDOW_TYPE_UTILITY",
        ],
    ) else {
        return;
    };
    let _ = conn.change_property32(
        xproto::PropMode::REPLACE,
        window,
        atoms[0],
        AtomEnum::CARDINAL,
        &[1u32],
    );
    let _ = conn.change_property32(
        xproto::PropMode::REPLACE,
        window,
        atoms[1],
        AtomEnum::ATOM,
        &[atoms[2]],
    );
    let _ = conn.flush();
}

fn is_kde_desktop() -> bool {
    std::env::var_os("XDG_CURRENT_DESKTOP")
        .map(|desktop| {
            desktop
                .to_string_lossy()
                .split(':')
                .any(|part| part.eq_ignore_ascii_case("KDE"))
        })
        .unwrap_or(false)
}

fn wayland_surface(window: &WindowHandle) -> Option<*mut c_void> {
    window
        .with_raw_handle(|handle| match handle.as_raw() {
            RawWindowHandle::Wayland(raw) => Some(raw.surface.as_ptr()),
            _ => None,
        })
        .ok()
        .flatten()
}

fn x11_window(window: &WindowHandle) -> Option<u32> {
    window
        .with_raw_handle(|handle| match handle.as_raw() {
            RawWindowHandle::Xcb(raw) => Some(raw.window.get()),
            RawWindowHandle::Xlib(raw) => u32::try_from(raw.window).ok(),
            _ => None,
        })
        .ok()
        .flatten()
}

fn wayland_display(window: &WindowHandle) -> Option<*mut c_void> {
    window
        .with_raw_display_handle(|handle| match handle.as_raw() {
            RawDisplayHandle::Wayland(raw) => Some(raw.display.as_ptr()),
            _ => None,
        })
        .ok()
        .flatten()
}
