use std::path::Path;

pub mod file_actions;
pub mod folder_picker;

pub use file_actions::{
    copy_file_to_clipboard, duplicate_file, open_in_terminal, preview_file, recycle_path,
    rename_file, run_as_admin,
};
pub use folder_picker::pick_folder;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeKind {
    Local,
    Removable,
    Network,
    Optical,
    Virtual,
    Unknown,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FileMeta {
    pub is_dir: bool,
    pub size_bytes: Option<u64>,
    pub created: Option<u64>,
    pub modified: Option<u64>,
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

/// Whether a path is a runnable executable on this platform, used to decide
/// whether to expose Run as admin.
pub fn is_executable_file(path: &Path) -> bool {
    #[cfg(windows)]
    {
        path.extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "exe" | "bat" | "cmd" | "com" | "msi" | "ps1" | "scr" | "pif" | "cpl"
                )
            })
    }
    #[cfg(target_os = "linux")]
    {
        linux::is_executable(path)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = path;
        false
    }
}

/// Whether a scope root lives on a local fixed or removable volume.
pub fn is_indexable_location(path: &Path) -> bool {
    matches!(classify_mount(path), VolumeKind::Local | VolumeKind::Removable) && path.is_dir()
}

pub fn file_manager_name() -> &'static str {
    if cfg!(windows) {
        "File Explorer"
    } else {
        "File Manager"
    }
}

/// Extracts a PNG icon for a file or folder without reading its contents.
///
/// Under `cfg(test)` this returns `None` unless a test installs a faked icon
/// extractor, so headless view tests never extract real OS icons from the
/// developer's files.
pub fn extract_file_icon_png(path: &Path, is_dir: bool) -> Option<Vec<u8>> {
    #[cfg(test)]
    {
        if let Some(extractor) = test_file_icon_extractor() {
            return extractor(path, is_dir);
        }
        return None;
    }
    #[cfg(not(test))]
    {
        extract_file_icon_png_platform(path, is_dir)
    }
}

/// Extracts a PNG icon for an installed application.
///
/// Under `cfg(test)` this returns `None` unless a test installs a faked icon
/// extractor, so headless view tests never extract real OS icons.
pub fn extract_app_icon_png(path: &Path) -> Option<Vec<u8>> {
    #[cfg(test)]
    {
        if let Some(extractor) = test_app_icon_extractor() {
            return extractor(path);
        }
        return None;
    }
    #[cfg(not(test))]
    {
        extract_icon_png(path)
    }
}

#[cfg(test)]
type AppIconExtractor = dyn Fn(&Path) -> Option<Vec<u8>> + Send + Sync;

#[cfg(test)]
static TEST_APP_ICON_EXTRACTOR: std::sync::OnceLock<
    std::sync::Mutex<Option<std::sync::Arc<AppIconExtractor>>>,
> = std::sync::OnceLock::new();

