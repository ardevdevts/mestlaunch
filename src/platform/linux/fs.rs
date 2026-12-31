use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::platform::{FileMeta, VolumeKind};

const NETWORK_FSTYPES: &[&str] = &[
    "nfs", "nfs4", "cifs", "smb3", "smbfs", "sshfs", "davfs", "9p", "glusterfs", "ceph",
];

const VIRTUAL_FSTYPES: &[&str] = &[
    "proc", "sysfs", "devtmpfs", "devpts", "cgroup", "cgroup2", "pstore", "efivarfs",
    "hugetlbfs", "debugfs", "tracefs", "binfmt_misc", "mqueue", "rpc_pipefs", "autofs",
    "securityfs", "bpf", "configfs", "fusectl",
];

const REMOVABLE_FSTYPES: &[&str] = &["vfat", "exfat", "msdos", "ntfs", "ntfs3", "fuseblk"];

/// Classifies the mount backing `path` using `/proc/mounts` and sysfs.
///
/// Network, virtual, and optical volumes are not crawled; local fixed and
/// removable/USB volumes are. Unknown mounts are treated conservatively as
/// not indexable. This never mounts or hydrates anything.
pub fn classify_mount(path: &Path) -> VolumeKind {
    let Ok(contents) = fs::read_to_string("/proc/mounts") else {
        return VolumeKind::Unknown;
    };
    let Some(mount) = find_longest_mount(&contents, path) else {
        return VolumeKind::Unknown;
    };
    classify_mount_entry(&mount)
}

#[derive(Clone, Debug)]
struct MountEntry {
    device: String,
    mountpoint: PathBuf,
    fstype: String,
    options: HashSet<String>,
}

