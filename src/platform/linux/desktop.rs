use std::collections::HashSet;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

const MAX_SCAN_DEPTH: usize = 4;
const TERMINAL_CANDIDATES: &[&str] = &[
    "konsole",
    "gnome-terminal",
    "kgx",
    "ptyxis",
    "kitty",
    "alacritty",
    "foot",
    "wezterm",
    "xfce4-terminal",
    "tilix",
    "mate-terminal",
    "lxterminal",
    "xterm",
    "x-terminal-emulator",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DesktopApp {
    pub id: String,
    pub name: String,
    pub comment: Option<String>,
    pub keywords: Vec<String>,
    pub path: PathBuf,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct DesktopEntry {
    entry_type: Option<String>,
    name: Option<String>,
    #[allow(dead_code)]
    generic_name: Option<String>,
    comment: Option<String>,
    exec: Option<String>,
    icon: Option<String>,
    keywords: Vec<String>,
    terminal: bool,
    no_display: bool,
    hidden: bool,
    only_show_in: Vec<String>,
    not_show_in: Vec<String>,
    try_exec: Option<String>,
    working_dir: Option<String>,
    dbus_activatable: bool,
}

pub fn scan_desktop_apps() -> Vec<DesktopApp> {
    let dirs = application_dirs();
    let current_desktop = env::var("XDG_CURRENT_DESKTOP").ok();
    scan_desktop_apps_in(&dirs, current_desktop.as_deref())
}

fn application_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let home = env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);

    let data_home = env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| home.as_ref().map(|home| home.join(".local/share")));
    if let Some(data_home) = data_home {
        push_unique_dir(&mut dirs, data_home.join("applications"));
    }

    let mut data_dirs: Vec<PathBuf> = env::var_os("XDG_DATA_DIRS")
        .filter(|value| !value.is_empty())
        .map(|value| {
            env::split_paths(&value)
                .filter(|path| path.is_absolute() && !path.as_os_str().is_empty())
                .collect()
        })
        .unwrap_or_default();
    if data_dirs.is_empty() {
        data_dirs = vec![
            PathBuf::from("/usr/local/share"),
            PathBuf::from("/usr/share"),
        ];
    }
    for dir in data_dirs {
        push_unique_dir(&mut dirs, dir.join("applications"));
    }

    if let Some(home) = home.as_ref() {
        let user_flatpak = home.join(".local/share/flatpak/exports/share/applications");
        if user_flatpak.is_dir() {
            push_unique_dir(&mut dirs, user_flatpak);
        }
    }
    let system_flatpak = PathBuf::from("/var/lib/flatpak/exports/share/applications");
    if system_flatpak.is_dir() {
        push_unique_dir(&mut dirs, system_flatpak);
    }

    dirs
}

fn push_unique_dir(dirs: &mut Vec<PathBuf>, dir: PathBuf) {
    if !dirs.iter().any(|existing| existing == &dir) {
        dirs.push(dir);
    }
}

fn scan_desktop_apps_in(dirs: &[PathBuf], current_desktop: Option<&str>) -> Vec<DesktopApp> {
    let mut seen_ids = HashSet::new();
    let mut seen_names = HashSet::new();
    let mut apps = Vec::new();

    for root in dirs {
        let mut files = Vec::new();
        collect_desktop_files(root, 0, &mut files);
        for path in files {
            let Some(id) = desktop_file_id(root, &path) else {
                continue;
            };
            if !seen_ids.insert(id.clone()) {
                continue;
            }
            let Ok(entry) = parse_desktop_file(&path) else {
                continue;
            };
            let Some(app) = desktop_app_from_entry(id, path, &entry, current_desktop) else {
                continue;
            };
            let folded_name = app.name.to_lowercase();
            if !seen_names.insert(folded_name) {
                continue;
            }
            apps.push(app);
        }
    }

    apps.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
    apps
}

fn collect_desktop_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = read_dir.flatten().collect();
    entries.sort_by_key(|entry| entry.file_name());

    for entry in entries {
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if name.is_empty() || name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        if metadata.is_dir() {
            let is_symlink = entry
                .file_type()
                .map(|file_type| file_type.is_symlink())
                .unwrap_or(false);
            if !is_symlink {
                collect_desktop_files(&path, depth + 1, out);
            }
            continue;
        }
        if !metadata.is_file() {
            continue;
        }
        let is_desktop = path
            .extension()
            .and_then(OsStr::to_str)
            .map(|extension| extension.eq_ignore_ascii_case("desktop"))
            .unwrap_or(false);
        if !is_desktop || is_backup_file_name(&name) {
            continue;
        }
        out.push(path);
    }
}