#[cfg(test)]
fn test_app_icon_extractor() -> Option<std::sync::Arc<AppIconExtractor>> {
    TEST_APP_ICON_EXTRACTOR
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

/// Installs a faked application-icon extractor for headless view tests.
#[cfg(test)]
pub fn set_app_icon_extractor_for_tests(extractor: std::sync::Arc<AppIconExtractor>) {
    if let Ok(mut guard) = TEST_APP_ICON_EXTRACTOR
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
    {
        *guard = Some(extractor);
    }
}

/// Removes the faked application-icon extractor installed for tests.
#[cfg(test)]
pub fn clear_app_icon_extractor_for_tests() {
    if let Ok(mut guard) = TEST_APP_ICON_EXTRACTOR
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
    {
        *guard = None;
    }
}

#[cfg(test)]
type FileIconExtractor = dyn Fn(&Path, bool) -> Option<Vec<u8>> + Send + Sync;

#[cfg(test)]
static TEST_FILE_ICON_EXTRACTOR: std::sync::OnceLock<
    std::sync::Mutex<Option<std::sync::Arc<FileIconExtractor>>>,
> = std::sync::OnceLock::new();

#[cfg(test)]
fn test_file_icon_extractor() -> Option<std::sync::Arc<FileIconExtractor>> {
    TEST_FILE_ICON_EXTRACTOR
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
        .ok()
        .and_then(|guard| guard.clone())
}

/// Installs a faked file-icon extractor for headless view tests.
#[cfg(test)]
pub fn set_file_icon_extractor_for_tests(extractor: std::sync::Arc<FileIconExtractor>) {
    if let Ok(mut guard) = TEST_FILE_ICON_EXTRACTOR
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
    {
        *guard = Some(extractor);
    }
}

/// Removes the faked file-icon extractor installed for tests.
#[cfg(test)]
pub fn clear_file_icon_extractor_for_tests() {
    if let Ok(mut guard) = TEST_FILE_ICON_EXTRACTOR
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
    {
        *guard = None;
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod fallback {
    use std::path::Path;

    use crate::core::SystemActionKind;

    pub fn init_process() {}

    #[allow(dead_code)]
    pub fn extract_file_icon_png_platform(_path: &Path, _is_dir: bool) -> Option<Vec<u8>> {
        None
    }

    pub struct InstanceLock;

    pub fn acquire_instance_lock() -> Result<InstanceLock, String> {
        Ok(InstanceLock)
    }

    pub fn extract_icon_png(_path: &Path) -> Option<Vec<u8>> {
        None
    }

    pub fn open_path(_path: &Path) -> Result<(), String> {
        Err("opening paths is not implemented on this platform".to_string())
    }

    pub fn open_url(_url: &str) -> Result<(), String> {
        Err("opening URLs is not implemented on this platform".to_string())
    }

    pub fn reveal_path(_path: &Path) -> Result<(), String> {
        Err("revealing paths is not implemented on this platform".to_string())
    }

    pub fn run_system_action(_kind: SystemActionKind) -> Result<(), String> {
        Err("system actions are not implemented on this platform".to_string())
    }

    pub fn copy_to_clipboard(_text: &str) -> Result<(), String> {
        Err("clipboard is not implemented on this platform".to_string())
    }

    pub fn read_clipboard(
        _ignore_confidential: bool,
    ) -> Result<Option<crate::core::clipboard::ClipboardPayload>, String> {
        Err("clipboard is not implemented on this platform".to_string())
    }

    pub fn write_clipboard(
        _payload: &crate::core::clipboard::ClipboardPayload,
    ) -> Result<(), String> {
        Err("clipboard is not implemented on this platform".to_string())
    }

    pub fn foreground_window() -> Option<isize> {
        None
    }

    pub fn foreground_app_name() -> Option<String> {
        None
    }

    pub fn remember_foreground_window() {}

    pub fn restore_foreground_window() {}

    pub fn paste_to_window(_hwnd: isize) -> Result<(), String> {
        Err("pasting is not implemented on this platform".to_string())
    }

    pub fn move_launcher_to_current_desktop(_window: &rune::WindowHandle) {}

    pub fn prepare_launcher_window(
        _window: &rune::WindowHandle,
        _width: f32,
        _initial_height: f32,
        _expanded_height: f32,
        _saved_position: Option<(i32, i32)>,
    ) {
    }

    pub fn finish_launcher_window(_window: &rune::WindowHandle) {}

    pub fn prepare_launcher_window_hide(_window: &rune::WindowHandle) {}

    pub fn consume_self_write(_payload: &crate::core::clipboard::ClipboardPayload) -> bool {
        false
    }

    pub fn format_local_datetime(timestamp: f64) -> String {
        use crate::core::clipboard::{format_datetime_parts, utc_datetime_parts};
        format_datetime_parts(
            utc_datetime_parts(timestamp),
            utc_datetime_parts(crate::app::now_secs()),
        )
    }

    pub fn http_get(_url: &str) -> Result<String, String> {
        Err("network requests are not implemented on this platform".to_string())
    }

    pub fn locale_number_format() -> (char, char) {
        ('.', ',')
    }

    pub fn classify_mount(_path: &Path) -> super::VolumeKind {
        super::VolumeKind::Unknown
    }

    pub fn is_symlink(_path: &Path) -> bool {
        false
    }

    pub fn is_hidden_or_system(_path: &Path) -> bool {
        false
    }

    pub fn is_cloud_placeholder(_path: &Path) -> bool {
        false
    }

    pub fn file_metadata(_path: &Path) -> Option<super::FileMeta> {
        None
    }

}

#[cfg(not(any(windows, target_os = "linux")))]
pub use fallback::*;
