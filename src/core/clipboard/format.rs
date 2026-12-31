// Pure formatting, hashing, and date helpers for clipboard entries.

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
    let prefix: String = text
        .chars()
        .take(max_chars.saturating_mul(8).max(256))
        .collect();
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

#[cfg(test)]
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

#[cfg(test)]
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
