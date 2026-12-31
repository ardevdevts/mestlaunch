use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_ATTRIBUTE_SYSTEM, GetDriveTypeW, GetFileAttributesW,
};

use crate::platform::{FileMeta, VolumeKind};

use super::wide;

const INVALID_FILE_ATTRIBUTES: u32 = u32::MAX;
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const FILE_ATTRIBUTE_RECALL_ON_OPEN: u32 = 0x0004_0000;
const FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;

fn file_attributes(path: &Path) -> Option<u32> {
    let wide_path = wide(path.as_os_str());
    let attributes = unsafe { GetFileAttributesW(wide_path.as_ptr()) };
    (attributes != INVALID_FILE_ATTRIBUTES).then_some(attributes)
}

fn drive_root(path: &Path) -> Option<PathBuf> {
    let mut components = path.components();
    let prefix = components.next()?;
    let mut root = PathBuf::from(prefix.as_os_str());
    if let Some(root_component) = components.next() {
        root.push(root_component.as_os_str());
    }
    Some(root)
}

pub fn classify_mount(path: &Path) -> VolumeKind {
    let Some(root) = drive_root(path) else {
        return VolumeKind::Unknown;
    };
    let wide_root = wide(root.as_os_str());
    let drive_type = unsafe { GetDriveTypeW(wide_root.as_ptr()) };
    match drive_type {
        DRIVE_FIXED => VolumeKind::Local,
        DRIVE_REMOVABLE => VolumeKind::Removable,
        DRIVE_REMOTE => VolumeKind::Network,
        DRIVE_CDROM => VolumeKind::Optical,
        _ => VolumeKind::Unknown,
    }
}

pub fn is_symlink(path: &Path) -> bool {
    file_attributes(path)
        .is_some_and(|attributes| attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0)
}

pub fn is_hidden_or_system(path: &Path) -> bool {
    file_attributes(path).is_some_and(|attributes| {
        attributes & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
    })
}

/// Checks Windows offline/recall attributes without hydrating cloud files.
pub fn is_cloud_placeholder(path: &Path) -> bool {
    file_attributes(path).is_some_and(|attributes| {
        attributes
            & (FILE_ATTRIBUTE_OFFLINE
                | FILE_ATTRIBUTE_RECALL_ON_OPEN
                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
            != 0
    })
}

pub fn file_metadata(path: &Path) -> Option<FileMeta> {
    let meta = fs::symlink_metadata(path).ok()?;
    Some(FileMeta {
        is_dir: meta.is_dir(),
        size_bytes: if meta.is_file() { Some(meta.len()) } else { None },
        created: meta
            .created()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs()),
        modified: meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs()),
    })
}
