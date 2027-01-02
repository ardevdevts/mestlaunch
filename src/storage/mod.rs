use std::fs;
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::core::clipboard::ClipboardStore;
use crate::core::settings::Settings;
use crate::core::CurrencyRates;
use crate::features::calculator::history::CalculatorHistory;
use crate::features::emoji::EmojiHistory;
use crate::features::files::model::{FileIndex, MAX_CACHE_BYTES};
use crate::features::files::recent::RecentFiles;

fn app_data_dir() -> PathBuf {
    if let Some(dir) = crate::runtime::data_dir() {
        return dir.clone();
    }
    crate::runtime::default_profile_dir()
}

pub fn settings_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

pub fn clipboard_path() -> PathBuf {
    app_data_dir().join("clipboard.json")
}

pub fn clipboard_images_dir() -> PathBuf {
    app_data_dir().join("clipboard")
}

pub fn currency_rates_path() -> PathBuf {
    app_data_dir().join("currency_rates.json")
}

pub fn calculator_history_path() -> PathBuf {
    app_data_dir().join("calculator_history.json")
}

pub fn emoji_history_path() -> PathBuf {
    app_data_dir().join("emoji_recent.json")
}

pub fn files_index_path() -> PathBuf {
    app_data_dir().join("files_index.db")
}

fn legacy_files_index_path() -> PathBuf {
    app_data_dir().join("files_index.json")
}

pub fn files_recent_path() -> PathBuf {
    app_data_dir().join("files_recent.json")
}

pub fn load_settings() -> Settings {
    let path = settings_path();
    let mut settings = match fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str(&contents).unwrap_or_else(|error| {
            eprintln!("mestlauch: ignoring invalid settings at {}: {error}", path.display());
            Settings::default()
        }),
        Err(_) => Settings::default(),
    };
    settings.clamp_appearance();
    settings
}

pub fn save_settings(settings: &Settings) -> Result<(), String> {
    write_json_atomic(&settings_path(), settings)
}

pub fn load_clipboard() -> ClipboardStore {
    let path = clipboard_path();
    let store: ClipboardStore = match fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str(&contents).unwrap_or_else(|error| {
            eprintln!("mestlauch: ignoring invalid clipboard history at {}: {error}", path.display());
            ClipboardStore::default()
        }),
        Err(_) => ClipboardStore::default(),
    };
    store
}

pub fn save_clipboard(store: &ClipboardStore) -> Result<(), String> {
    write_json_atomic(&clipboard_path(), store)
}

pub fn load_currency_rates() -> Option<CurrencyRates> {
    let path = currency_rates_path();
    let contents = fs::read_to_string(&path).ok()?;
    serde_json::from_str(&contents).ok()
}

pub fn save_currency_rates(rates: &CurrencyRates) -> Result<(), String> {
    write_json_atomic(&currency_rates_path(), rates)
}

pub fn load_calculator_history() -> CalculatorHistory {
    let path = calculator_history_path();
    match fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str(&contents).unwrap_or_else(|error| {
            eprintln!(
                "mestlauch: ignoring invalid calculator history at {}: {error}",
                path.display()
            );
            CalculatorHistory::default()
        }),
        Err(_) => CalculatorHistory::default(),
    }
}

pub fn save_calculator_history(history: &CalculatorHistory) -> Result<(), String> {
    write_json_atomic(&calculator_history_path(), history)
}

pub fn load_emoji_history() -> EmojiHistory {
    let path = emoji_history_path();
    match fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str(&contents).unwrap_or_else(|error| {
            eprintln!(
                "mestlaunch: ignoring invalid emoji history at {}: {error}",
                path.display()
            );
            EmojiHistory::default()
        }),
        Err(_) => EmojiHistory::default(),
    }
}

pub fn save_emoji_history(history: &EmojiHistory) -> Result<(), String> {
    write_json_atomic(&emoji_history_path(), history)
}

#[allow(dead_code)]
pub fn load_files_index() -> Option<FileIndex> {
    let path = legacy_files_index_path();
    let file = fs::File::open(&path).ok()?;
    if file
        .metadata()
        .map(|metadata| metadata.len() > MAX_CACHE_BYTES)
        .unwrap_or(true)
    {
        eprintln!(
            "mestlauch: ignoring oversized file index cache at {}",
            path.display()
        );
        return None;
    }
    match serde_json::from_reader(BufReader::new(file)) {
        Ok(index) => Some(index),
        Err(error) => {
            eprintln!("mestlauch: ignoring invalid file index cache at {}: {error}", path.display());
            None
        }
    }
}

