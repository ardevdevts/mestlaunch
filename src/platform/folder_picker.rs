//! Native folder picker seam for Settings → Files (PER-91).
//!
//! Dry-runs under `runtime::is_agent()` and never opens an OS dialog in tests
//! unless a faked backend is installed.

use std::path::PathBuf;
#[cfg(test)]
use std::sync::{Arc, Mutex, OnceLock};

pub trait FolderPickerBackend: Send + Sync {
    fn pick_folder(&self) -> Result<Option<PathBuf>, String>;
}

/// The real platform backend. Only used when no test seam is installed.
pub struct SystemFolderPicker;

impl FolderPickerBackend for SystemFolderPicker {
    fn pick_folder(&self) -> Result<Option<PathBuf>, String> {
        platform::pick_folder()
    }
}

#[cfg(test)]
pub type TestBackend = Arc<dyn FolderPickerBackend>;

#[cfg(test)]
static TEST_FOLDER_PICKER_BACKEND: OnceLock<Mutex<Option<TestBackend>>> = OnceLock::new();

#[cfg(test)]
fn test_backend() -> Option<TestBackend> {
    TEST_FOLDER_PICKER_BACKEND
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

/// Installs a faked folder picker backend for headless tests.
#[cfg(test)]
pub fn set_folder_picker_backend_for_tests(backend: TestBackend) {
    if let Ok(mut guard) = TEST_FOLDER_PICKER_BACKEND
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *guard = Some(backend);
    }
}

/// Removes the faked folder picker backend installed for tests.
#[cfg(test)]
pub fn clear_folder_picker_backend_for_tests() {
    if let Ok(mut guard) = TEST_FOLDER_PICKER_BACKEND
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *guard = None;
    }
}

pub fn pick_folder() -> Result<Option<PathBuf>, String> {
    #[cfg(test)]
    if let Some(backend) = test_backend() {
        return backend.pick_folder();
    }
    // Headless tests never spawn an OS folder dialog.
    #[cfg(test)]
    if crate::runtime::is_agent() {
        eprintln!("mestlauch[agent]: skipped folder picker: native dialog");
        return Ok(None);
    }
    SystemFolderPicker.pick_folder()
}

/// Returns the real backend, bypassing test seams, for agent dry-run tests.
#[cfg(test)]
pub fn system_folder_picker() -> SystemFolderPicker {
    SystemFolderPicker
}

#[cfg(target_os = "linux")]
mod platform {
    use std::path::PathBuf;
    use std::process::Command;

    use super::super::linux::uri::file_uri_to_path;
    use super::super::linux::{agent_dry_run, find_program};

    pub fn pick_folder() -> Result<Option<PathBuf>, String> {
        if agent_dry_run("folder picker", "native dialog") {
            return Ok(None);
        }
        match try_xdg_portal() {
            Ok(Some(path)) => return Ok(Some(path)),
            Ok(None) => return Ok(None),
            Err(()) => {}
        }
        if let Some(zenity) = find_program("zenity") {
            match Command::new(zenity)
                .args([
                    "--file-selection",
                    "--directory",
                    "--title=Select a search folder",
                ])
                .output()
            {
                Ok(output) if output.status.success() => {
                    let text = String::from_utf8_lossy(&output.stdout);
                    let path = text.trim();
                    return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
                }
                Ok(output) if output.status.code() == Some(1) => return Ok(None),
                Ok(output) => {
                    eprintln!(
                        "mestlauch: zenity folder picker failed: {}",
                        String::from_utf8_lossy(&output.stderr).trim()
                    );
                }
                Err(error) => eprintln!("mestlauch: zenity folder picker failed: {error}"),
            }
        }
        if let Some(kdialog) = find_program("kdialog") {
            match Command::new(kdialog)
                .args(["--getexistingdirectory", "$HOME", "Select a search folder"])
                .output()
            {
                Ok(output) if output.status.success() => {
                    let text = String::from_utf8_lossy(&output.stdout);
                    let path = text.trim();
                    return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
                }
                Ok(output) if output.status.code() == Some(1) => return Ok(None),
                Ok(output) => {
                    eprintln!(
                        "mestlauch: kdialog folder picker failed: {}",
                        String::from_utf8_lossy(&output.stderr).trim()
                    );
                }
                Err(error) => eprintln!("mestlauch: kdialog folder picker failed: {error}"),
            }
        }
        Err("no native folder picker available (install xdg-desktop-portal, zenity, or kdialog)"
            .to_string())
    }

