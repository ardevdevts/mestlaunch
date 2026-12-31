use std::fs;
use std::path::{Path, PathBuf};

use super::{data_dirs, data_home};

pub const APP_ID: &str = "mestlauch";
const GENERATED_MARKER: &str = "X-Mestlauch-Generated=true";

/// Ensures a desktop entry matching [`APP_ID`] is visible to the desktop.
///
/// Wayland's GlobalShortcuts portal requires the calling application to have an
/// app id, and `org.freedesktop.host.portal.Registry` resolves that id through
/// a `<app_id>.desktop` file. Development builds run straight from `target/`
/// without one, so the portal rejects shortcut registration with "An app id is
/// required" and never shows its consent dialog. Write a user desktop entry
/// pointing at the current executable unless one is already installed.
pub fn ensure_desktop_entry() -> Result<(), String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("cannot resolve the Mestlauch executable: {error}"))?;
    let applications = data_home().join("applications");
    if !applications.is_absolute() {
        return Err(format!(
            "cannot install the desktop entry into non-absolute path {}",
            applications.display()
        ));
    }
    let installed_dirs: Vec<PathBuf> = data_dirs()
        .into_iter()
        .map(|dir| dir.join("applications"))
        .collect();
    ensure_desktop_entry_in(&applications, &installed_dirs, &executable)
}

fn ensure_desktop_entry_in(
    applications: &Path,
    installed_dirs: &[PathBuf],
    executable: &Path,
) -> Result<(), String> {
    let filename = format!("{APP_ID}.desktop");

    // Respect a package-installed entry in any system or Flatpak data dir.
    if installed_dirs
        .iter()
        .any(|dir| dir.join(&filename).is_file())
    {
        return Ok(());
    }

    let path = applications.join(&filename);
    let existing = fs::read_to_string(&path).ok();
    if let Some(existing) = &existing {
        // Never overwrite a desktop entry the user or another installer owns.
        if !existing.contains(GENERATED_MARKER) {
            return Ok(());
        }
    }

    let contents = desktop_entry(executable);
    if existing.as_deref() == Some(contents.as_str()) {
        return Ok(());
    }

    fs::create_dir_all(applications).map_err(|error| {
        format!(
            "cannot create desktop entry directory {}: {error}",
            applications.display()
        )
    })?;
    let temporary = applications.join(format!(".{filename}.{}.tmp", std::process::id()));
    fs::write(&temporary, &contents).map_err(|error| {
        format!(
            "cannot write desktop entry {}: {error}",
            temporary.display()
        )
    })?;
    if let Err(error) = fs::rename(&temporary, &path) {
        let _ = fs::remove_file(&temporary);
        return Err(format!(
            "cannot install desktop entry {}: {error}",
            path.display()
        ));
    }
    Ok(())
}

fn desktop_entry(executable: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=Mestlauch\n\
         GenericName=Application Launcher\n\
         Comment=Keyboard-first application launcher\n\
         Exec={}\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         Categories=Utility;System;\n\
         Keywords=launcher;search;keyboard;calculator;clipboard;\n\
         StartupNotify=true\n\
         StartupWMClass={APP_ID}\n\
         {GENERATED_MARKER}\n",
        quote_exec_arg(executable)
    )
}

fn quote_exec_arg(path: &Path) -> String {
    let mut quoted = String::from("\"");
    for ch in path.to_string_lossy().chars() {
        match ch {
            '\\' | '"' | '`' | '$' => {
                quoted.push('\\');
                quoted.push(ch);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(ch),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn temp_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "mestlauch-desktop-entry-{}-{}-{name}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn creates_a_generated_desktop_entry() {
        let root = temp_root("create");
        let applications = root.join("user/applications");
        let executable = Path::new("/opt/Mest lauch/bin/mestlaunch");
        ensure_desktop_entry_in(&applications, &[], executable).unwrap();
        let entry = fs::read_to_string(applications.join("mestlauch.desktop")).unwrap();
        assert!(entry.contains("Name=Mestlauch"));
        assert!(entry.contains("Exec=\"/opt/Mest lauch/bin/mestlaunch\""));
        assert!(entry.contains(GENERATED_MARKER));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn quotes_exec_special_characters_and_percent() {
        assert_eq!(
            quote_exec_arg(Path::new("/tmp/a$b%c\"d")),
            "\"/tmp/a\\$b%%c\\\"d\""
        );
    }

    #[test]
    fn respects_an_existing_user_desktop_entry() {
        let root = temp_root("user-entry");
        let applications = root.join("user/applications");
        fs::create_dir_all(&applications).unwrap();
        let path = applications.join("mestlauch.desktop");
        fs::write(&path, "[Desktop Entry]\nName=Custom\n").unwrap();
        ensure_desktop_entry_in(&applications, &[], Path::new("/bin/mestlauch")).unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[Desktop Entry]\nName=Custom\n"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn skips_when_a_package_installed_entry_exists() {
        let root = temp_root("installed");
        let applications = root.join("user/applications");
        let installed = root.join("usr/applications");
        fs::create_dir_all(&installed).unwrap();
        fs::write(installed.join("mestlauch.desktop"), "[Desktop Entry]\n").unwrap();
        ensure_desktop_entry_in(
            &applications,
            &[installed],
            Path::new("/usr/bin/mestlaunch"),
        )
        .unwrap();
        assert!(!applications.join("mestlauch.desktop").exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn updates_a_generated_entry_when_the_executable_moves() {
        let root = temp_root("update");
        let applications = root.join("user/applications");
        ensure_desktop_entry_in(&applications, &[], Path::new("/old/mestlaunch")).unwrap();
        ensure_desktop_entry_in(&applications, &[], Path::new("/new/mestlaunch")).unwrap();
        let entry = fs::read_to_string(applications.join("mestlauch.desktop")).unwrap();
        assert!(entry.contains("Exec=\"/new/mestlaunch\""));
        assert!(!entry.contains("/old/mestlaunch"));
        let _ = fs::remove_dir_all(root);
    }
}