fn is_backup_file_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with('.') || lower.starts_with('#') || lower.ends_with('~') {
        return true;
    }
    const SUFFIXES: &[&str] = &[
        ".bak",
        ".orig",
        ".old",
        ".save",
        ".swp",
        ".swo",
        ".tmp",
        ".rpmnew",
        ".rpmsave",
        ".rpmorig",
        ".dpkg-old",
        ".dpkg-dist",
        ".dpkg-new",
        ".dpkg-tmp",
    ];
    if SUFFIXES.iter().any(|suffix| lower.ends_with(suffix)) {
        return true;
    }
    if let Some(stem) = lower.strip_suffix(".desktop") {
        if stem.ends_with('~') || SUFFIXES.iter().any(|suffix| stem.ends_with(suffix)) {
            return true;
        }
    }
    false
}

fn desktop_file_id(root: &Path, path: &Path) -> Option<String> {
    let relative = path.strip_prefix(root).ok()?;
    relative_desktop_id(relative)
}

fn relative_desktop_id(relative: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            _ => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("-"))
    }
}

/// Returns the freedesktop desktop file ID for a path if it lives under one of
/// the XDG application directories, falling back to the file name.
#[allow(dead_code)]
pub fn desktop_id_for_path(path: &Path) -> Option<String> {
    for dir in application_dirs() {
        if let Ok(relative) = path.strip_prefix(&dir) {
            if let Some(id) = relative_desktop_id(relative) {
                return Some(id);
            }
        }
    }
    path.file_name()
        .and_then(OsStr::to_str)
        .map(ToOwned::to_owned)
}

fn gtk_launch_id_for_path(path: &Path) -> Option<String> {
    for dir in application_dirs() {
        if let Ok(relative) = path.strip_prefix(&dir) {
            if let Some(id) = relative_id_without_desktop_suffix(relative) {
                return Some(id);
            }
        }
    }
    path.file_stem()
        .and_then(OsStr::to_str)
        .map(ToOwned::to_owned)
}

fn relative_id_without_desktop_suffix(relative: &Path) -> Option<String> {
    let components: Vec<_> = relative.components().collect();
    if components.is_empty() {
        return None;
    }
    let last_index = components.len() - 1;
    let mut parts = Vec::with_capacity(components.len());
    for (index, component) in components.iter().enumerate() {
        let Component::Normal(part) = component else {
            return None;
        };
        let text = part.to_string_lossy().into_owned();
        if index == last_index {
            parts.push(strip_desktop_extension(&text).to_string());
        } else {
            parts.push(text);
        }
    }
    Some(parts.join("-"))
}

fn strip_desktop_extension(name: &str) -> &str {
    if let Some(stripped) = name.strip_suffix(".desktop") {
        return stripped;
    }
    if name.len() >= 8 {
        if let Some(suffix) = name.get(name.len() - 8..) {
            if suffix.eq_ignore_ascii_case(".desktop") {
                return &name[..name.len() - 8];
            }
        }
    }
    Path::new(name)
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or(name)
}

fn parse_desktop_file(path: &Path) -> Result<DesktopEntry, String> {
    let bytes = fs::read(path)
        .map_err(|error| format!("could not read desktop file {}: {error}", path.display()))?;
    let content = String::from_utf8_lossy(&bytes);
    Ok(parse_desktop_entry(&content))
}

pub fn read_icon_value(path: &Path) -> Option<String> {
    let entry = parse_desktop_file(path).ok()?;
    entry
        .icon
        .map(|icon| icon.trim().to_string())
        .filter(|icon| !icon.is_empty())
}