    /// XDG Desktop Portal `org.freedesktop.portal.FileChooser.OpenFolder`.
    /// Returns `Err(())` when the portal is unavailable so callers can fall
    /// back to zenity or kdialog; `Ok(None)` means the user cancelled.
    fn try_xdg_portal() -> Result<Option<PathBuf>, ()> {
        let Some(gdbus) = find_program("gdbus") else {
            return Err(());
        };
        let output = Command::new(gdbus)
            .args([
                "call",
                "--session",
                "--dest",
                "org.freedesktop.portal.Desktop",
                "--object-path",
                "/org/freedesktop/portal/desktop",
                "--method",
                "org.freedesktop.portal.FileChooser.OpenFolder",
                "",
                "{}",
            ])
            .output()
            .map_err(|error| {
                eprintln!("mestlauch: XDG portal folder picker failed: {error}");
            })?;
        if !output.status.success() {
            eprintln!(
                "mestlauch: XDG portal folder picker unavailable: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
            return Err(());
        }
        let response = String::from_utf8_lossy(&output.stdout);
        Ok(parse_portal_response(&response))
    }

    fn parse_portal_response(response: &str) -> Option<PathBuf> {
        let inner = response.trim().strip_prefix('(')?.strip_suffix(')')?;
        let (code, results) = inner.split_once(',')?;
        if code.trim() != "0" {
            return None;
        }
        let key_index = results
            .find("'uri'")
            .or_else(|| results.find("\"uri\""))?;
        let after_key = &results[key_index..];
        let start = after_key.find("<'")? + 2;
        let end = after_key[start..].find("'>")? + start;
        let escaped = &after_key[start..end];
        let uri = escaped.replace("\\'", "'").replace("\\\\", "\\");
        file_uri_to_path(&uri)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_xdg_portal_open_folder_response() {
            let response =
                "(0, {'uri': <'file:///home/user/My%20Documents'>, 'writable': <true>})\n";
            assert_eq!(
                parse_portal_response(response),
                Some(PathBuf::from("/home/user/My Documents"))
            );
            assert_eq!(parse_portal_response("(1, {})\n"), None);
            assert_eq!(parse_portal_response("not a response"), None);
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::path::PathBuf;

    use windows::Win32::System::Com::{
        CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
    };
    use windows::core::Interface;

    use super::super::windows::agent_dry_run;

    pub fn pick_folder() -> Result<Option<PathBuf>, String> {
        if agent_dry_run("folder picker", "native dialog") {
            return Ok(None);
        }
        unsafe {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                    .map_err(|error| format!("could not create folder picker: {error}"))?;
            dialog
                .SetOptions(FOS_PICKFOLDERS)
                .map_err(|error| format!("could not configure folder picker: {error}"))?;
            if let Err(error) = dialog.Show(None) {
                // HRESULT_FROM_WIN32(ERROR_CANCELLED)
                if error.code().0 as u32 == 0x8007_04C7 {
                    return Ok(None);
                }
                return Err(format!("folder picker failed: {error}"));
            }
            let item = dialog
                .GetResult()
                .map_err(|error| format!("folder picker returned no selection: {error}"))?;
            let display_name = item
                .GetDisplayName(SIGDN_FILESYSPATH)
                .map_err(|error| format!("could not read selected folder: {error}"))?;
            let ptr = display_name.0;
            if ptr.is_null() {
                return Ok(None);
            }
            let mut len = 0;
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            CoTaskMemFree(Some(ptr as *const std::ffi::c_void));
            let selected = PathBuf::from(text);
            Ok(selected.is_dir().then_some(selected))
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use std::path::PathBuf;

    pub fn pick_folder() -> Result<Option<PathBuf>, String> {
        Err("folder picker is not implemented on this platform".to_string())
    }
}
