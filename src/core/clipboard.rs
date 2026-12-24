use serde::{Deserialize, Serialize};

use crate::core::fuzzy::match_query;
use crate::core::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardKind {
    Text,
    Link,
    Email,
    Color,
    Image,
    Files,
}

impl ClipboardKind {
    pub fn label(self) -> &'static str {
        match self {
            ClipboardKind::Text => "Text",
            ClipboardKind::Link => "Link",
            ClipboardKind::Email => "Email",
            ClipboardKind::Color => "Color",
            ClipboardKind::Image => "Image",
            ClipboardKind::Files => "Files",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            ClipboardKind::Text => Icon::Type,
            ClipboardKind::Link => Icon::Link,
            ClipboardKind::Email => Icon::Mail,
            ClipboardKind::Color => Icon::Palette,
            ClipboardKind::Image => Icon::Image,
            ClipboardKind::Files => Icon::Files,
        }
    }

    pub fn is_textual(self) -> bool {
        matches!(
            self,
            ClipboardKind::Text | ClipboardKind::Link | ClipboardKind::Email | ClipboardKind::Color
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardFilter {
    All,
    Text,
    Links,
    Emails,
    Images,
    Files,
    Colors,
}

impl ClipboardFilter {
    pub const ALL: [ClipboardFilter; 7] = [
        ClipboardFilter::All,
        ClipboardFilter::Text,
        ClipboardFilter::Links,
        ClipboardFilter::Emails,
        ClipboardFilter::Images,
        ClipboardFilter::Files,
        ClipboardFilter::Colors,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ClipboardFilter::All => "All",
            ClipboardFilter::Text => "Text",
            ClipboardFilter::Links => "Links",
            ClipboardFilter::Emails => "Emails",
            ClipboardFilter::Images => "Images",
            ClipboardFilter::Files => "Files",
            ClipboardFilter::Colors => "Colors",
        }
    }

    pub fn matches(self, kind: ClipboardKind) -> bool {
        match self {
            ClipboardFilter::All => true,
            ClipboardFilter::Text => kind == ClipboardKind::Text,
            ClipboardFilter::Links => kind == ClipboardKind::Link,
            ClipboardFilter::Emails => kind == ClipboardKind::Email,
            ClipboardFilter::Images => kind == ClipboardKind::Image,
            ClipboardFilter::Files => kind == ClipboardKind::Files,
            ClipboardFilter::Colors => kind == ClipboardKind::Color,
        }
    }

    pub fn next(self) -> Self {
        let index = Self::ALL
            .iter()
            .position(|filter| *filter == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Debug)]
pub enum ClipboardPayload {
    Text {
        text: String,
        html: Option<String>,
        rtf: Option<String>,
    },
    Image {
        png: Vec<u8>,
        width: u32,
        height: u32,
        fingerprint: String,
    },
    Files(Vec<String>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub id: String,
    pub kind: ClipboardKind,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub html: Option<String>,
    #[serde(default)]
    pub rtf: Option<String>,
    #[serde(default)]
    pub image_file: Option<String>,
    #[serde(default)]
    pub thumb_file: Option<String>,
    #[serde(default)]
    pub image_width: u32,
    #[serde(default)]
    pub image_height: u32,
    #[serde(default)]
    pub image_bytes: u64,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub source_app: Option<String>,
    pub captured_at: f64,
    #[serde(default)]
    pub first_copied_at: f64,
    #[serde(default = "default_copy_count")]
    pub copy_count: u32,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub custom_name: Option<String>,
    #[serde(default)]
    pub fingerprint: String,
}

impl ClipboardItem {
    pub fn kind_label(&self) -> &'static str {
        self.kind.label()
    }

    pub fn icon(&self) -> Icon {
        self.kind.icon()
    }

    pub fn display_title(&self) -> String {
        if let Some(name) = self
            .custom_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        {
            return name.to_string();
        }
        match self.kind {
            ClipboardKind::Image => {
                if self.image_width > 0 && self.image_height > 0 {
                    format!("Image ({}×{})", self.image_width, self.image_height)
                } else {
                    "Image".to_string()
                }
            }
            ClipboardKind::Files => {
                if self.files.len() == 1 {
                    file_name(&self.files[0])
                } else if self.files.len() > 1 {
                    format!("{} files", self.files.len())
                } else {
                    "Files".to_string()
                }
            }
            _ => self
                .text
                .as_deref()
                .map(|text| single_line_preview(text, 96))
                .filter(|preview| !preview.is_empty())
                .unwrap_or_else(|| self.kind.label().to_string()),
        }
    }

    pub fn preview_text(&self) -> String {
        match self.kind {
            ClipboardKind::Image => {
                let mut parts = vec![format!("{}×{}", self.image_width, self.image_height)];
                if self.image_bytes > 0 {
                    parts.push(format_bytes(self.image_bytes));
                }
                parts.join(" · ")
            }
            ClipboardKind::Files => {
                if self.files.is_empty() {
                    "No files".to_string()
                } else {
                    self.files
                        .iter()
                        .map(|path| file_name(path))
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            }
            _ => self
                .text
                .as_deref()
                .map(|text| single_line_preview(text, 96))
                .unwrap_or_default(),
        }
    }

    pub fn payload(&self, plain: bool, image_png: Option<Vec<u8>>) -> Option<ClipboardPayload> {
        match self.kind {
            ClipboardKind::Image => {
                let png = image_png?;
                Some(ClipboardPayload::Image {
                    png,
                    width: self.image_width,
                    height: self.image_height,
                    fingerprint: self.fingerprint.clone(),
                })
            }
            ClipboardKind::Files => Some(ClipboardPayload::Files(self.files.clone())),
            _ => Some(ClipboardPayload::Text {
                text: self.text.clone().unwrap_or_default(),
                html: if plain { None } else { self.html.clone() },
                rtf: if plain { None } else { self.rtf.clone() },
            }),
        }
    }

    pub fn matches_query(&self, query: &str) -> bool {
        let query = query.trim();
        if query.is_empty() {
            return true;
        }
        if let Some(name) = &self.custom_name {
            if match_query(query, name).is_some() {
                return true;
            }
        }
        if match_query(query, self.kind.label()).is_some() {
            return true;
        }
        if let Some(source) = &self.source_app {
            if match_query(query, source).is_some() {
                return true;
            }
        }
        if let Some(text) = &self.text {
            let prefix: String = text.chars().take(2048).collect();
            if match_query(query, &prefix).is_some() {
                return true;
            }
        }
        for file in &self.files {
            if match_query(query, file).is_some() {
                return true;
            }
        }
        false
    }
}

fn default_copy_count() -> u32 {
    1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTimeParts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

pub fn format_datetime_parts(timestamp: DateTimeParts, now: DateTimeParts) -> String {
    let month_names = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month_name = month_names
        .get(timestamp.month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("Jan");
    let timestamp_days = days_from_civil(timestamp.year, timestamp.month, timestamp.day);
    let now_days = days_from_civil(now.year, now.month, now.day);
    if timestamp_days == now_days {
        format!(
            "Today at {:02}:{:02}:{:02}",
            timestamp.hour, timestamp.minute, timestamp.second
        )
    } else if now_days - timestamp_days == 1 {
        format!(
            "Yesterday at {:02}:{:02}:{:02}",
            timestamp.hour, timestamp.minute, timestamp.second
        )
    } else if timestamp.year == now.year {
        format!(
            "{month_name} {} at {:02}:{:02}",
            timestamp.day, timestamp.hour, timestamp.minute
        )
    } else {
        format!(
            "{month_name} {}, {} at {:02}:{:02}",
            timestamp.day, timestamp.year, timestamp.hour, timestamp.minute
        )
    }
}

pub fn utc_datetime_parts(timestamp: f64) -> DateTimeParts {
    let seconds = timestamp.max(0.0).floor() as i64;
    let days = seconds.div_euclid(86_400);
    let time = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    DateTimeParts {
        year,
        month,
        day,
        hour: (time / 3_600) as u32,
        minute: ((time % 3_600) / 60) as u32,
        second: (time % 60) as u32,
    }
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = year as i64 - if month <= 2 { 1 } else { 0 };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let month = month as i64;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    (year as i32, month as u32, day as u32)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ClipboardStore {
    #[serde(default)]
    pub items: Vec<ClipboardItem>,
}

impl ClipboardStore {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn pinned_count(&self) -> usize {
        self.items.iter().filter(|item| item.pinned).count()
    }

    pub fn get(&self, id: &str) -> Option<&ClipboardItem> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut ClipboardItem> {
        self.items.iter_mut().find(|item| item.id == id)
    }

    pub fn find_by_fingerprint(&self, fingerprint: &str) -> Option<&ClipboardItem> {
        self.items
            .iter()
            .find(|item| item.fingerprint == fingerprint)
    }

    pub fn remove(&mut self, id: &str) -> Option<ClipboardItem> {
        let index = self.items.iter().position(|item| item.id == id)?;
        Some(self.items.remove(index))
    }

    pub fn toggle_pin(&mut self, id: &str) -> Option<bool> {
        let item = self.get_mut(id)?;
        item.pinned = !item.pinned;
        Some(item.pinned)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> bool {
        let Some(item) = self.get_mut(id) else {
            return false;
        };
        let name = name.trim();
        item.custom_name = if name.is_empty() {
            None
        } else {
            Some(name.to_string())
        };
        true
    }

    pub fn clear(&mut self) -> Vec<ClipboardItem> {
        std::mem::take(&mut self.items)
    }

    pub fn delete_older_than(&mut self, cutoff: f64) -> Vec<ClipboardItem> {
        let mut removed = Vec::new();
        let mut kept = Vec::with_capacity(self.items.len());
        for item in self.items.drain(..) {
            if !item.pinned && item.captured_at < cutoff {
                removed.push(item);
            } else {
                kept.push(item);
            }
        }
        self.items = kept;
        removed
    }

    pub fn prune(&mut self, max_items: usize, retention_days: u32, now: f64) -> Vec<ClipboardItem> {
        let mut removed = Vec::new();
        if retention_days > 0 {
            let cutoff = now - retention_days as f64 * 86_400.0;
            removed.extend(self.delete_older_than(cutoff));
        }
        let max_items = max_items.max(1);
        while self.items.len() > max_items {
            let Some(index) = self
                .items
                .iter()
                .enumerate()
                .filter(|(_, item)| !item.pinned)
                .min_by(|(_, a), (_, b)| {
                    a.captured_at
                        .partial_cmp(&b.captured_at)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(index, _)| index)
            else {
                break;
            };
            removed.push(self.items.remove(index));
        }
        removed
    }

    pub fn sorted(&self) -> Vec<&ClipboardItem> {
        let mut items: Vec<&ClipboardItem> = self.items.iter().collect();
        items.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| {
                    b.captured_at
                        .partial_cmp(&a.captured_at)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.id.cmp(&b.id))
        });
        items
    }

    pub fn filtered(&self, query: &str, filter: ClipboardFilter) -> Vec<ClipboardItem> {
        self.sorted()
            .into_iter()
            .filter(|item| filter.matches(item.kind) && item.matches_query(query))
            .cloned()
            .collect()
    }
}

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

pub fn color_rgb_label(rgb: u32) -> String {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    format!("rgb({r}, {g}, {b})")
}

pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn fingerprint_text(text: &str) -> String {
    format!("text:{:016x}", fnv1a(text.as_bytes()))
}

pub fn fingerprint_files(files: &[String]) -> String {
    format!("files:{:016x}", fnv1a(files.join("\n").as_bytes()))
}

pub fn fingerprint_image(width: u32, height: u32, rgba: &[u8]) -> String {
    let mut bytes = Vec::with_capacity(8 + rgba.len());
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(rgba);
    format!("image:{:016x}", fnv1a(&bytes))
}

pub fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| path.to_string())
}

pub fn single_line_preview(text: &str, max_chars: usize) -> String {
    let prefix: String = text.chars().take(max_chars.saturating_mul(8).max(256)).collect();
    let collapsed = prefix.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate_chars(&collapsed, max_chars)
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let mut truncated: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    truncated.push('…');
    truncated
}

pub fn format_relative_time(captured_at: f64, now: f64) -> String {
    let diff = (now - captured_at).max(0.0);
    if diff < 60.0 {
        "just now".to_string()
    } else if diff < 3_600.0 {
        format!("{}m ago", (diff / 60.0) as u64)
    } else if diff < 86_400.0 {
        format!("{}h ago", (diff / 3_600.0) as u64)
    } else if diff < 7.0 * 86_400.0 {
        format!("{}d ago", (diff / 86_400.0) as u64)
    } else if diff < 365.0 * 86_400.0 {
        format!("{}w ago", (diff / (7.0 * 86_400.0)) as u64)
    } else {
        format!("{}y ago", (diff / (365.0 * 86_400.0)) as u64)
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = bytes as f64;
    if value >= GB {
        format!("{:.1} GB", value / GB)
    } else if value >= MB {
        format!("{:.1} MB", value / MB)
    } else if value >= KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn fit_dimensions(width: u32, height: u32, max_width: f32, max_height: f32) -> (f32, f32) {
    if width == 0 || height == 0 {
        return (0.0, 0.0);
    }
    let width = width as f32;
    let height = height as f32;
    let scale = (max_width / width)
        .min(max_height / height)
        .min(1.0)
        .max(0.01);
    (width * scale, height * scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_item(id: &str, text: &str, captured_at: f64) -> ClipboardItem {
        ClipboardItem {
            id: id.to_string(),
            kind: classify_text(text),
            text: Some(text.to_string()),
            html: None,
            rtf: None,
            image_file: None,
            thumb_file: None,
            image_width: 0,
            image_height: 0,
            image_bytes: 0,
            files: Vec::new(),
            source_app: None,
            captured_at,
            first_copied_at: captured_at,
            copy_count: 1,
            pinned: false,
            custom_name: None,
            fingerprint: fingerprint_text(text),
        }
    }

    #[test]
    fn classifies_clipboard_text() {
        assert_eq!(classify_text("hello world"), ClipboardKind::Text);
        assert_eq!(classify_text("https://example.com/a?b=1"), ClipboardKind::Link);
        assert_eq!(classify_text("example.com"), ClipboardKind::Link);
        assert_eq!(classify_text("raul@example.com"), ClipboardKind::Email);
        assert_eq!(classify_text("#FF5733"), ClipboardKind::Color);
        assert_eq!(classify_text("rgb(255, 87, 51)"), ClipboardKind::Color);
        assert_eq!(classify_text("2.5"), ClipboardKind::Text);
    }

    #[test]
    fn parses_colors() {
        assert_eq!(parse_color("#fff"), Some(0xFFFFFF));
        assert_eq!(parse_color("#FF5733"), Some(0xFF5733));
        assert_eq!(parse_color("#FF573380"), Some(0xFF5733));
        assert_eq!(parse_color("rgb(255, 87, 51)"), Some(0xFF5733));
        assert_eq!(parse_color("rgba(255, 87, 51, 0.5)"), Some(0xFF5733));
        assert_eq!(parse_color("not a color"), None);
        assert_eq!(color_hex(0xFF5733), "#FF5733");
        assert_eq!(color_rgb_label(0xFF5733), "rgb(255, 87, 51)");
    }

    #[test]
    fn pinned_items_sort_first() {
        let mut store = ClipboardStore::default();
        store.items.push(text_item("a", "first", 10.0));
        store.items.push(text_item("b", "second", 20.0));
        store.items.push(text_item("c", "third", 30.0));
        assert_eq!(store.sorted()[0].id, "c");
        assert_eq!(store.toggle_pin("a"), Some(true));
        assert_eq!(store.sorted()[0].id, "a");
        assert_eq!(store.sorted()[1].id, "c");
    }

    #[test]
    fn filters_by_kind_and_query() {
        let mut store = ClipboardStore::default();
        store.items.push(text_item("a", "hello world", 10.0));
        store.items.push(text_item("b", "https://example.com", 20.0));
        store.items.push(text_item("c", "#FF5733", 30.0));
        assert_eq!(store.filtered("", ClipboardFilter::All).len(), 3);
        assert_eq!(store.filtered("", ClipboardFilter::Links)[0].id, "b");
        assert_eq!(store.filtered("", ClipboardFilter::Colors)[0].id, "c");
        assert_eq!(store.filtered("hello", ClipboardFilter::All)[0].id, "a");
        assert!(store.filtered("hello", ClipboardFilter::Links).is_empty());
    }

    #[test]
    fn prune_respects_pins_and_limits() {
        let mut store = ClipboardStore::default();
        store.items.push(text_item("a", "one", 10.0));
        store.items.push(text_item("b", "two", 20.0));
        store.items.push(text_item("c", "three", 30.0));
        store.toggle_pin("a");
        let removed = store.prune(2, 0, 100.0);
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].id, "b");
        assert_eq!(store.len(), 2);
        assert!(store.get("a").is_some());
    }

    #[test]
    fn prune_respects_retention() {
        let mut store = ClipboardStore::default();
        store.items.push(text_item("old", "old", 0.0));
        store.items.push(text_item("new", "new", 100_000.0));
        let removed = store.prune(10, 1, 100_000.0);
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].id, "old");
    }

    #[test]
    fn formats_relative_time_and_bytes() {
        assert_eq!(format_relative_time(100.0, 110.0), "just now");
        assert_eq!(format_relative_time(100.0, 100.0 + 120.0), "2m ago");
        assert_eq!(format_relative_time(100.0, 100.0 + 7_200.0), "2h ago");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
    }

    #[test]
    fn fits_dimensions_inside_bounds() {
        assert_eq!(fit_dimensions(100, 50, 200.0, 200.0), (100.0, 50.0));
        assert_eq!(fit_dimensions(400, 200, 200.0, 200.0), (200.0, 100.0));
        assert_eq!(fit_dimensions(0, 100, 200.0, 200.0), (0.0, 0.0));
    }

    #[test]
    fn formats_datetime_parts() {
        let now = DateTimeParts {
            year: 2026,
            month: 12,
            day: 24,
            hour: 12,
            minute: 30,
            second: 0,
        };
        let today = DateTimeParts {
            year: 2026,
            month: 12,
            day: 24,
            hour: 12,
            minute: 7,
            second: 15,
        };
        assert_eq!(format_datetime_parts(today, now), "Today at 12:07:15");
        let yesterday = DateTimeParts {
            year: 2026,
            month: 12,
            day: 23,
            hour: 9,
            minute: 5,
            second: 3,
        };
        assert_eq!(
            format_datetime_parts(yesterday, now),
            "Yesterday at 09:05:03"
        );
        let earlier = DateTimeParts {
            year: 2026,
            month: 11,
            day: 2,
            hour: 8,
            minute: 4,
            second: 0,
        };
        assert_eq!(format_datetime_parts(earlier, now), "Nov 2 at 08:04");
        let previous_year = DateTimeParts {
            year: 2025,
            month: 1,
            day: 5,
            hour: 8,
            minute: 4,
            second: 0,
        };
        assert_eq!(
            format_datetime_parts(previous_year, now),
            "Jan 5, 2025 at 08:04"
        );
    }

    #[test]
    fn converts_epoch_to_utc_parts() {
        let parts = utc_datetime_parts(0.0);
        assert_eq!(
            parts,
            DateTimeParts {
                year: 1970,
                month: 1,
                day: 1,
                hour: 0,
                minute: 0,
                second: 0,
            }
        );
        let parts = utc_datetime_parts(1_798_130_504.0);
        assert_eq!(parts.year, 2026);
        assert_eq!(parts.month, 12);
        assert_eq!(parts.day, 24);
    }
}
