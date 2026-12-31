//! KWin Wayland places spontaneous window resizes around the window's center. Anchor the
//! launcher with a Plasma shell surface so its top-left stays fixed and it expands downward from
//! the search input instead.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::Duration;

use rune::raw_window_handle::{RawDisplayHandle, RawWindowHandle};
use rune::WindowHandle;
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::protocol::{wl_registry, wl_surface};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_plasma::plasma_shell::client::org_kde_plasma_shell::OrgKdePlasmaShell;
use wayland_protocols_plasma::plasma_shell::client::org_kde_plasma_surface::OrgKdePlasmaSurface;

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

static KWIN_QUERY_ID: AtomicU64 = AtomicU64::new(0);

/// Query a window's frame origin from KWin's scripting API. Wayland doesn't expose a window's
/// position to clients and KWin's old queryWindowInfo D-Bus call asks the user to pick a window,
/// so load a one-shot script that looks the window up by pid and caption and reports it back over
/// a short-lived D-Bus object owned by this process.
fn query_kwin_window_position(pid: u32, caption: &str) -> Option<(i32, i32)> {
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
    let caption_literal = serde_json::to_string(caption).ok()?;
    let script = format!(
        r#"(function() {{
    var pid = {pid};
    var caption = {caption_literal};
    var windows = workspace.stackingOrder;
    if (!windows && typeof workspace.windowList === "function") windows = workspace.windowList();
    if (!windows && typeof workspace.clientList === "function") windows = workspace.clientList();
    windows = windows || [];
    for (var i = 0; i < windows.length; i++) {{
        var w = windows[i];
        if (w.pid === pid && (w.caption || "") === caption) {{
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

/// Position of the KDE palette window, in KWin's logical global coordinates. Wayland doesn't
/// expose a window's own position to clients, so KDE Wayland uses this at hide/quit time to
/// remember where the user dragged the launcher.
pub fn active_window_position() -> Option<(i32, i32)> {
    query_kwin_window_position(std::process::id(), "Mestlauch")
}

/// On KDE Wayland, pins the palette at its saved top-left, or where a centered compact launcher
/// starts when there is none, while reserving room below it for the expanded height. KWin keeps
/// the top-left fixed for later client resizes once the Plasma shell surface has an explicit
/// position.
pub fn pin_launcher_top_left(
    window: &WindowHandle,
    width: f32,
    initial_height: f32,
    expanded_height: f32,
    saved_position: Option<(i32, i32)>,
) {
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
    plasma_surface.set_position(x, y);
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

fn wayland_display(window: &WindowHandle) -> Option<*mut c_void> {
    window
        .with_raw_display_handle(|handle| match handle.as_raw() {
            RawDisplayHandle::Wayland(raw) => Some(raw.display.as_ptr()),
            _ => None,
        })
        .ok()
        .flatten()
}