fn parse_desktop_entry(content: &str) -> DesktopEntry {
    let mut entry = DesktopEntry::default();
    let mut in_desktop_entry = false;
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_desktop_entry = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        let Some((raw_key, raw_value)) = line.split_once('=') else {
            continue;
        };
        let key = raw_key.trim();
        let value = raw_value.trim();
        match key {
            "Type" => entry.entry_type = Some(value.to_string()),
            "Name" => entry.name = Some(unescape_string(value).trim().to_string()),
            "GenericName" => {
                entry.generic_name = Some(unescape_string(value).trim().to_string());
            }
            "Comment" => {
                let comment = unescape_string(value).trim().to_string();
                entry.comment = (!comment.is_empty()).then_some(comment);
            }
            "Exec" => entry.exec = Some(value.to_string()),
            "Icon" => {
                let icon = unescape_string(value).trim().to_string();
                entry.icon = (!icon.is_empty()).then_some(icon);
            }
            "Keywords" => entry.keywords = parse_list(value),
            "Terminal" => entry.terminal = parse_bool(value),
            "NoDisplay" => entry.no_display = parse_bool(value),
            "Hidden" => entry.hidden = parse_bool(value),
            "OnlyShowIn" => entry.only_show_in = parse_list(value),
            "NotShowIn" => entry.not_show_in = parse_list(value),
            "TryExec" => {
                let try_exec = unescape_string(value).trim().to_string();
                entry.try_exec = (!try_exec.is_empty()).then_some(try_exec);
            }
            "WorkingDir" => {
                let working_dir = unescape_string(value).trim().to_string();
                entry.working_dir = (!working_dir.is_empty()).then_some(working_dir);
            }
            "DBusActivatable" => entry.dbus_activatable = parse_bool(value),
            _ => {}
        }
    }

    entry
}

fn parse_bool(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("true")
}

fn unescape_string(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            output.push(character);
            continue;
        }
        match chars.next() {
            Some('s') => output.push(' '),
            Some('n') => output.push('\n'),
            Some('t') => output.push('\t'),
            Some('r') => output.push('\r'),
            Some('\\') => output.push('\\'),
            Some(';') => output.push(';'),
            Some(other) => {
                output.push('\\');
                output.push(other);
            }
            None => output.push('\\'),
        }
    }
    output
}

fn parse_list(value: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut current = String::new();
    let mut chars = value.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\\' {
            match chars.peek().copied() {
                Some(';') => {
                    chars.next();
                    current.push('\\');
                    current.push(';');
                }
                Some('\\') => {
                    chars.next();
                    current.push('\\');
                    current.push('\\');
                }
                _ => current.push('\\'),
            }
        } else if character == ';' {
            push_list_item(&mut items, &current);
            current.clear();
        } else {
            current.push(character);
        }
    }
    push_list_item(&mut items, &current);
    items
}

fn push_list_item(items: &mut Vec<String>, raw: &str) {
    let item = unescape_string(raw);
    let item = item.trim();
    if !item.is_empty() {
        items.push(item.to_string());
    }
}

fn desktop_app_from_entry(
    id: String,
    path: PathBuf,
    entry: &DesktopEntry,
    current_desktop: Option<&str>,
) -> Option<DesktopApp> {
    if entry.entry_type.as_deref() != Some("Application") {
        return None;
    }
    if entry.no_display || entry.hidden {
        return None;
    }
    let name = entry.name.as_deref()?.trim();
    if name.is_empty() {
        return None;
    }
    if !desktop_is_visible(entry, current_desktop) {
        return None;
    }
    if let Some(try_exec) = entry.try_exec.as_deref() {
        if !executable_available(try_exec) {
            return None;
        }
    }
    let comment = entry
        .comment
        .as_deref()
        .map(str::trim)
        .filter(|comment| !comment.is_empty())
        .map(ToOwned::to_owned);
    let keywords = entry
        .keywords
        .iter()
        .map(|keyword| keyword.trim())
        .filter(|keyword| !keyword.is_empty())
        .map(ToOwned::to_owned)
        .collect();
    Some(DesktopApp {
        id,
        name: name.to_string(),
        comment,
        keywords,
        path,
    })
}

fn desktop_is_visible(entry: &DesktopEntry, current_desktop: Option<&str>) -> bool {
    let current: Vec<String> = current_desktop
        .map(|value| {
            value
                .split(':')
                .map(|desktop| desktop.trim().to_lowercase())
                .filter(|desktop| !desktop.is_empty())
                .collect()
        })
        .unwrap_or_default();

    if !entry.only_show_in.is_empty() {
        let matches = entry.only_show_in.iter().any(|desktop| {
            let desktop = desktop.trim().to_lowercase();
            current.iter().any(|current| current == &desktop)
        });
        if !matches {
            return false;
        }
    }
    if !entry.not_show_in.is_empty() {
        let matches = entry.not_show_in.iter().any(|desktop| {
            let desktop = desktop.trim().to_lowercase();
            current.iter().any(|current| current == &desktop)
        });
        if matches {
            return false;
        }
    }
    true
}

