//! Platform action seams for file mutations and shell delegation (PER-89).
//!
//! Every method is a self-contained OS effect that checks
//! `runtime::is_agent()` first so dry runs never touch real files, clipboard,
//! or processes. Tests can install a faked backend via
//! `set_file_action_backend_for_tests`, keeping fixtures inside temp folders.

use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::{Arc, Mutex, OnceLock};

pub trait FileActionBackend: Send + Sync {
    fn copy_file(&self, path: &Path) -> Result<(), String>;
    fn open_in_terminal(&self, dir: &Path) -> Result<(), String>;
    fn run_as_admin(&self, path: &Path) -> Result<(), String>;
    fn rename_file(&self, path: &Path, new_name: &str) -> Result<PathBuf, String>;
    fn recycle_path(&self, path: &Path) -> Result<(), String>;
    fn duplicate_file(&self, path: &Path) -> Result<PathBuf, String>;
    fn preview_file(&self, path: &Path) -> Result<(), String>;
}

/// The real platform backend. Only used when no test seam is installed.
pub struct SystemFileActions;

impl FileActionBackend for SystemFileActions {
    fn copy_file(&self, path: &Path) -> Result<(), String> {
        platform::copy_file(path)
    }

    fn open_in_terminal(&self, dir: &Path) -> Result<(), String> {
        platform::open_in_terminal(dir)
    }

    fn run_as_admin(&self, path: &Path) -> Result<(), String> {
        platform::run_as_admin(path)
    }

    fn rename_file(&self, path: &Path, new_name: &str) -> Result<PathBuf, String> {
        platform::rename_file(path, new_name)
    }

    fn recycle_path(&self, path: &Path) -> Result<(), String> {
        platform::recycle_path(path)
    }

    fn duplicate_file(&self, path: &Path) -> Result<PathBuf, String> {
        platform::duplicate_file(path)
    }

    fn preview_file(&self, path: &Path) -> Result<(), String> {
        platform::preview_file(path)
    }
}

#[cfg(test)]
pub type TestBackend = Arc<dyn FileActionBackend>;

#[cfg(test)]
static TEST_FILE_ACTION_BACKEND: OnceLock<Mutex<Option<TestBackend>>> = OnceLock::new();

#[cfg(test)]
fn test_backend() -> Option<TestBackend> {
    TEST_FILE_ACTION_BACKEND
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

/// Installs a faked file action backend for headless tests.
#[cfg(test)]
pub fn set_file_action_backend_for_tests(backend: TestBackend) {
    if let Ok(mut guard) = TEST_FILE_ACTION_BACKEND
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *guard = Some(backend);
    }
}

/// Removes the faked file action backend installed for tests.
#[cfg(test)]
pub fn clear_file_action_backend_for_tests() {
    if let Ok(mut guard) = TEST_FILE_ACTION_BACKEND
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *guard = None;
    }
}

fn with_backend<T>(action: impl FnOnce(&dyn FileActionBackend) -> T) -> T {
    #[cfg(test)]
    if let Some(backend) = test_backend() {
        return action(backend.as_ref());
    }
    action(&SystemFileActions)
}

pub fn copy_file_to_clipboard(path: &Path) -> Result<(), String> {
    with_backend(|backend| backend.copy_file(path))
}

pub fn open_in_terminal(dir: &Path) -> Result<(), String> {
    with_backend(|backend| backend.open_in_terminal(dir))
}

pub fn run_as_admin(path: &Path) -> Result<(), String> {
    with_backend(|backend| backend.run_as_admin(path))
}

pub fn rename_file(path: &Path, new_name: &str) -> Result<PathBuf, String> {
    with_backend(|backend| backend.rename_file(path, new_name))
}

pub fn recycle_path(path: &Path) -> Result<(), String> {
    with_backend(|backend| backend.recycle_path(path))
}

pub fn duplicate_file(path: &Path) -> Result<PathBuf, String> {
    with_backend(|backend| backend.duplicate_file(path))
}

pub fn preview_file(path: &Path) -> Result<(), String> {
    with_backend(|backend| backend.preview_file(path))
}

/// Returns the real backend, bypassing test seams, for agent-mode dry-run tests.
#[cfg(test)]
pub fn system_file_actions() -> SystemFileActions {
    SystemFileActions
}

/// Formats a FreeDesktop `.trashinfo` DeletionDate using the local wall clock.
#[cfg(target_os = "linux")]
fn trashinfo_timestamp() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&secs, &mut tm) };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