fn find_longest_mount(contents: &str, path: &Path) -> Option<MountEntry> {
    let mut best: Option<MountEntry> = None;
    for line in contents.lines() {
        let mut parts = line.split_whitespace();
        let (Some(device), Some(mountpoint), Some(fstype), Some(options)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let mountpoint = PathBuf::from(unescape_mount(mountpoint));
        if !is_mount_prefix(&mountpoint, path) {
            continue;
        }
        let better = best
            .as_ref()
            .map(|current| mountpoint.components().count() > current.mountpoint.components().count())
            .unwrap_or(true);
        if better {
            best = Some(MountEntry {
                device: unescape_mount(device),
                mountpoint,
                fstype: fstype.to_string(),
                options: options.split(',').map(str::to_string).collect(),
            });
        }
    }
    best
}

fn is_mount_prefix(mountpoint: &Path, path: &Path) -> bool {
    if mountpoint == Path::new("/") {
        return path.is_absolute();
    }
    path.strip_prefix(mountpoint).is_ok()
}

fn unescape_mount(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() {
            let code = std::str::from_utf8(&bytes[i + 1..i + 4]).ok();
            if let Some(byte) = code.and_then(|code| u8::from_str_radix(code, 8).ok()) {
                out.push(byte);
                i += 4;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn classify_mount_entry(mount: &MountEntry) -> VolumeKind {
    let fstype = mount.fstype.to_ascii_lowercase();
    if mount.options.contains("noaccess") {
        return VolumeKind::Network;
    }
    if fstype.starts_with("fuse.gvfsd") || fstype.starts_with("fuse.sshfs") {
        return VolumeKind::Network;
    }
    if NETWORK_FSTYPES.iter().any(|kind| fstype == *kind) {
        return VolumeKind::Network;
    }
    if matches!(fstype.as_str(), "iso9660" | "udf") {
        return VolumeKind::Optical;
    }
    if VIRTUAL_FSTYPES.iter().any(|kind| fstype == *kind) {
        return VolumeKind::Virtual;
    }
    if removable_device(&mount.device) || REMOVABLE_FSTYPES.contains(&fstype.as_str()) {
        return VolumeKind::Removable;
    }
    if matches!(fstype.as_str(), "tmpfs" | "overlay") || mount.device.starts_with('/') {
        return VolumeKind::Local;
    }
    VolumeKind::Unknown
}

fn removable_device(device: &str) -> bool {
    let Some(name) = device.rsplit('/').next() else {
        return false;
    };
    let disk = name.trim_end_matches(|ch: char| ch.is_ascii_digit() || ch == 'p');
    if disk.is_empty() {
        return false;
    }
    fs::read_to_string(format!("/sys/block/{disk}/removable"))
        .map(|value| value.trim() == "1")
        .unwrap_or(false)
}

pub fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
}

pub fn is_hidden_or_system(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('.'))
}

const PLACEHOLDER_XATTRS: &[&[u8]] = &[
    b"user.com.microsoft.cloud",
    b"user.com.microsoft.cloudstate",
    b"user.cloud.placeholder",
    b"user.nextcloud",
];

/// `listxattr` returns NUL-separated names; only listxattr is used so no file
/// content is opened or hydrated.
fn has_placeholder_xattr(bytes: &[u8]) -> bool {
    bytes.split(|&byte| byte == b'\0').any(|name| {
        PLACEHOLDER_XATTRS
            .iter()
            .any(|marker| *marker == name)
    })
}

/// Checks cloud-placeholder xattr markers without opening or hydrating the file.
pub fn is_cloud_placeholder(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        unsafe {
            let size = libc::listxattr(c_path.as_ptr(), std::ptr::null_mut(), 0);
            if size <= 0 {
                return false;
            }
            let mut buf = vec![0u8; size as usize];
            let filled = libc::listxattr(c_path.as_ptr(), buf.as_mut_ptr().cast(), buf.len());
            if filled <= 0 {
                return false;
            }
            has_placeholder_xattr(&buf[..filled as usize])
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        false
    }
}

pub fn file_metadata(path: &Path) -> Option<FileMeta> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() {
        return None;
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_mount_entries() {
        let mount = |device: &str, fstype: &str, options: &[&str]| MountEntry {
            device: device.into(),
            mountpoint: PathBuf::from("/mnt/test"),
            fstype: fstype.into(),
            options: options.iter().map(|s| s.to_string()).collect(),
        };
        assert_eq!(classify_mount_entry(&mount("/dev/sda1", "ext4", &["rw"])), VolumeKind::Local);
        assert_eq!(classify_mount_entry(&mount("/dev/sdb1", "exfat", &["rw", "nosuid"])), VolumeKind::Removable);
        assert_eq!(classify_mount_entry(&mount("//server/share", "cifs", &["rw"])), VolumeKind::Network);
        assert_eq!(classify_mount_entry(&mount("/dev/sr0", "iso9660", &["ro"])), VolumeKind::Optical);
        assert_eq!(classify_mount_entry(&mount("proc", "proc", &["rw"])), VolumeKind::Virtual);
    }

    #[test]
    fn longest_mount_wins() {
        let mounts = "/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 /mnt/usb exfat rw 0 0\n";
        let result = find_longest_mount(mounts, Path::new("/mnt/usb/docs/a.txt")).unwrap();
        assert_eq!(result.mountpoint, PathBuf::from("/mnt/usb"));
        assert_eq!(classify_mount_entry(&result), VolumeKind::Removable);
    }

    #[test]
    fn unescapes_octal_mount_paths() {
        assert_eq!(unescape_mount(r"/mnt/My\040Drive"), "/mnt/My Drive");
    }

    #[test]
    fn parses_nul_separated_placeholder_xattrs() {
        assert!(has_placeholder_xattr(b"user.com.microsoft.cloud\0"));
        assert!(has_placeholder_xattr(b"user.cloud.placeholder"));
        assert!(has_placeholder_xattr(
            b"user.foo\0user.com.microsoft.cloudstate\0user.bar\0"
        ));
        assert!(has_placeholder_xattr(
            b"security.selinux\0user.nextcloud\0"
        ));
        assert!(!has_placeholder_xattr(b""));
        assert!(!has_placeholder_xattr(b"user.foo\0user.bar\0"));
        assert!(!has_placeholder_xattr(b"user.com.microsoft.cloudstate2\0"));
    }
}
