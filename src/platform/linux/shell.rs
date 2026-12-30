use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

use crate::core::SystemActionKind;

use super::{agent_dry_run, find_program, find_program_in, home_dir, spawn_detached};

pub fn open_path(path: &Path) -> Result<(), String> {
    if agent_dry_run("open path", &path.display().to_string()) {
        return Ok(());
    }
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("desktop"))
    {
        return super::desktop::launch_desktop_file(path);
    }
    if path.is_dir() {
        return open_with_default(path.as_os_str());
    }
    if super::is_executable(path) {
        let mut command = Command::new(path);
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            command.current_dir(parent);
        }
        return spawn_detached(command);
    }
    open_with_default(path.as_os_str())
}

pub fn open_url(url: &str) -> Result<(), String> {
    if agent_dry_run("open URL", url) {
        return Ok(());
    }
    let target = OsString::from(url);
    open_with_default(&target)
}

fn open_with_default(target: &std::ffi::OsStr) -> Result<(), String> {
    if let Some(xdg_open) = find_program("xdg-open") {
        let mut command = Command::new(xdg_open);
        command.arg(target);
        return spawn_detached(command);
    }
    if let Some(gio) = find_program("gio") {
        let mut command = Command::new(gio);
        command.arg("open").arg(target);
        return spawn_detached(command);
    }
    Err("no URL/path opener found (install xdg-utils or gio)".to_string())
}

pub fn reveal_path(path: &Path) -> Result<(), String> {
    if agent_dry_run("reveal path", &path.display().to_string()) {
        return Ok(());
    }
    if path.exists() {
        let uri = super::uri::path_to_file_uri(path);
        if try_file_manager_show_items(&uri) {
            return Ok(());
        }
    }
    let directory = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .or_else(home_dir)
            .unwrap_or_else(|| Path::new("/").to_path_buf())
    };
    open_with_default(directory.as_os_str())
}

fn try_file_manager_show_items(uri: &str) -> bool {
    let Ok(connection) = zbus::blocking::Connection::session() else {
        return false;
    };
    let uris = vec![uri.to_string()];
    connection
        .call_method(
            Some("org.freedesktop.FileManager1"),
            "/org/freedesktop/FileManager1",
            Some("org.freedesktop.FileManager1"),
            "ShowItems",
            &(uris, ""),
        )
        .is_ok()
}

pub(crate) fn terminal_command(arguments: &[OsString]) -> Option<Command> {
    if let Some(configured) = std::env::var_os("TERMINAL").filter(|value| !value.is_empty()) {
        let configured = configured.to_string_lossy().into_owned();
        let mut parts = configured.split_whitespace();
        if let Some(program) = parts.next() {
            if let Some(path) = find_program(program) {
                let mut command = Command::new(path);
                command.args(parts);
                command.arg("-e").args(arguments);
                return Some(command);
            }
        }
    }
    let candidates: [(&str, &[&str]); 15] = [
        ("konsole", &["-e"]),
        ("gnome-terminal", &["--"]),
        ("kgx", &["--"]),
        ("ptyxis", &["--"]),
        ("kitty", &["--"]),
        ("alacritty", &["-e"]),
        ("foot", &["-e"]),
        ("wezterm", &["start", "--"]),
        ("xfce4-terminal", &["-e"]),
        ("tilix", &["-e"]),
        ("mate-terminal", &["-e"]),
        ("lxterminal", &["-e"]),
        ("xterm", &["-e"]),
        ("x-terminal-emulator", &["-e"]),
        ("sakura", &["-x"]),
    ];
    for (name, prefix) in candidates {
        if let Some(path) = find_program(name) {
            let mut command = Command::new(path);
            command.args(prefix);
            command.args(arguments);
            return Some(command);
        }
    }
    None
}

fn spawn_terminal(arguments: &[OsString]) -> Result<(), String> {
    let Some(command) = terminal_command(arguments) else {
        return Err("no terminal emulator found (set $TERMINAL or install one)".to_string());
    };
    spawn_detached(command)
}

pub fn run_system_action(kind: SystemActionKind) -> Result<(), String> {
    if agent_dry_run("system action", kind.title()) {
        return Ok(());
    }
    match kind {
        SystemActionKind::OpenSettings => {
            let candidates = [
                "systemsettings",
                "gnome-control-center",
                "mate-control-center",
                "cinnamon-settings",
                "xfce4-settings-manager",
                "lxqt-config",
                "unity-control-center",
            ];
            let Some(program) = find_program_in(&candidates) else {
                return Err("no system settings application found".to_string());
            };
            spawn_detached(Command::new(program))
        }
        SystemActionKind::OpenTaskManager => {
            let candidates = [
                "plasma-systemmonitor",
                "gnome-system-monitor",
                "mate-system-monitor",
                "xfce4-taskmanager",
                "qps",
                "missioncenter",
                "ksysguard",
            ];
            let Some(program) = find_program_in(&candidates) else {
                return Err("no system monitor application found".to_string());
            };
            spawn_detached(Command::new(program))
        }
        SystemActionKind::OpenFileExplorer => {
            let candidates = [
                "dolphin",
                "nautilus",
                "thunar",
                "nemo",
                "caja",
                "pcmanfm",
                "nemo-desktop",
            ];
            let target = home_dir().unwrap_or_else(|| Path::new("/").to_path_buf());
            if let Some(program) = find_program_in(&candidates) {
                let mut command = Command::new(program);
                command.arg(&target);
                spawn_detached(command)
            } else {
                open_with_default(target.as_os_str())
            }
        }
        SystemActionKind::OpenTerminal => spawn_terminal(&[]),
        SystemActionKind::LockScreen => lock_screen(),
    }
}

fn lock_screen() -> Result<(), String> {
    if let Some(loginctl) = find_program("loginctl") {
        if let Ok(status) = Command::new(loginctl).arg("lock-session").status() {
            if status.success() {
                return Ok(());
            }
        }
    }
    if let Some(connection) = zbus::blocking::Connection::session().ok() {
        for (destination, path, interface) in [
            (
                "org.freedesktop.ScreenSaver",
                "/org/freedesktop/ScreenSaver",
                "org.freedesktop.ScreenSaver",
            ),
            (
                "org.gnome.ScreenSaver",
                "/org/gnome/ScreenSaver",
                "org.gnome.ScreenSaver",
            ),
        ] {
            if connection
                .call_method(Some(destination), path, Some(interface), "Lock", &())
                .is_ok()
            {
                return Ok(());
            }
        }
    }
    if let Some(screensaver) = find_program("xdg-screensaver") {
        if let Ok(status) = Command::new(screensaver).arg("lock").status() {
            if status.success() {
                return Ok(());
            }
        }
    }
    Err("could not lock the screen".to_string())
}
