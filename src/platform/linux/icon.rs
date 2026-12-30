use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use super::{data_dirs, data_home, home_dir};

const ICON_SIZE: u32 = 64;

pub fn extract_icon_png(path: &Path) -> Option<Vec<u8>> {
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("desktop"))
    {
        let icon = super::desktop::read_icon_value(path)?;
        return resolve_icon(&icon);
    }
    load_icon_file(path)
}

fn resolve_icon(spec: &str) -> Option<Vec<u8>> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    if let Some(cached) = icon_cache()
        .lock()
        .ok()
        .and_then(|cache| cache.get(spec).cloned())
    {
        return cached;
    }
    let resolved = resolve_icon_uncached(spec);
    if let Ok(mut cache) = icon_cache().lock() {
        cache.insert(spec.to_string(), resolved.clone());
    }
    resolved
}

fn icon_cache() -> &'static Mutex<HashMap<String, Option<Vec<u8>>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<Vec<u8>>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn resolve_icon_uncached(spec: &str) -> Option<Vec<u8>> {
    let path = Path::new(spec);
    if spec.contains('/') {
        if path.is_file() {
            return load_icon_file(path);
        }
        return None;
    }
    let icon_name = strip_icon_extension(spec);
    let mut themes = theme_names();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let priority: Vec<&str> = if desktop.contains("kde") {
        vec![
            "breeze",
            "breeze-dark",
            "breeze-light",
            "hicolor",
            "Adwaita",
            "oxygen",
            "Papirus",
            "Papirus-Dark",
            "elementary",
            "Yaru",
            "gnome",
        ]
    } else if desktop.contains("gnome") {
        vec![
            "Adwaita",
            "hicolor",
            "HighContrast",
            "breeze",
            "breeze-dark",
            "Papirus",
            "Papirus-Dark",
            "elementary",
            "Yaru",
            "gnome",
        ]
    } else {
        vec![
            "hicolor",
            "Adwaita",
            "breeze",
            "breeze-dark",
            "breeze-light",
            "oxygen",
            "Papirus",
            "Papirus-Dark",
            "elementary",
            "Yaru",
            "gnome",
        ]
    };
    for wanted in priority.into_iter().rev() {
        if let Some(index) = themes.iter().position(|theme| theme == wanted) {
            let theme = themes.remove(index);
            themes.insert(0, theme);
        }
    }
    let sizes = [
        "64", "64x64", "128", "128x128", "48", "48x48", "96", "96x96", "256", "256x256", "32",
        "32x32", "72", "72x72", "512", "512x512", "scalable", "24", "24x24",
    ];
    for theme_dir in theme_dirs() {
        for theme in &themes {
            let theme_root = theme_dir.join(theme);
            if !theme_root.is_dir() {
                continue;
            }
            for size in sizes {
                let layouts = [
                    theme_root.join(size).join("apps"),
                    theme_root.join("apps").join(size),
                ];
                for apps in layouts {
                    for extension in ["png", "svg"] {
                        let candidate = apps.join(format!("{icon_name}.{extension}"));
                        if candidate.is_file() {
                            if let Some(png) = load_icon_file(&candidate) {
                                return Some(png);
                            }
                        }
                    }
                }
            }
        }
    }
    for pixmap_dir in pixmap_dirs() {
        for extension in ["png", "svg", "xpm"] {
            let candidate = pixmap_dir.join(format!("{icon_name}.{extension}"));
            if candidate.is_file() {
                if let Some(png) = load_icon_file(&candidate) {
                    return Some(png);
                }
            }
        }
    }
    // Last resort: look for the name directly in any icon root, which covers
    // applications that install standalone icons next to themed folders.
    for root in icon_roots() {
        for extension in ["png", "svg"] {
            let candidate = root.join(format!("{icon_name}.{extension}"));
            if candidate.is_file() {
                if let Some(png) = load_icon_file(&candidate) {
                    return Some(png);
                }
            }
        }
    }
    None
}

fn strip_icon_extension(spec: &str) -> &str {
    for extension in [".png", ".svg", ".xpm"] {
        if let Some(name) = spec.strip_suffix(extension) {
            return name;
        }
    }
    spec
}

