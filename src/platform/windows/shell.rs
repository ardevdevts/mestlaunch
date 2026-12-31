use std::ffi::OsStr;
use std::path::Path;

use windows_sys::Win32::System::Shutdown::LockWorkStation;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::core::SystemActionKind;

use super::{target_lossy, wide};

pub(crate) fn shell_execute(operation: &str, target: &OsStr, parameters: Option<&OsStr>) -> Result<(), String> {
    let operation = wide(OsStr::new(operation));
    let target = wide(target);
    let parameters = parameters.map(wide);
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            target.as_ptr(),
            parameters
                .as_ref()
                .map(|value| value.as_ptr())
                .unwrap_or(std::ptr::null()),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(format!(
            "ShellExecuteW failed for {} ({})",
            target_lossy(target.as_ptr()),
            result as isize
        ))
    }
}

pub fn open_path(path: &Path) -> Result<(), String> {
    if super::agent_dry_run("open path", &path.display().to_string()) {
        return Ok(());
    }
    shell_execute("open", path.as_os_str(), None)
}

pub fn open_url(url: &str) -> Result<(), String> {
    if super::agent_dry_run("open URL", url) {
        return Ok(());
    }
    shell_execute("open", OsStr::new(url), None)
}

pub fn reveal_path(path: &Path) -> Result<(), String> {
    if super::agent_dry_run("reveal path", &path.display().to_string()) {
        return Ok(());
    }
    std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn run_system_action(kind: SystemActionKind) -> Result<(), String> {
    if super::agent_dry_run("system action", kind.title()) {
        return Ok(());
    }
    match kind {
        SystemActionKind::OpenSettings => open_url("ms-settings:"),
        SystemActionKind::OpenTaskManager => shell_execute("open", OsStr::new("taskmgr.exe"), None),
        SystemActionKind::OpenFileExplorer => shell_execute("open", OsStr::new("explorer.exe"), None),
        SystemActionKind::OpenTerminal => {
            shell_execute("open", OsStr::new("wt.exe"), None)
                .or_else(|_| shell_execute("open", OsStr::new("cmd.exe"), None))
        }
        SystemActionKind::LockScreen => {
            let locked = unsafe { LockWorkStation() };
            if locked != 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error().to_string())
            }
        }
    }
}
