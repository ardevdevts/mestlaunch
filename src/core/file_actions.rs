//! Pure validation and naming helpers for file mutations (PER-89).
//!
//! No filesystem writes happen here; callers validate before touching disk.

use std::path::{Path, PathBuf};

/// Characters rejected in file names across platforms. Keeping one conservative
/// set avoids creating names that cannot be moved, copied, or synced later.
const ILLEGAL_CHARS: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

const WINDOWS_RESERVED_STEMS: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Validates a replacement file or folder name before any disk operation.
///
/// `windows_reserved` is `cfg!(windows)` in production and can be forced in
/// tests to check the Windows reserved-name rules on Linux.
pub fn validate_file_name(name: &str, windows_reserved: bool) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Name cannot be empty".to_string());
    }
    if name == "." || name == ".." {
        return Err("Use a different name".to_string());
    }
    if let Some(ch) = name.chars().find(|ch| {
        ILLEGAL_CHARS.contains(ch) || ch.is_control()
    }) {
        return Err(format!("Name cannot contain '{}'", ch));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err("Name cannot end with a dot or space".to_string());
    }
    if name.len() > 255 {
        return Err("Name is too long".to_string());
    }
    if windows_reserved {
        let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
        if WINDOWS_RESERVED_STEMS.contains(&stem.as_str()) {
            return Err(format!("'{stem}' is a reserved name on Windows"));
        }
    }
    Ok(())
}

/// Collision-safe sibling name for Save as Duplicate: `name (copy).ext`, then
/// `name (2).ext`, `name (3).ext`, and so on.
///
/// `attempt` starts at 1 for `(copy)`, 2 for `(2)`, etc. `is_dir` keeps dots in
/// folder names intact instead of treating the last dot as an extension.
pub fn duplicate_candidate(path: &Path, attempt: usize, is_dir: bool) -> PathBuf {
    let Some(parent) = path.parent() else {
        return PathBuf::from(path.file_name().unwrap_or_default());
    };
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let suffix = if attempt <= 1 {
        " (copy)".to_string()
    } else {
        format!(" ({attempt})")
    };
    let candidate = if !is_dir {
        match name.rfind('.').filter(|dot| *dot > 0) {
            Some(dot) => format!("{}{}{}", &name[..dot], suffix, &name[dot..]),
            None => format!("{}{}", name, suffix),
        }
    } else {
        format!("{}{}", name, suffix)
    };
    parent.join(candidate)
}

/// Returns the first non-existing sibling target for a duplicate operation.
pub fn duplicate_target(path: &Path, is_dir: bool) -> PathBuf {
    for attempt in 1..10_000 {
        let candidate = duplicate_candidate(path, attempt, is_dir);
        if !candidate.exists() {
            return candidate;
        }
    }
    duplicate_candidate(path, 10_000, is_dir)
}

/// Recoverable-delete label for the current platform.
pub fn trash_label() -> &'static str {
    if cfg!(windows) {
        "Recycle Bin"
    } else {
        "Trash"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_illegal_and_trailing_names() {
        assert!(validate_file_name("", false).is_err());
        assert!(validate_file_name("   ", false).is_err());
        assert!(validate_file_name(".", false).is_err());
        assert!(validate_file_name("..", false).is_err());
        for bad in ["a/b", "a\\b", "a:b", "a*b", "a?b", "a\"b", "a<b", "a>b", "a|b"] {
            assert!(validate_file_name(bad, false).is_err(), "reject {bad}");
        }
        assert!(validate_file_name("report.", false).is_err());
        assert!(validate_file_name("report ", false).is_err());
        assert!(validate_file_name("a\0b", false).is_err());
        assert!(validate_file_name(&"x".repeat(256), false).is_err());
    }

    #[test]
    fn respects_windows_reserved_names_only_when_requested() {
        for name in ["CON", "con.txt", "LPT9", "aux.md", "COM1"] {
            assert!(validate_file_name(name, false).is_ok(), "Linux allows {name}");
            assert!(validate_file_name(name, true).is_err(), "Windows rejects {name}");
        }
        assert!(validate_file_name("CONSOLE.txt", true).is_ok());
        assert!(validate_file_name("report.pdf", true).is_ok());
    }

    #[test]
    fn duplicate_candidates_preserve_extension_and_escape_collisions() {
        let dir = std::env::temp_dir().join("mestlauch-duplicate-candidate-test");
        let file = dir.join("notes.txt");
        assert_eq!(duplicate_candidate(&file, 1, false), dir.join("notes (copy).txt"));
        assert_eq!(duplicate_candidate(&file, 2, false), dir.join("notes (2).txt"));
        assert_eq!(
            duplicate_candidate(&dir.join(".env"), 1, false),
            dir.join(".env (copy)")
        );
        assert_eq!(
            duplicate_candidate(&dir.join("my.folder"), 1, true),
            dir.join("my.folder (copy)")
        );
    }
}