fn load_icon_file(path: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());
    let is_svg = extension.as_deref() == Some("svg")
        || extension.as_deref() == Some("svgz")
        || looks_like_svg(&bytes);
    if is_svg {
        return rasterize_svg(&bytes);
    }
    let image = image::load_from_memory(&bytes).ok()?;
    // Already a PNG can be handed to GPUI without re-encoding.
    if extension.as_deref() == Some("png") && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(bytes);
    }
    encode_png(&image.to_rgba8())
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(512)];
    let text = String::from_utf8_lossy(head);
    let trimmed = text.trim_start();
    trimmed.starts_with("<svg") || (trimmed.starts_with("<?xml") && text.contains("<svg"))
}

fn rasterize_svg(bytes: &[u8]) -> Option<Vec<u8>> {
    let options = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(bytes, &options).ok()?;
    let size = tree.size();
    let width = size.width();
    let height = size.height();
    if width <= 0.0 || height <= 0.0 || !width.is_finite() || !height.is_finite() {
        return None;
    }
    let scale = ICON_SIZE as f32 / width.max(height);
    let target_width = (width * scale).round().max(1.0) as u32;
    let target_height = (height * scale).round().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(target_width, target_height)?;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let data = pixmap.data();
    let mut rgba = Vec::with_capacity(data.len());
    for pixel in data.chunks_exact(4) {
        let alpha = pixel[3];
        if alpha == 0 {
            rgba.extend_from_slice(&[0, 0, 0, 0]);
        } else if alpha == 255 {
            rgba.extend_from_slice(pixel);
        } else {
            let unpremultiply = |channel: u8| -> u8 {
                let value = (channel as u32 * 255 + alpha as u32 / 2) / alpha as u32;
                value.min(255) as u8
            };
            rgba.push(unpremultiply(pixel[0]));
            rgba.push(unpremultiply(pixel[1]));
            rgba.push(unpremultiply(pixel[2]));
            rgba.push(alpha);
        }
    }
    let image = image::RgbaImage::from_raw(target_width, target_height, rgba)?;
    encode_png(&image)
}

fn encode_png(image: &image::RgbaImage) -> Option<Vec<u8>> {
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(image.clone())
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some(png)
}

fn icon_roots() -> &'static Vec<PathBuf> {
    static ROOTS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    ROOTS.get_or_init(|| {
        let mut roots = Vec::new();
        roots.push(data_home().join("icons"));
        if let Some(home) = home_dir() {
            roots.push(home.join(".icons"));
        }
        for dir in data_dirs() {
            roots.push(dir.join("icons"));
        }
        roots
    })
}

fn theme_dirs() -> &'static Vec<PathBuf> {
    static THEME_DIRS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    THEME_DIRS.get_or_init(|| {
        icon_roots()
            .iter()
            .filter(|dir| dir.is_dir())
            .cloned()
            .collect()
    })
}

fn theme_names() -> Vec<String> {
    static THEMES: OnceLock<Vec<String>> = OnceLock::new();
    THEMES
        .get_or_init(|| {
            let mut names = Vec::new();
            for root in icon_roots() {
                let Ok(entries) = std::fs::read_dir(root) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let Ok(file_type) = entry.file_type() else {
                        continue;
                    };
                    if !file_type.is_dir() {
                        continue;
                    }
                    let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                        continue;
                    };
                    if name == "cursors" || names.contains(&name) {
                        continue;
                    }
                    names.push(name);
                }
            }
            names.sort();
            names
        })
        .clone()
}

fn pixmap_dirs() -> &'static Vec<PathBuf> {
    static PIXMAPS: OnceLock<Vec<PathBuf>> = OnceLock::new();
    PIXMAPS.get_or_init(|| {
        let mut dirs = Vec::new();
        for dir in data_dirs() {
            let pixmaps = dir.join("pixmaps");
            if pixmaps.is_dir() {
                dirs.push(pixmaps);
            }
        }
        let fallback = PathBuf::from("/usr/share/pixmaps");
        if fallback.is_dir() && !dirs.contains(&fallback) {
            dirs.push(fallback);
        }
        dirs
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasterizes_simple_svg() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#ff0000"/></svg>"##;
        let png = rasterize_svg(svg).expect("svg rasterizes");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (64, 64));
    }
}
