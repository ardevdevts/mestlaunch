use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone, Debug, Default)]
pub struct RuntimeConfig {
    pub agent: bool,
    pub data_dir: Option<PathBuf>,
}

static CONFIG: OnceLock<RuntimeConfig> = OnceLock::new();

pub fn init_from_env_and_args() -> Result<(), String> {
    let mut agent = env_flag("MESTLAUCH_AGENT");
    let mut data_dir = std::env::var_os("MESTLAUCH_DATA_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let text = arg.to_string_lossy();
        match text.as_ref() {
            "--agent" => agent = true,
            "--data-dir" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--data-dir needs a path".to_string())?;
                data_dir = Some(PathBuf::from(value));
            }
            "--help" | "-h" => {
                print_usage();
                std::process::exit(0);
            }
            _ if text.starts_with("--data-dir=") => {
                let value = &text["--data-dir=".len()..];
                if value.is_empty() {
                    return Err("--data-dir needs a path".to_string());
                }
                data_dir = Some(PathBuf::from(value));
            }
            _ => {}
        }
    }
    if agent && data_dir.is_none() {
        data_dir = Some(std::env::temp_dir().join("mestlauch-agent"));
    }
    if let Some(dir) = &data_dir {
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("cannot create data dir {}: {error}", dir.display()))?;
        let canonical = clean_path(std::fs::canonicalize(dir).unwrap_or_else(|_| dir.clone()));
        if agent && same_path(&canonical, &default_profile_dir()) {
            return Err(format!(
                "refusing to run --agent against the real profile at {}; pass --data-dir or unset MESTLAUCH_DATA_DIR",
                canonical.display()
            ));
        }
        data_dir = Some(canonical);
    }
    let _ = CONFIG.set(RuntimeConfig { agent, data_dir });
    Ok(())
}

fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

pub(crate) fn default_profile_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("Mestlauch");
        }
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            return PathBuf::from(home).join(".mestlauch");
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(data_home) = std::env::var_os("XDG_DATA_HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
        {
            return data_home.join("mestlauch");
        }
        if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
            return PathBuf::from(home).join(".local").join("share").join("mestlauch");
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".mestlauch");
        }
    }
    PathBuf::from(".")
}

fn clean_path(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

fn same_path(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        let normalize = |path: &Path| {
            let canonical = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            let text = clean_path(canonical)
                .to_string_lossy()
                .replace('/', "\\")
                .to_ascii_lowercase();
            text.trim_end_matches('\\').to_string()
        };
        return normalize(a) == normalize(b);
    }
    #[cfg(not(windows))]
    {
        let normalize = |path: &Path| {
            clean_path(std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()))
                .to_string_lossy()
                .trim_end_matches('/')
                .to_string()
        };
        normalize(a) == normalize(b)
    }
}

pub fn config() -> &'static RuntimeConfig {
    CONFIG.get_or_init(RuntimeConfig::default)
}

pub fn is_agent() -> bool {
    config().agent
}

pub fn data_dir() -> Option<&'static PathBuf> {
    config().data_dir.as_ref()
}

pub fn profile_label() -> String {
    match data_dir() {
        Some(dir) => dir.display().to_string(),
        None => default_profile_dir().display().to_string(),
    }
}

pub fn instance_key() -> String {
    let label = profile_label().to_ascii_lowercase();
    let mut hasher = DefaultHasher::new();
    label.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn print_usage() {
    let agent_dir = std::env::temp_dir().join("mestlauch-agent");
    println!(
        "Mestlauch — keyboard-first launcher\n\n\
         Usage: mestlauch [--agent] [--data-dir <path>]\n\n\
         Options:\n\
           --agent             Safe mode for coding agents: isolated profile, no global hotkeys,\n\
                               no tray icon, no clipboard capture, no focus stealing, and platform\n\
                               effects (open app/URL, system actions, clipboard writes, paste) are\n\
                               logged instead of executed.\n\
           --data-dir <path>   Store settings, clipboard history, and exports in <path>.\n\
                               Defaults to {} with --agent.\n\n\
         Environment:\n\
           MESTLAUCH_AGENT=1        Same as --agent\n\
           MESTLAUCH_DATA_DIR=<path> Same as --data-dir\n\
           Rune headless flags (--snap, --tree, --script, --scene, ...) are passed through\n\
           to Rune for rendering and scripted UI verification.",
        agent_dir.display()
    );
}

#[cfg(test)]
pub fn init_test_profile() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let dir = std::env::temp_dir().join(format!("mestlauch-rune-tests-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let _ = CONFIG.set(RuntimeConfig {
            agent: true,
            data_dir: Some(dir),
        });
    });
}

#[cfg(test)]
pub fn reset_test_profile() {
    if let Some(dir) = data_dir() {
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::create_dir_all(dir);
    }
}
