use std::collections::HashMap;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use async_channel::Sender;
use serde::Serialize;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, StructureBuilder, Type, Value};

use crate::platform::TrayEvent;

const SERVICE_PREFIX: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU_PATH: &str = "/MenuBar";

pub struct TrayIcon {
    stop: Option<mpsc::Sender<()>>,
    join: Option<JoinHandle<()>>,
}

impl TrayIcon {
    pub fn start(sender: Sender<TrayEvent>) -> Result<Self, String> {
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let join = thread::spawn(move || {
            tray_thread(sender, ready_tx, stop_rx);
        });
        match ready_rx.recv_timeout(std::time::Duration::from_secs(3)) {
            Ok(Ok(())) => Ok(Self {
                stop: Some(stop_tx),
                join: Some(join),
            }),
            Ok(Err(error)) => {
                let _ = stop_tx.send(());
                let _ = join.join();
                Err(error)
            }
            Err(_) => {
                let _ = stop_tx.send(());
                Err("system tray did not start in time".to_string())
            }
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub fn take_tray_foreground() -> Option<isize> {
    None
}

pub fn is_tray_foreground(_hwnd: Option<isize>) -> bool {
    false
}

fn tray_thread(
    sender: Sender<TrayEvent>,
    ready: mpsc::Sender<Result<(), String>>,
    stop: mpsc::Receiver<()>,
) {
    match build_connection(&sender) {
        Ok(connection) => {
            if ready.send(Ok(())).is_err() {
                return;
            }
            let _ = stop.recv();
            drop(connection);
        }
        Err(error) => {
            let _ = ready.send(Err(error));
        }
    }
}

fn build_connection(sender: &Sender<TrayEvent>) -> Result<zbus::blocking::Connection, String> {
    let service_name = format!("{}-{}-1", SERVICE_PREFIX, std::process::id());
    let pixmaps = icon_pixmaps();
    let item = StatusNotifierItem {
        sender: sender.clone(),
        pixmaps: pixmaps.clone(),
    };
    let menu = MenuBar {
        sender: sender.clone(),
    };
    let connection = zbus::blocking::connection::Builder::session()
        .map_err(|error| format!("could not connect to the session bus: {error}"))?
        .name(service_name.clone())
        .map_err(|error| format!("could not reserve tray bus name: {error}"))?
        .serve_at(ITEM_PATH, item)
        .map_err(|error| error.to_string())?
        .serve_at(MENU_PATH, menu)
        .map_err(|error| error.to_string())?
        .build()
        .map_err(|error| format!("could not start the tray service: {error}"))?;
    let watcher = zbus::blocking::Proxy::new(
        &connection,
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
    )
    .map_err(|error| format!("system tray is unavailable: {error}"))?;
    watcher
        .call::<_, _, ()>("RegisterStatusNotifierItem", &(service_name.as_str()))
        .map_err(|error| format!("could not register the system tray icon: {error}"))?;
    Ok(connection)
}

fn icon_pixmaps() -> Vec<(i32, i32, Vec<u8>)> {
    const ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");
    let Ok(decoded) = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png) else {
        return Vec::new();
    };
    let rgba = decoded.to_rgba8();
    let mut pixmaps = Vec::new();
    for size in [22u32, 32, 48, 64] {
        let resized =
            image::imageops::resize(&rgba, size, size, image::imageops::FilterType::Lanczos3);
        let mut data = Vec::with_capacity((size * size * 4) as usize);
        for pixel in resized.pixels() {
            let [r, g, b, a] = pixel.0;
            data.extend_from_slice(&[a, r, g, b]);
        }
        pixmaps.push((size as i32, size as i32, data));
    }
    pixmaps
}

struct StatusNotifierItem {
    sender: Sender<TrayEvent>,
    pixmaps: Vec<(i32, i32, Vec<u8>)>,
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl StatusNotifierItem {
    #[zbus(property)]
    fn category(&self) -> String {
        "ApplicationStatus".to_string()
    }

    #[zbus(property)]
    fn id(&self) -> String {
        "mestlauch".to_string()
    }

    #[zbus(property)]
    fn title(&self) -> String {
        "Mestlauch".to_string()
    }

    #[zbus(property)]
    fn status(&self) -> String {
        "Active".to_string()
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn icon_name(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        self.pixmaps.clone()
    }

    #[zbus(property)]
    fn overlay_icon_name(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn overlay_icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        Vec::new()
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn attention_icon_pixmap(&self) -> Vec<(i32, i32, Vec<u8>)> {
        Vec::new()
    }

    #[zbus(property)]
    fn attention_movie_name(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn tool_tip(&self) -> (String, Vec<(i32, i32, Vec<u8>)>, String, String) {
        (
            String::new(),
            self.pixmaps.clone(),
            "Mestlauch".to_string(),
            "Keyboard launcher".to_string(),
        )
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(MENU_PATH).expect("menu path is valid")
    }

    fn context_menu(&self, _x: i32, _y: i32) {}

    fn activate(&self, _x: i32, _y: i32) {
        let _ = self.sender.try_send(TrayEvent::Toggle);
    }

    fn secondary_activate(&self, _x: i32, _y: i32) {}

    fn scroll(&self, _delta: i32, _orientation: String) {}
}

#[derive(Serialize, Type, Clone)]
struct MenuLayout {
    id: i32,
    props: HashMap<String, OwnedValue>,
    children: Vec<OwnedValue>,
}

struct MenuBar {
    sender: Sender<TrayEvent>,
}

#[zbus::interface(name = "com.canonical.dbusmenu")]
impl MenuBar {
    #[zbus(property)]
    fn version(&self) -> u32 {
        3
    }

    #[zbus(property)]
    fn status(&self) -> String {
        "normal".to_string()
    }

    #[zbus(property)]
    fn text_direction(&self) -> String {
        "ltr".to_string()
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> Vec<String> {
        Vec::new()
    }

    fn get_layout(
        &self,
        parent_id: i32,
        recursion_depth: i32,
        _property_names: Vec<String>,
    ) -> zbus::fdo::Result<(u32, MenuLayout)> {
        let layout = build_layout_node(parent_id, recursion_depth)?;
        Ok((1, layout))
    }

    fn get_group_properties(
        &self,
        ids: Vec<i32>,
        _property_names: Vec<String>,
    ) -> zbus::fdo::Result<Vec<(i32, HashMap<String, OwnedValue>)>> {
        let mut result = Vec::new();
        for id in ids {
            if let Ok(layout) = build_layout_node(id, 0) {
                result.push((id, layout.props));
            }
        }
        Ok(result)
    }

    fn get_property(&self, id: i32, name: String) -> zbus::fdo::Result<OwnedValue> {
        let layout = build_layout_node(id, 0)?;
        layout
            .props
            .get(&name)
            .cloned()
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs(format!("unknown menu property {name}")))
    }

    fn event(&self, id: i32, event_id: String, _data: OwnedValue, _timestamp: u32) {
        if event_id != "clicked" {
            return;
        }
        let event = match id {
            1 => TrayEvent::Toggle,
            2 => TrayEvent::Clipboard,
            3 => TrayEvent::Settings,
            5 => TrayEvent::Quit,
            _ => return,
        };
        let _ = self.sender.try_send(event);
    }

    fn event_group(&self, events: Vec<(i32, String, OwnedValue, u32)>) {
        for (id, event_id, data, timestamp) in events {
            self.event(id, event_id, data, timestamp);
        }
    }

    fn about_to_show(&self, _id: i32) -> bool {
        false
    }

    fn about_to_show_group(&self, _ids: Vec<i32>) -> zbus::fdo::Result<(Vec<i32>, Vec<i32>)> {
        Ok((Vec::new(), Vec::new()))
    }
}

fn string_value(value: &str) -> OwnedValue {
    OwnedValue::try_from(Value::from(value)).expect("string value converts")
}

fn bool_value(value: bool) -> OwnedValue {
    OwnedValue::from(value)
}

fn item_props(label: Option<&str>, separator: bool) -> HashMap<String, OwnedValue> {
    let mut props = HashMap::new();
    if let Some(label) = label {
        props.insert("label".to_string(), string_value(label));
        props.insert("enabled".to_string(), bool_value(true));
        props.insert("visible".to_string(), bool_value(true));
    }
    if separator {
        props.insert("type".to_string(), string_value("separator"));
        props.insert("visible".to_string(), bool_value(true));
    }
    props
}

fn menu_definition(id: i32) -> Option<(Option<&'static str>, bool, Vec<i32>)> {
    match id {
        0 => Some((None, false, vec![1, 2, 3, 4, 5])),
        1 => Some((Some("Open Mestlauch"), false, Vec::new())),
        2 => Some((Some("Clipboard History"), false, Vec::new())),
        3 => Some((Some("Settings"), false, Vec::new())),
        4 => Some((None, true, Vec::new())),
        5 => Some((Some("Quit Mestlauch"), false, Vec::new())),
        _ => None,
    }
}

fn build_layout_node(id: i32, depth: i32) -> zbus::fdo::Result<MenuLayout> {
    let Some((label, separator, child_ids)) = menu_definition(id) else {
        return Err(zbus::fdo::Error::InvalidArgs(format!(
            "unknown menu item {id}"
        )));
    };
    let mut props = item_props(label, separator);
    if id == 0 {
        props.insert("children-display".to_string(), string_value("submenu"));
    }
    let children = if depth == 0 {
        Vec::new()
    } else {
        child_ids
            .into_iter()
            .filter_map(|child_id| {
                let child_depth = if depth < 0 { depth } else { depth - 1 };
                let child = build_layout_node(child_id, child_depth).ok()?;
                let structure = StructureBuilder::new()
                    .add_field(child.id)
                    .add_field(child.props)
                    .add_field(child.children)
                    .build()
                    .ok()?;
                OwnedValue::try_from(&Value::Structure(structure)).ok()
            })
            .collect()
    };
    Ok(MenuLayout {
        id,
        props,
        children,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dbus_signatures_match_status_notifier_and_dbusmenu() {
        assert_eq!(MenuLayout::SIGNATURE.to_string(), "(ia{sv}av)");
        assert_eq!(
            <(String, Vec<(i32, i32, Vec<u8>)>, String, String) as Type>::SIGNATURE.to_string(),
            "(sa(iiay)ss)"
        );
        assert_eq!(
            <Vec<(i32, i32, Vec<u8>)> as Type>::SIGNATURE.to_string(),
            "a(iiay)"
        );
    }

    #[test]
    fn builds_dbusmenu_layout_tree() {
        let root = build_layout_node(0, -1).expect("root layout");
        assert_eq!(root.id, 0);
        assert_eq!(root.children.len(), 5);
        let open = build_layout_node(1, 0).expect("open item");
        let label = open.props.get("label").expect("label property");
        assert_eq!(
            String::try_from(label.clone()).expect("string label"),
            "Open Mestlauch"
        );
        let separator = build_layout_node(4, 0).expect("separator item");
        assert_eq!(
            String::try_from(separator.props.get("type").expect("type property").clone())
                .expect("string type"),
            "separator"
        );
    }

    #[test]
    fn produces_tray_icon_pixmaps() {
        let pixmaps = icon_pixmaps();
        assert!(!pixmaps.is_empty());
        for (width, height, data) in pixmaps {
            assert!(width > 0 && width == height);
            assert_eq!(data.len(), (width * height * 4) as usize);
        }
    }
}