fn executable_available(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    if name.contains('/') {
        return is_executable_file(Path::new(name));
    }
    find_in_path(name).is_some()
}

fn find_in_path(program: &str) -> Option<PathBuf> {
    if program.is_empty() {
        return None;
    }
    if program.contains('/') {
        let path = Path::new(program);
        return is_executable_file(path).then(|| path.to_path_buf());
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let candidate = dir.join(program);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn is_executable_file(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(metadata) => metadata.is_file() && (metadata.permissions().mode() & 0o111 != 0),
        Err(_) => false,
    }
}

fn build_exec_args(
    exec_raw: &str,
    name: &str,
    icon: Option<&str>,
    desktop_path: &Path,
) -> Result<Vec<String>, String> {
    let unescaped = unescape_string(exec_raw);
    let tokens = tokenize_exec(&unescaped)?;
    let icon = icon.map(str::trim).filter(|icon| !icon.is_empty());
    let desktop_path = desktop_path.to_string_lossy();
    let mut args = Vec::new();
    for token in tokens {
        expand_exec_token(&token, name, icon, &desktop_path, &mut args);
    }
    if args.is_empty() {
        return Err("Desktop entry has an empty Exec command".to_string());
    }
    Ok(args)
}

fn tokenize_exec(input: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(character) = chars.next() {
        if in_quotes {
            match character {
                '"' => in_quotes = false,
                '\\' => {
                    let Some(next) = chars.next() else {
                        current.push('\\');
                        break;
                    };
                    push_exec_escape(&mut current, next);
                }
                other => {
                    current.push(other);
                }
            }
            continue;
        }
        match character {
            '"' => {
                in_quotes = true;
                in_token = true;
            }
            '\\' => {
                in_token = true;
                let Some(next) = chars.next() else {
                    current.push('\\');
                    break;
                };
                if next.is_whitespace() {
                    current.push(next);
                } else {
                    push_exec_escape(&mut current, next);
                }
            }
            character if character.is_whitespace() => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            other => {
                in_token = true;
                current.push(other);
            }
        }
    }

    if in_quotes {
        return Err("Unterminated double quote in Exec".to_string());
    }
    if in_token {
        tokens.push(current);
    }
    Ok(tokens)
}

fn push_exec_escape(current: &mut String, next: char) {
    match next {
        '"' | '`' | '$' | '\\' => current.push(next),
        other => {
            current.push('\\');
            current.push(other);
        }
    }
}

fn expand_exec_token(
    token: &str,
    name: &str,
    icon: Option<&str>,
    desktop_path: &str,
    out: &mut Vec<String>,
) {
    if token == "%i" {
        if let Some(icon) = icon {
            out.push("--icon".to_string());
            out.push(icon.to_string());
        }
        return;
    }

    let mut expanded = String::new();
    let mut saw_field_code = false;
    let mut chars = token.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '%' {
            expanded.push(character);
            continue;
        }
        let Some(code) = chars.next() else {
            expanded.push('%');
            continue;
        };
        match code {
            '%' => {
                saw_field_code = true;
                expanded.push('%');
            }
            'f' | 'F' | 'u' | 'U' | 'd' | 'D' | 'n' | 'N' | 'v' | 'm' => {
                saw_field_code = true;
            }
            'c' => {
                saw_field_code = true;
                expanded.push_str(name);
            }
            'k' => {
                saw_field_code = true;
                expanded.push_str(desktop_path);
            }
            'i' => {
                saw_field_code = true;
            }
            other => {
                expanded.push('%');
                expanded.push(other);
            }
        }
    }

    if expanded.is_empty() && saw_field_code {
        return;
    }
    out.push(expanded);
}

