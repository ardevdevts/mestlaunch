use std::path::{Component, Path, PathBuf};

/// Lexically normalizes a path without touching the filesystem.
///
/// Collapses `.` and `..` components, drops redundant separators, and removes
/// a trailing separator so paths from settings and the scanner share one shape.
pub fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if out
                    .components()
                    .next_back()
                    .is_some_and(|last| matches!(last, Component::Normal(_)))
                {
                    out.pop();
                } else if !path.is_absolute() {
                    out.push(component);
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Case-insensitive dedupe key on Windows, exact normalized path elsewhere.
pub fn path_key(path: &Path) -> String {
    let normalized = normalize_path(path);
    #[cfg(windows)]
    {
        normalized.to_string_lossy().replace('/', "\\").to_ascii_lowercase()
    }
    #[cfg(not(windows))]
    {
        normalized.to_string_lossy().into_owned()
    }
}

/// Forward-slash string form used for glob matching across platforms.
pub fn glob_path(path: &Path) -> String {
    normalize_path(path).to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_collapses_dot_components() {
        let path = normalize_path(Path::new("/home/me/./docs/../notes/"));
        assert_eq!(path, PathBuf::from("/home/me/notes"));
    }

    #[test]
    fn normalize_keeps_relative_parents() {
        let path = normalize_path(Path::new("../docs/./file.txt"));
        assert_eq!(path, PathBuf::from("../docs/file.txt"));
    }
}
