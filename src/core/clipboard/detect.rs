// Heuristics that classify clipboard text and parse color formats.

use super::model::ClipboardKind;

pub fn classify_text(text: &str) -> ClipboardKind {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return ClipboardKind::Text;
    }
    if is_email(trimmed) {
        return ClipboardKind::Email;
    }
    if is_link(trimmed) {
        return ClipboardKind::Link;
    }
    if parse_color(trimmed).is_some() {
        return ClipboardKind::Color;
    }
    ClipboardKind::Text
}

pub fn is_email(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return false;
    }
    let mut parts = text.split('@');
    let Some(local) = parts.next() else {
        return false;
    };
    let Some(domain) = parts.next() else {
        return false;
    };
    if parts.next().is_some() || local.is_empty() || domain.is_empty() {
        return false;
    }
    if !local
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ".!#$%&'*+/=?^_`{|}~-".contains(ch))
    {
        return false;
    }
    let Some((host, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    !host.is_empty()
        && tld.len() >= 2
        && tld.chars().all(|ch| ch.is_ascii_alphabetic())
        && domain
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-')
}

pub fn is_link(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return false;
    }
    let lower = text.to_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("ftp://")
        || lower.starts_with("www.")
    {
        return true;
    }
    let host = lower.split('/').next().unwrap_or("");
    let Some((_, tld)) = host.rsplit_once('.') else {
        return false;
    };
    !host.starts_with('.')
        && !host.ends_with('.')
        && tld.len() >= 2
        && tld.chars().all(|ch| ch.is_ascii_alphabetic())
        && host
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
}

pub fn parse_color(text: &str) -> Option<u32> {
    let text = text.trim();
    let lower = text.to_lowercase();
    if let Some(hex) = lower.strip_prefix('#') {
        return parse_hex_digits(hex);
    }
    if let Some(hex) = lower.strip_prefix("0x") {
        return parse_hex_digits(hex);
    }
    for prefix in ["rgba(", "rgb("] {
        if let Some(inner) = lower.strip_prefix(prefix) {
            let inner = inner.strip_suffix(')')?;
            let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
            if parts.len() != 3 && parts.len() != 4 {
                return None;
            }
            let r = parse_channel(parts[0])?;
            let g = parse_channel(parts[1])?;
            let b = parse_channel(parts[2])?;
            if parts.len() == 4 {
                let alpha = parts[3].trim_end_matches('%').parse::<f32>().ok()?;
                if !(0.0..=1.0).contains(&alpha) && !(0.0..=100.0).contains(&alpha) {
                    return None;
                }
            }
            return Some(((r as u32) << 16) | ((g as u32) << 8) | b as u32);
        }
    }
    None
}

fn parse_hex_digits(hex: &str) -> Option<u32> {
    let digits: Vec<char> = hex.chars().collect();
    if !digits.iter().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        3 => {
            let r = digits[0].to_digit(16)? * 17;
            let g = digits[1].to_digit(16)? * 17;
            let b = digits[2].to_digit(16)? * 17;
            Some((r << 16) | (g << 8) | b)
        }
        6 | 8 => {
            let value = u32::from_str_radix(&hex[..6], 16).ok()?;
            Some(value & 0x00FF_FFFF)
        }
        _ => None,
    }
}

fn parse_channel(part: &str) -> Option<u8> {
    let value = if let Some(percent) = part.strip_suffix('%') {
        let percent = percent.parse::<f32>().ok()?;
        if !(0.0..=100.0).contains(&percent) {
            return None;
        }
        (percent / 100.0 * 255.0).round() as u8
    } else {
        let value = part.parse::<f32>().ok()?;
        if !(0.0..=255.0).contains(&value) {
            return None;
        }
        value.round() as u8
    };
    Some(value)
}

pub fn color_hex(rgb: u32) -> String {
    format!("#{:06X}", rgb & 0x00FF_FFFF)
}

#[cfg(test)]
pub fn color_rgb_label(rgb: u32) -> String {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    format!("rgb({r}, {g}, {b})")
}