#[cfg(windows)]
mod platform {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    use windows_sys::Win32::UI::Shell::{
        FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
        SHFILEOPSTRUCTW, SHFileOperationW, SHELLEXECUTEINFOW, SHELLEXECUTEINFOW_0,
        SEE_MASK_NOCLOSEPROCESS, ShellExecuteExW,
    };

    use crate::core::clipboard::ClipboardPayload;
    use crate::core::file_actions::{duplicate_target, validate_file_name};
    use crate::platform::write_clipboard;

    use super::super::{agent_dry_run, shell, target_lossy, wide};

    pub fn copy_file(path: &Path) -> Result<(), String> {
        if agent_dry_run("copy file", &path.display().to_string()) {
            return Ok(());
        }
        write_clipboard(&ClipboardPayload::Files(vec![path.display().to_string()]))
    }

    pub fn open_in_terminal(dir: &Path) -> Result<(), String> {
        if agent_dry_run("open in terminal", &dir.display().to_string()) {
            return Ok(());
        }
        if !dir.is_dir() {
            return Err("Open in Terminal is available for folders only".to_string());
        }
        if std::process::Command::new("wt.exe")
            .arg("-d")
            .arg(dir)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.current_dir(dir);
        cmd.spawn()
            .map(|_| ())
            .map_err(|error| format!("failed to open terminal: {error}"))
    }

