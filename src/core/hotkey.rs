use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HotkeyModifiers {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub win: bool,
}

impl HotkeyModifiers {
    pub fn any(self) -> bool {
        self.ctrl || self.alt || self.shift || self.win
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Hotkey {
    pub modifiers: HotkeyModifiers,
    pub key: String,
}

impl Hotkey {
    pub fn new(modifiers: HotkeyModifiers, key: impl AsRef<str>) -> Option<Self> {
        let key = normalize_key(key.as_ref())?;
        Some(Self { modifiers, key })
    }

    pub fn parse(input: &str) -> Option<Self> {
        let parts: Vec<&str> = input.split('+').map(str::trim).collect();
        if parts.is_empty() || parts.iter().any(|part| part.is_empty()) {
            return None;
        }
        let key = normalize_key(parts.last()?)?;
        let mut modifiers = HotkeyModifiers::default();
        for part in &parts[..parts.len() - 1] {
            match part.to_lowercase().as_str() {
                "ctrl" | "control" => modifiers.ctrl = true,
                "alt" | "option" => modifiers.alt = true,
                "shift" => modifiers.shift = true,
                "win" | "super" | "cmd" | "meta" => modifiers.win = true,
                _ => return None,
            }
        }
        Some(Self { modifiers, key })
    }

    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.modifiers.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers.alt {
            parts.push("Alt".to_string());
        }
        if self.modifiers.shift {
            parts.push("Shift".to_string());
        }
        if self.modifiers.win {
            parts.push(if cfg!(windows) {
                "Win".to_string()
            } else {
                "Super".to_string()
            });
        }
        parts.push(self.key.clone());
        parts.join("+")
    }

    pub fn is_valid_global(&self) -> bool {
        if self.key.is_empty() || is_modifier_key(&self.key) {
            return false;
        }
        self.modifiers.any() || is_function_key(&self.key)
    }
}

pub fn is_modifier_key(key: &str) -> bool {
    matches!(
        key.to_lowercase().as_str(),
        "ctrl" | "control" | "alt" | "option" | "shift" | "win" | "super" | "cmd" | "meta" | "fn" | "function"
    )
}

fn is_function_key(key: &str) -> bool {
    let lower = key.to_lowercase();
    lower
        .strip_prefix('f')
        .and_then(|number| number.parse::<u8>().ok())
        .map(|number| (1..=24).contains(&number))
        .unwrap_or(false)
}

pub fn normalize_key(raw: &str) -> Option<String> {
    let lower = raw.trim().to_lowercase();
    if lower.is_empty() {
        return None;
    }
    let named = match lower.as_str() {
        "space" | "spacebar" => Some("Space"),
        "enter" | "return" => Some("Enter"),
        "tab" => Some("Tab"),
        "escape" | "esc" => Some("Escape"),
        "backspace" => Some("Backspace"),
        "delete" | "del" => Some("Delete"),
        "insert" | "ins" => Some("Insert"),
        "home" => Some("Home"),
        "end" => Some("End"),
        "pageup" | "page_up" | "pgup" => Some("PageUp"),
        "pagedown" | "page_down" | "pgdn" => Some("PageDown"),
        "up" | "arrowup" => Some("Up"),
        "down" | "arrowdown" => Some("Down"),
        "left" | "arrowleft" => Some("Left"),
        "right" | "arrowright" => Some("Right"),
        _ => None,
    };
    if let Some(named) = named {
        return Some(named.to_string());
    }
    if lower.chars().count() == 1 {
        let ch = lower.chars().next()?;
        if ch.is_ascii_alphanumeric() {
            return Some(ch.to_ascii_uppercase().to_string());
        }
        if ".,;=-[]/\\`'".contains(ch) {
            return Some(ch.to_string());
        }
        return None;
    }
    if is_function_key(&lower) {
        return Some(lower.to_uppercase());
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HotkeyTarget {
    ToggleLauncher,
    RunCommand(String),
    OpenEntry(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotkeyBinding {
    pub hotkey: Hotkey,
    pub target: HotkeyTarget,
}

pub fn find_conflict<'a>(
    bindings: &'a [HotkeyBinding],
    hotkey: &Hotkey,
    target: &HotkeyTarget,
) -> Option<&'a HotkeyBinding> {
    bindings
        .iter()
        .find(|binding| &binding.hotkey == hotkey && &binding.target != target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats() {
        let hotkey = Hotkey::parse("alt+space").unwrap();
        assert_eq!(hotkey.display(), "Alt+Space");
        assert_eq!(Hotkey::parse("ctrl+shift+k").unwrap().display(), "Ctrl+Shift+K");
        assert_eq!(Hotkey::parse("ctrl+alt+f5").unwrap().display(), "Ctrl+Alt+F5");
        assert!(Hotkey::parse("ctrl+").is_none());
        assert!(Hotkey::parse("ctrl+shift").is_none());
    }

    #[test]
    fn detects_conflicts() {
        let bindings = vec![HotkeyBinding {
            hotkey: Hotkey::parse("alt+space").unwrap(),
            target: HotkeyTarget::ToggleLauncher,
        }];
        let hotkey = Hotkey::parse("alt+space").unwrap();
        assert!(find_conflict(&bindings, &hotkey, &HotkeyTarget::RunCommand("x".into())).is_some());
        assert!(find_conflict(&bindings, &hotkey, &HotkeyTarget::ToggleLauncher).is_none());
    }
}
