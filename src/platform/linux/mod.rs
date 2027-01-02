mod clipboard;
mod datetime;
mod desktop;
mod desktop_entry;
mod fs;
mod http;
mod icon;
mod kde;
mod kwin_fake_input;
mod locale;
mod portal_paste;
pub(crate) mod shell;
pub(crate) mod uri;
mod window;
mod window_gravity;

mod x11;

pub use clipboard::{consume_self_write, copy_to_clipboard, read_clipboard, write_clipboard};
pub use datetime::format_local_datetime;
#[allow(unused_imports)]
pub use desktop::DesktopApp;
pub use desktop::scan_desktop_apps;
pub use desktop_entry::ensure_desktop_entry;
pub use fs::{
    classify_mount, file_metadata, is_cloud_placeholder, is_hidden_or_system, is_symlink,
};
pub use http::http_get;
#[allow(unused_imports)]
pub use icon::extract_icon_png;
#[cfg(not(test))]
pub use icon::extract_file_icon_png as extract_file_icon_png_platform;
pub use kde::cleanup_legacy_shortcuts;
pub use locale::locale_number_format;
pub use shell::{open_path, open_url, reveal_path, run_system_action};
pub use window::{foreground_app_name, foreground_window, paste_to_window};
pub use window_gravity::{
    active_window_position, finish_launcher_window, move_launcher_to_current_desktop,
    move_launcher_to_current_desktop_on_ready, prepare_launcher_window,
    prepare_launcher_window_hide, remember_foreground_window, restore_foreground_window,
};

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(crate) fn agent_dry_run(action: &str, detail: &str) -> bool {
    if crate::runtime::is_agent() {
        eprintln!("mestlauch[agent]: skipped {action}: {detail}");
        true
    } else {
        false
    }
}

pub fn init_process() {
    // Writing to a closed helper process (for example a clipboard helper that
    // already exited) should return an error instead of killing the launcher.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
}

pub struct InstanceLock {
    file: File,
}

impl Drop for InstanceLock {
    fn drop(&mut self) {
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

fn runtime_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            return path;
        }
    }
    std::env::temp_dir()
}

pub fn acquire_instance_lock() -> Result<InstanceLock, String> {
    let dir = runtime_dir();
    let path = dir.join(format!("mestlauch-{}.lock", crate::runtime::instance_key()));
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&path)
        .map_err(|error| {
            format!(
                "could not open the single-instance lock {}: {error}",
                path.display()
            )
        })?;
    let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if locked != 0 {
        let error = std::io::Error::last_os_error();
        if error.kind() == std::io::ErrorKind::WouldBlock {
            return Err(format!(
                "Mestlauch is already running for this profile ({})",
                crate::runtime::profile_label()
            ));
        }
        return Err(format!(
            "could not acquire the single-instance lock: {error}"
        ));
    }
    let _ = file.set_len(0);
    let _ = writeln!(file, "{}", std::process::id());
    let _ = file.flush();
    Ok(InstanceLock { file })
}

pub(crate) fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

pub(crate) fn data_home() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        return PathBuf::from(dir);
    }
    home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".local")
        .join("share")
}

pub(crate) fn data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let raw = std::env::var_os("XDG_DATA_DIRS")
        .unwrap_or_else(|| OsString::from("/usr/local/share:/usr/share"));
    for part in std::env::split_paths(&raw) {
        if !part.as_os_str().is_empty() && !dirs.contains(&part) {
            dirs.push(part);
        }
    }
    for extra in [
        home_dir().map(|home| home.join(".local/share/flatpak/exports/share")),
        Some(PathBuf::from("/var/lib/flatpak/exports/share")),
    ]
    .into_iter()
    .flatten()
    {
        if extra.is_dir() && !dirs.contains(&extra) {
            dirs.push(extra);
        }
    }
    dirs
}

pub(crate) fn find_program(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        let path = PathBuf::from(name);
        return is_executable(&path).then_some(path);
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let candidate = dir.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn find_program_in(names: &[&str]) -> Option<PathBuf> {
    names.iter().find_map(|name| find_program(name))
}

pub(crate) fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

pub(crate) fn spawn_detached(mut command: Command) -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    command.stdin(Stdio::null());
    command.stdout(Stdio::null());
    command.stderr(Stdio::null());
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("failed to start process: {error}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}