pub fn launch_desktop_file(path: &Path) -> Result<(), String> {
    let entry = parse_desktop_file(path)?;
    let working_dir = entry
        .working_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from);

    let exec = entry
        .exec
        .as_deref()
        .map(str::trim)
        .filter(|exec| !exec.is_empty());
    match exec {
        Some(exec_raw) => {
            let name = entry.name.as_deref().unwrap_or("");
            let mut argv = build_exec_args(exec_raw, name, entry.icon.as_deref(), path)?;
            if entry.terminal {
                argv = wrap_in_terminal(argv)?;
            }
            match spawn_detached(&argv, working_dir.as_deref()) {
                Ok(()) => Ok(()),
                Err(spawn_error) => {
                    if let Some(launch) = gtk_launch_command(path) {
                        match spawn_detached(&launch, working_dir.as_deref()) {
                            Ok(()) => Ok(()),
                            Err(fallback_error) => Err(format!(
                                "{spawn_error}; gtk-launch fallback failed: {fallback_error}"
                            )),
                        }
                    } else {
                        Err(spawn_error)
                    }
                }
            }
        }
        None => {
            if entry.dbus_activatable {
                let launch = gtk_launch_command(path).ok_or_else(|| {
                    format!(
                        "Desktop entry {} has no Exec command and gtk-launch was not found in PATH",
                        path.display()
                    )
                })?;
                spawn_detached(&launch, working_dir.as_deref())
            } else {
                Err(format!(
                    "Desktop entry {} has no Exec command and is not DBusActivatable",
                    path.display()
                ))
            }
        }
    }
}

fn gtk_launch_command(path: &Path) -> Option<Vec<String>> {
    let gtk_launch = find_in_path("gtk-launch")?;
    let id = gtk_launch_id_for_path(path)?;
    Some(vec![gtk_launch.to_string_lossy().into_owned(), id])
}

fn wrap_in_terminal(argv: Vec<String>) -> Result<Vec<String>, String> {
    if let Some(terminal) = env::var_os("TERMINAL") {
        let terminal = terminal.to_string_lossy();
        let parts: Vec<String> = terminal.split_whitespace().map(ToOwned::to_owned).collect();
        if !parts.is_empty() {
            return Ok(terminal_command(parts, argv));
        }
    }
    for candidate in TERMINAL_CANDIDATES {
        if let Some(path) = find_in_path(candidate) {
            let parts = vec![path.to_string_lossy().into_owned()];
            return Ok(terminal_command(parts, argv));
        }
    }
    Err("Terminal=true, but no terminal emulator was found; set $TERMINAL".to_string())
}

fn terminal_command(mut command: Vec<String>, argv: Vec<String>) -> Vec<String> {
    let executable = command.first().map(String::as_str).unwrap_or("");
    let base = Path::new(executable)
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or(executable)
        .to_ascii_lowercase();
    match base.as_str() {
        "gnome-terminal" | "kgx" | "ptyxis" | "kitty" => command.push("--".to_string()),
        "wezterm" => {
            command.push("start".to_string());
            command.push("--".to_string());
        }
        _ => command.push("-e".to_string()),
    }
    command.extend(argv);
    command
}