/// Explicit legacy JSON cache flush helper retained for tests and old callers.
#[allow(dead_code)]
pub fn save_files_index(index: &FileIndex) -> Result<(), String> {
    write_json_atomic(&legacy_files_index_path(), index)
}

pub fn load_files_recent() -> RecentFiles {
    RecentFiles::load(&files_recent_path())
}

pub fn save_files_recent(recent: &RecentFiles) -> Result<(), String> {
    write_json_atomic(&files_recent_path(), recent)
}

pub fn write_json_atomic_at<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let temp = path.with_extension("json.tmp");
    let file = fs::File::create(&temp).map_err(|error| error.to_string())?;
    let mut writer = BufWriter::new(file);
    if let Err(error) = serde_json::to_writer(&mut writer, value) {
        let _ = fs::remove_file(&temp);
        return Err(error.to_string());
    }
    if let Err(error) = writer.flush() {
        let _ = fs::remove_file(&temp);
        return Err(error.to_string());
    }
    drop(writer);
    fs::rename(&temp, path).map_err(|error| error.to_string())?;
    Ok(())
}

fn write_json_atomic<T: serde::Serialize>(path: &PathBuf, value: &T) -> Result<(), String> {
    write_json_atomic_at(path, value)
}

pub fn save_clipboard_image(id: &str, png: &[u8]) -> Result<(String, String, u64), String> {
    let dir = clipboard_images_dir();
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let decoded = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|error| error.to_string())?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    let scale = (96.0 / width.max(1) as f32)
        .min(96.0 / height.max(1) as f32)
        .min(1.0);
    let thumb_width = ((width as f32 * scale).round() as u32).max(1);
    let thumb_height = ((height as f32 * scale).round() as u32).max(1);
    let thumb = image::imageops::thumbnail(&rgba, thumb_width, thumb_height);

    let image_file = format!("{id}.png");
    let thumb_file = format!("{id}.thumb.png");
    fs::write(dir.join(&image_file), png).map_err(|error| error.to_string())?;
    let mut thumb_png = Vec::new();
    image::DynamicImage::ImageRgba8(thumb)
        .write_to(
            &mut std::io::Cursor::new(&mut thumb_png),
            image::ImageFormat::Png,
        )
        .map_err(|error| error.to_string())?;
    fs::write(dir.join(&thumb_file), thumb_png).map_err(|error| error.to_string())?;
    Ok((image_file, thumb_file, png.len() as u64))
}

pub fn load_clipboard_image(file: &str) -> Option<Vec<u8>> {
    fs::read(clipboard_images_dir().join(file)).ok()
}

pub fn delete_clipboard_image(file: &str) {
    let _ = fs::remove_file(clipboard_images_dir().join(file));
}

pub fn downloads_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        if let Some(dir) = std::env::var_os("XDG_DOWNLOAD_DIR").filter(|value| !value.is_empty()) {
            return PathBuf::from(dir);
        }
        if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
            let home = PathBuf::from(home);
            let config = std::env::var_os("XDG_CONFIG_HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".config"));
            if let Ok(contents) = fs::read_to_string(config.join("user-dirs.dirs")) {
                for line in contents.lines() {
                    let line = line.trim();
                    let Some(value) = line.strip_prefix("XDG_DOWNLOAD_DIR=") else {
                        continue;
                    };
                    let value = value.trim().trim_matches('"');
                    let resolved = if let Some(rest) = value.strip_prefix("$HOME/") {
                        home.join(rest)
                    } else if value == "$HOME" {
                        home.clone()
                    } else if value.starts_with('/') {
                        PathBuf::from(value)
                    } else {
                        continue;
                    };
                    if !resolved.as_os_str().is_empty() {
                        return resolved;
                    }
                }
            }
            return home.join("Downloads");
        }
        return std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    }
    #[cfg(not(target_os = "linux"))]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            return PathBuf::from(profile).join("Downloads");
        }
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }
}

pub fn export_clipboard_file(file_name: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let dir = if let Some(data_dir) = crate::runtime::data_dir() {
        data_dir.join("exports")
    } else {
        downloads_dir().join("Mestlauch")
    };
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let path = dir.join(file_name);
    fs::write(&path, bytes).map_err(|error| error.to_string())?;
    Ok(path)
}