    pub fn run_as_admin(path: &Path) -> Result<(), String> {
        if agent_dry_run("run as admin", &path.display().to_string()) {
            return Ok(());
        }
        if !path.is_file() {
            return Err("Run as admin is available for executables only".to_string());
        }
        let file = wide(path.as_os_str());
        let verb = wide(OsStr::new("runas"));
        let info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            hwnd: std::ptr::null_mut(),
            lpVerb: verb.as_ptr(),
            lpFile: file.as_ptr(),
            lpParameters: std::ptr::null(),
            lpDirectory: std::ptr::null(),
            nShow: 1,
            hInstApp: std::ptr::null_mut(),
            lpIDList: std::ptr::null_mut(),
            lpClass: std::ptr::null(),
            hkeyClass: std::ptr::null_mut(),
            dwHotKey: 0,
            Anonymous: SHELLEXECUTEINFOW_0 {
                hIcon: std::ptr::null_mut(),
            },
            hProcess: std::ptr::null_mut(),
        };
        let ok = unsafe { ShellExecuteExW(&info as *const _ as *mut _) };
        if ok != 0 {
            Ok(())
        } else {
            Err(format!("ShellExecuteExW(runas) failed for {}", path.display()))
        }
    }

    pub fn rename_file(path: &Path, new_name: &str) -> Result<PathBuf, String> {
        if agent_dry_run("rename file", &format!("{} -> {new_name}", path.display())) {
            return Ok(path.with_file_name(new_name));
        }
        validate_file_name(new_name, true)?;
        let Some(parent) = path.parent() else {
            return Err("cannot rename a root path".to_string());
        };
        let target = parent.join(new_name);
        if target.exists() {
            return Err(format!("'{}' already exists", new_name));
        }
        let from = wide(path.as_os_str());
        let to = wide(target.as_os_str());
        let ok = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) };
        if ok != 0 {
            Ok(target)
        } else {
            Err(std::io::Error::last_os_error().to_string())
        }
    }

    pub fn recycle_path(path: &Path) -> Result<(), String> {
        if agent_dry_run("recycle path", &path.display().to_string()) {
            return Ok(());
        }
        let mut from: Vec<u16> = path.as_os_str().encode_wide().collect();
        from.push(0);
        from.push(0);
        let mut op = SHFILEOPSTRUCTW {
            hwnd: std::ptr::null_mut(),
            wFunc: FO_DELETE,
            pFrom: from.as_ptr(),
            pTo: std::ptr::null(),
            fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
            fAnyOperationsAborted: 0,
            hNameMappings: std::ptr::null_mut(),
            lpszProgressTitle: std::ptr::null(),
        };
        let result = unsafe { SHFileOperationW(&mut op) };
        if result == 0 && op.fAnyOperationsAborted == 0 {
            Ok(())
        } else {
            Err(format!("could not move to Recycle Bin (code {result}); {}", target_lossy(from.as_ptr())))
        }
    }

    pub fn duplicate_file(path: &Path) -> Result<PathBuf, String> {
        let is_dir = path.is_dir();
        if agent_dry_run("duplicate file", &path.display().to_string()) {
            return Ok(duplicate_target(path, is_dir));
        }
        let target = duplicate_target(path, is_dir);
        copy_entry(path, &target, is_dir)?;
        Ok(target)
    }

    fn copy_entry(source: &Path, target: &Path, is_dir: bool) -> Result<(), String> {
        if !is_dir {
            return std::fs::copy(source, target)
                .map(|_| ())
                .map_err(|error| format!("failed to duplicate: {error}"));
        }
        std::fs::create_dir_all(target)
            .map_err(|error| format!("failed to duplicate folder: {error}"))?;
        for entry in std::fs::read_dir(source)
            .map_err(|error| format!("failed to read folder: {error}"))?
        {
            let entry = entry.map_err(|error| error.to_string())?;
            let file_type = entry
                .file_type()
                .map_err(|error| format!("failed to read entry type: {error}"))?;
            if file_type.is_symlink() {
                continue;
            }
            let child_target = target.join(entry.file_name());
            copy_entry(&entry.path(), &child_target, file_type.is_dir())?;
        }
        Ok(())
    }

    pub fn preview_file(path: &Path) -> Result<(), String> {
        if agent_dry_run("preview file", &path.display().to_string()) {
            return Ok(());
        }
        shell::shell_execute("preview", path.as_os_str(), None)
            .or_else(|_| shell::open_path(path))
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::ffi::OsString;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use crate::core::clipboard::ClipboardPayload;
    use crate::core::file_actions::{duplicate_target, validate_file_name};
    use crate::platform::write_clipboard;

    use super::super::linux::{agent_dry_run, find_program, home_dir, is_executable, spawn_detached};
    use super::super::shell::{open_path, terminal_command};
    use super::super::linux::uri::path_to_file_uri;
    use super::trashinfo_timestamp;

    pub fn copy_file(path: &Path) -> Result<(), String> {
        if agent_dry_run("copy file", &path.display().to_string()) {
            return Ok(());
        }
        write_clipboard(&ClipboardPayload::Files(vec![path.display().to_string()]))
    }

    pub fn open_in_terminal(dir: &Path) -> Result<(), String> {
        if agent_dry_run("open in terminal", &dir.display().to_string()) {
            return Ok(());
        }
        if !dir.is_dir() {
            return Err("Open in Terminal is available for folders only".to_string());
        }
        let shell = std::env::var_os("SHELL")
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| OsString::from("sh"));
        let mut command = terminal_command(&[shell]).ok_or_else(|| {
            "no terminal emulator found (set $TERMINAL or install one)".to_string()
        })?;
        command.current_dir(dir);
        spawn_detached(command)
    }

    pub fn run_as_admin(path: &Path) -> Result<(), String> {
        if agent_dry_run("run as admin", &path.display().to_string()) {
            return Ok(());
        }
        if !is_executable(path) {
            return Err("Run as admin is available for executables only".to_string());
        }
        for program in ["pkexec", "sudo"] {
            if let Some(path_to_program) = find_program(program) {
                let mut command = Command::new(path_to_program);
                command.arg("--").arg(path);
                return spawn_detached(command);
            }
        }
        Err("no elevation tool found (install pkexec or sudo)".to_string())
    }

    pub fn rename_file(path: &Path, new_name: &str) -> Result<PathBuf, String> {
        if agent_dry_run("rename file", &format!("{} -> {new_name}", path.display())) {
            return Ok(path.with_file_name(new_name));
        }
        validate_file_name(new_name, cfg!(windows))?;
        let Some(parent) = path.parent() else {
            return Err("cannot rename a root path".to_string());
        };
        let target = parent.join(new_name);
        if target.exists() {
            return Err(format!("'{}' already exists", new_name));
        }
        fs::rename(path, &target).map_err(|error| format!("failed to rename: {error}"))?;
        Ok(target)
    }

    pub fn recycle_path(path: &Path) -> Result<(), String> {
        if agent_dry_run("recycle path", &path.display().to_string()) {
            return Ok(());
        }
        if let Some(gio) = find_program("gio") {
            if let Ok(output) = Command::new(gio).arg("trash").arg("--").arg(path).output() {
                if output.status.success() {
                    return Ok(());
                }
                let stderr = String::from_utf8_lossy(&output.stderr);
                eprintln!("mestlauch: gio trash failed: {}", stderr.trim());
            }
        }
        move_to_freedesktop_trash(path)
    }

    /// FreeDesktop Trash fallback when `gio` is unavailable: move the entry into
    /// `$XDG_DATA_HOME/Trash` (or `~/.local/share/Trash`) with a `.trashinfo`
    /// sidecar so the delete is always recoverable, never permanent.
    fn move_to_freedesktop_trash(path: &Path) -> Result<(), String> {
        let trash_home = std::env::var_os("XDG_DATA_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .or_else(home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Trash");
        let files_dir = trash_home.join("files");
        let info_dir = trash_home.join("info");
        fs::create_dir_all(&files_dir)
            .and_then(|_| fs::create_dir_all(&info_dir))
            .map_err(|error| format!("could not create Trash directory: {error}"))?;
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .ok_or_else(|| "cannot trash a root path".to_string())?;
        let mut target = files_dir.join(&name);
        let mut info_name = format!("{name}.trashinfo");
        for attempt in 2..10_000 {
            if !target.exists() && !info_dir.join(&info_name).exists() {
                break;
            }
            let candidate_name = format!("{name} ({attempt})");
            target = files_dir.join(&candidate_name);
            info_name = format!("{candidate_name}.trashinfo");
        }
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let deletion_date = trashinfo_timestamp();
        let info = format!(
            "[Trash Info]\nPath={}\nDeletionDate={deletion_date}\n",
            path_to_file_uri(&absolute)
        );
        fs::rename(path, &target)
            .map_err(|error| format!("failed to move to Trash: {error}"))?;
        if let Err(error) = fs::write(info_dir.join(&info_name), info) {
            // Restore the entry so a failed sidecar write never loses the file.
            let _ = fs::rename(&target, path);
            return Err(format!("failed to write Trash info: {error}"));
        }
        Ok(())
    }

    pub fn duplicate_file(path: &Path) -> Result<PathBuf, String> {
        let is_dir = path.is_dir();
        if agent_dry_run("duplicate file", &path.display().to_string()) {
            return Ok(duplicate_target(path, is_dir));
        }
        let target = duplicate_target(path, is_dir);
        copy_entry(path, &target, is_dir)?;
        Ok(target)
    }

    fn copy_entry(source: &Path, target: &Path, is_dir: bool) -> Result<(), String> {
        if !is_dir {
            return fs::copy(source, target)
                .map(|_| ())
                .map_err(|error| format!("failed to duplicate: {error}"));
        }
        fs::create_dir_all(target)
            .map_err(|error| format!("failed to duplicate folder: {error}"))?;
        for entry in fs::read_dir(source)
            .map_err(|error| format!("failed to read folder: {error}"))?
        {
            let entry = entry.map_err(|error| error.to_string())?;
            let file_type = entry
                .file_type()
                .map_err(|error| format!("failed to read entry type: {error}"))?;
            if file_type.is_symlink() {
                continue;
            }
            let child_target = target.join(entry.file_name());
            copy_entry(&entry.path(), &child_target, file_type.is_dir())?;
        }
        Ok(())
    }

    pub fn preview_file(path: &Path) -> Result<(), String> {
        if agent_dry_run("preview file", &path.display().to_string()) {
            return Ok(());
        }
        if let Some(gio) = find_program("gio") {
            let mut command = Command::new(gio);
            command.arg("open").arg(path);
            if spawn_detached(command).is_ok() {
                return Ok(());
            }
        }
        if let Some(xdg_open) = find_program("xdg-open") {
            let mut command = Command::new(xdg_open);
            command.arg(path);
            if spawn_detached(command).is_ok() {
                return Ok(());
            }
        }
        open_path(path)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use std::path::{Path, PathBuf};

    pub fn copy_file(_path: &Path) -> Result<(), String> {
        Err("file actions are not implemented on this platform".to_string())
    }
    pub fn open_in_terminal(_dir: &Path) -> Result<(), String> {
        Err("file actions are not implemented on this platform".to_string())
    }
    pub fn run_as_admin(_path: &Path) -> Result<(), String> {
        Err("file actions are not implemented on this platform".to_string())
    }
    pub fn rename_file(_path: &Path, _new_name: &str) -> Result<PathBuf, String> {
        Err("file actions are not implemented on this platform".to_string())
    }
    pub fn recycle_path(_path: &Path) -> Result<(), String> {
        Err("file actions are not implemented on this platform".to_string())
    }
    pub fn duplicate_file(_path: &Path) -> Result<PathBuf, String> {
        Err("file actions are not implemented on this platform".to_string())
    }
    pub fn preview_file(_path: &Path) -> Result<(), String> {
        Err("file actions are not implemented on this platform".to_string())
    }
}