fn spawn_detached(argv: &[String], working_dir: Option<&Path>) -> Result<(), String> {
    let Some((program, args)) = argv.split_first() else {
        return Err("Cannot launch an empty command".to_string());
    };
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = working_dir {
        if !dir.as_os_str().is_empty() && dir.is_dir() {
            command.current_dir(dir);
        }
    }
    command.process_group(0);
    let mut child = command
        .spawn()
        .map_err(|error| format!("Failed to launch '{program}': {error}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desktop_entry_and_ignores_localized_and_other_groups() {
        let content = r#"
[Desktop Entry]
Type=Application
Name=My App
Name[de]=Meine App
GenericName=Editor
GenericName[de]=Bearbeiter
Comment=A\scomment
Comment[fr]=Un commentaire
Exec=myapp %U
Icon=my-app
Keywords=editor; text ;MyApp;;
Keywords[de]=Bearbeiter;Text;
Terminal=false
NoDisplay=false
Hidden=false
OnlyShowIn=GNOME;KDE;
NotShowIn=XFCE;
TryExec=myapp
WorkingDir=/tmp
DBusActivatable=true

[Desktop Action New]
Name=Other
Exec=other
"#;
        let entry = parse_desktop_entry(content);
        assert_eq!(entry.entry_type.as_deref(), Some("Application"));
        assert_eq!(entry.name.as_deref(), Some("My App"));
        assert_eq!(entry.generic_name.as_deref(), Some("Editor"));
        assert_eq!(entry.comment.as_deref(), Some("A comment"));
        assert_eq!(entry.exec.as_deref(), Some("myapp %U"));
        assert_eq!(entry.icon.as_deref(), Some("my-app"));
        assert_eq!(entry.keywords, vec!["editor", "text", "MyApp"]);
        assert!(!entry.terminal);
        assert!(!entry.no_display);
        assert!(!entry.hidden);
        assert_eq!(entry.only_show_in, vec!["GNOME", "KDE"]);
        assert_eq!(entry.not_show_in, vec!["XFCE"]);
        assert_eq!(entry.try_exec.as_deref(), Some("myapp"));
        assert_eq!(entry.working_dir.as_deref(), Some("/tmp"));
        assert!(entry.dbus_activatable);
    }

    #[test]
    fn escapes_list_items_and_string_values() {
        let entry = parse_desktop_entry(
            "[Desktop Entry]\nType=Application\nName=Line\\sOne\nKeywords=one\\;two;three;\n",
        );
        assert_eq!(entry.name.as_deref(), Some("Line One"));
        assert_eq!(entry.keywords, vec!["one;two", "three"]);
    }

    #[test]
    fn filters_hidden_nodisplay_type_empty_name_and_tryexec() {
        let current = Some("GNOME");
        let app_from = |content: &str| {
            let entry = parse_desktop_entry(content);
            desktop_app_from_entry(
                "foo.desktop".to_string(),
                PathBuf::from("/tmp/foo.desktop"),
                &entry,
                current,
            )
        };

        assert!(app_from("[Desktop Entry]\nType=Application\nName=Good\n").is_some());
        assert!(app_from("[Desktop Entry]\nType=Application\nName=No\nNoDisplay=true\n").is_none());
        assert!(app_from("[Desktop Entry]\nType=Application\nName=H\nHidden=true\n").is_none());
        assert!(app_from("[Desktop Entry]\nType=Application\nName=\n").is_none());
        assert!(app_from("[Desktop Entry]\nType=Link\nName=Link\n").is_none());
        assert!(app_from("[Desktop Entry]\nName=MissingType\n").is_none());
        assert!(
            app_from(
                "[Desktop Entry]\nType=Application\nName=Missing\nTryExec=/definitely/not/here/app\n"
            )
            .is_none()
        );
        let app = app_from(
            "[Desktop Entry]\nType=Application\nName=Good\nComment=  Do things  \nKeywords=a;b;\n",
        )
        .unwrap();
        assert_eq!(app.id, "foo.desktop");
        assert_eq!(app.name, "Good");
        assert_eq!(app.comment.as_deref(), Some("Do things"));
        assert_eq!(app.keywords, vec!["a", "b"]);
    }

    #[test]
    fn current_desktop_matching_is_colon_separated_and_case_insensitive() {
        let entry = parse_desktop_entry(
            "[Desktop Entry]\nType=Application\nName=App\nOnlyShowIn=KDE;GNOME;\n",
        );
        assert!(desktop_is_visible(&entry, Some("ubuntu:GNOME")));
        assert!(!desktop_is_visible(&entry, Some("XFCE")));
        assert!(!desktop_is_visible(&entry, None));

        let not_entry =
            parse_desktop_entry("[Desktop Entry]\nType=Application\nName=App\nNotShowIn=gnome;\n");
        assert!(!desktop_is_visible(&not_entry, Some("GNOME")));
        assert!(desktop_is_visible(&not_entry, Some("KDE")));
        assert!(desktop_is_visible(&not_entry, None));
    }

    #[test]
    fn build_exec_args_handles_quoting_and_field_codes() {
        let path = Path::new("/usr/share/applications/my-app.desktop");
        let args = build_exec_args(
            r#""/opt/My App/bin" --name="say \"hi\"" --title=%c %U %i"#,
            "My App",
            Some("my-icon"),
            path,
        )
        .unwrap();
        assert_eq!(
            args,
            vec![
                "/opt/My App/bin".to_string(),
                "--name=say \"hi\"".to_string(),
                "--title=My App".to_string(),
                "--icon".to_string(),
                "my-icon".to_string(),
            ]
        );
    }

    #[test]
    fn build_exec_args_drops_or_embeds_field_codes_and_unquotes() {
        let path = Path::new("/usr/share/applications/my-app.desktop");
        let args = build_exec_args(
            "myapp %f --file=%f \"%u\" \"%c\" %k --value=%v 100%% %d %D %n %N %m",
            "My App",
            None,
            path,
        )
        .unwrap();
        assert_eq!(
            args,
            vec![
                "myapp".to_string(),
                "--file=".to_string(),
                "My App".to_string(),
                "/usr/share/applications/my-app.desktop".to_string(),
                "--value=".to_string(),
                "100%".to_string(),
            ]
        );

        let args = build_exec_args("app %%f \"%i\"", "Name", Some("icon"), path).unwrap();
        assert_eq!(
            args,
            vec![
                "app".to_string(),
                "%f".to_string(),
                "--icon".to_string(),
                "icon".to_string(),
            ]
        );
    }

    #[test]
    fn desktop_file_id_and_launch_id_are_derived_from_relative_path() {
        let root = Path::new("/usr/share/applications");
        let path = root.join("kde4").join("dolphin.desktop");
        assert_eq!(
            desktop_file_id(root, &path).as_deref(),
            Some("kde4-dolphin.desktop")
        );
        assert_eq!(
            relative_desktop_id(Path::new("simple.desktop")).as_deref(),
            Some("simple.desktop")
        );
        assert_eq!(
            relative_id_without_desktop_suffix(Path::new("kde4/dolphin.desktop")).as_deref(),
            Some("kde4-dolphin")
        );
        assert_eq!(
            relative_id_without_desktop_suffix(Path::new("firefox.desktop")).as_deref(),
            Some("firefox")
        );
    }

    #[test]
    fn scan_respects_precedence_depth_hidden_files_and_name_dedup() {
        let base = std::env::temp_dir().join(format!(
            "mestlauch-desktop-scan-test-{}",
            std::process::id()
        ));
        let user = base.join("user");
        let system = base.join("system");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(user.join("sub")).unwrap();
        fs::create_dir_all(&system).unwrap();

        fs::write(
            user.join("foo.desktop"),
            "[Desktop Entry]\nType=Application\nName=User Foo\nComment=From user\nKeywords=one;two;\n",
        )
        .unwrap();
        fs::write(
            system.join("foo.desktop"),
            "[Desktop Entry]\nType=Application\nName=System Foo\n",
        )
        .unwrap();
        fs::write(
            system.join("bar.desktop"),
            "[Desktop Entry]\nType=Application\nName=user foo\n",
        )
        .unwrap();
        fs::write(
            system.join("alpha.desktop"),
            "[Desktop Entry]\nType=Application\nName=alpha\n",
        )
        .unwrap();
        fs::write(
            system.join("nodisplay.desktop"),
            "[Desktop Entry]\nType=Application\nName=NoDisplay\nNoDisplay=true\n",
        )
        .unwrap();
        fs::write(
            user.join("sub").join("nested.desktop"),
            "[Desktop Entry]\nType=Application\nName=Nested\n",
        )
        .unwrap();
        fs::write(
            user.join(".hidden.desktop"),
            "[Desktop Entry]\nType=Application\nName=Hidden\n",
        )
        .unwrap();
        fs::write(
            user.join("backup.desktop~"),
            "[Desktop Entry]\nType=Application\nName=Backup\n",
        )
        .unwrap();
        fs::write(
            user.join("real.bak.desktop"),
            "[Desktop Entry]\nType=Application\nName=Backup2\n",
        )
        .unwrap();
        fs::write(
            system.join("icon.desktop"),
            "[Desktop Entry]\nType=Application\nName=Icon App\nIcon=my-icon\nIcon[de]=de-icon\n",
        )
        .unwrap();

        let apps = scan_desktop_apps_in(&[user.clone(), system.clone()], None);
        let names: Vec<&str> = apps.iter().map(|app| app.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "Icon App", "Nested", "User Foo"]);

        let foo = apps.iter().find(|app| app.name == "User Foo").unwrap();
        assert_eq!(foo.id, "foo.desktop");
        assert_eq!(foo.comment.as_deref(), Some("From user"));
        assert_eq!(foo.keywords, vec!["one", "two"]);
        assert_eq!(foo.path, user.join("foo.desktop"));

        let nested = apps.iter().find(|app| app.name == "Nested").unwrap();
        assert_eq!(nested.id, "sub-nested.desktop");

        let icon_path = system.join("icon.desktop");
        assert_eq!(read_icon_value(&icon_path).as_deref(), Some("my-icon"));

        let _ = fs::remove_dir_all(&base);
    }
}
