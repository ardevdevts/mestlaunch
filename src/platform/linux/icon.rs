use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use super::{data_dirs, data_home, home_dir};

const ICON_SIZE: u32 = 64;
const ICON_CACHE_LIMIT: usize = 128;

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

/// Freedesktop icon for a file or folder, resolved from its MIME type without
/// ever opening or hydrating the file itself (PER-88).
#[cfg_attr(test, allow(dead_code))]
pub fn extract_file_icon_png(path: &Path, is_dir: bool) -> Option<Vec<u8>> {
    if is_dir || path.is_dir() {
        return resolve_icon("folder");
    }
    let mime = mime_for_path(path)?;
    let name = file_icon_name(&mime);
    resolve_icon(&name).or_else(|| resolve_icon(generic_icon_name(&mime)))
}

const ICON_CONTEXTS: &[&str] = &["apps", "mimetypes", "places"];

fn resolve_icon(spec: &str) -> Option<Vec<u8>> {
    let spec = spec.trim();
    if spec.is_empty() {
        return None;
    }
    if let Some(cached) = icon_cache()
        .lock()
        .ok()
        .and_then(|cache| cache.entries.get(spec).cloned())
    {
        return cached;
    }
    let resolved = resolve_icon_uncached(spec);
    if let Ok(mut cache) = icon_cache().lock() {
        if cache
            .entries
            .insert(spec.to_string(), resolved.clone())
            .is_none()
        {
            cache.order.push_back(spec.to_string());
            while cache.entries.len() > ICON_CACHE_LIMIT {
                let Some(oldest) = cache.order.pop_front() else {
                    break;
                };
                cache.entries.remove(&oldest);
            }
        }
    }
    resolved
}

#[derive(Default)]
struct IconCache {
    entries: HashMap<String, Option<Vec<u8>>>,
    order: VecDeque<String>,
}

fn icon_cache() -> &'static Mutex<IconCache> {
    static CACHE: OnceLock<Mutex<IconCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(IconCache::default()))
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
                for context in ICON_CONTEXTS {
                    let layouts = [
                        theme_root.join(size).join(context),
                        theme_root.join(context).join(size),
                    ];
                    for dir in layouts {
                        for extension in ["png", "svg"] {
                            let candidate = dir.join(format!("{icon_name}.{extension}"));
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
    // A PNG can be handed to Rune without decoding or re-encoding it.
    if extension.as_deref() == Some("png") && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(bytes);
    }
    let image = image::load_from_memory(&bytes).ok()?;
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
    use image::ImageEncoder;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(std::io::Cursor::new(&mut png))
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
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

/// Shared MIME-info `globs2` entries: `(weight, glob, mime_type)`.
#[cfg_attr(test, allow(dead_code))]
fn mime_globs() -> &'static Vec<(u32, String, String)> {
    static GLOBS: OnceLock<Vec<(u32, String, String)>> = OnceLock::new();
    GLOBS.get_or_init(|| {
        let mut globs = Vec::new();
        let mut files = Vec::new();
        files.push(data_home().join("mime").join("globs2"));
        for dir in data_dirs() {
            files.push(dir.join("mime").join("globs2"));
        }
        for file in files {
            let Ok(text) = std::fs::read_to_string(file) else {
                continue;
            };
            for line in text.lines() {
                let mut parts = line.splitn(3, ':');
                let (Some(weight), Some(glob), Some(mime)) =
                    (parts.next(), parts.next(), parts.next())
                else {
                    continue;
                };
                if let Ok(weight) = weight.parse::<u32>() {
                    globs.push((weight, glob.to_ascii_lowercase(), mime.to_string()));
                }
            }
        }
        // Higher weight first (shared-mime-info convention).
        globs.sort_by(|a, b| b.0.cmp(&a.0));
        globs
    })
}

#[cfg_attr(test, allow(dead_code))]
fn mime_for_path(path: &Path) -> Option<String> {
    mime_for_path_with_globs(path, mime_globs())
}

fn mime_for_path_with_globs(
    path: &Path,
    globs: &[(u32, String, String)],
) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    for (_, glob, mime) in globs {
        if glob == &name {
            return Some(mime.clone());
        }
    }
    if let Some(ext) = &ext {
        let pattern = format!("*.{ext}");
        for (_, glob, mime) in globs {
            if glob == &pattern {
                return Some(mime.clone());
            }
        }
    }
    ext.as_deref()
        .and_then(builtin_mime_for_extension)
        .map(str::to_string)
}

#[cfg_attr(test, allow(dead_code))]
fn builtin_mime_for_extension(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "pdf" => "application/pdf",
        "txt" | "log" | "ini" | "conf" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "rs" => "text/x-rust",
        "py" => "text/x-python",
        "js" | "mjs" => "text/javascript",
        "ts" | "tsx" => "text/x-typescript",
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "json" => "application/json",
        "toml" => "application/toml",
        "yaml" | "yml" => "application/yaml",
        "xml" => "application/xml",
        "csv" => "text/csv",
        "sql" => "application/sql",
        "sh" => "application/x-shellscript",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" => "image/vnd.microsoft.icon",
        "zip" => "application/zip",
        "gz" => "application/gzip",
        "tar" => "application/x-tar",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "mp3" => "audio/mpeg",
        "wav" => "audio/x-wav",
        "flac" => "audio/flac",
        "ogg" => "audio/ogg",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "mov" => "video/quicktime",
        "exe" | "dll" => "application/x-msdownload",
        "appimage" => "application/vnd.appimage",
        "deb" => "application/vnd.debian.binary-package",
        "rpm" => "application/x-rpm",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "epub" => "application/epub+zip",
        "iso" => "application/x-iso9660-image",
        _ => return None,
    })
}

/// Freedesktop icon naming convention: `application/pdf` -> `application-pdf`.
fn file_icon_name(mime: &str) -> String {
    mime.replace('/', "-")
}

fn generic_icon_name(mime: &str) -> &'static str {
    match mime.split('/').next().unwrap_or_default() {
        "text" | "message" => "text-x-generic",
        "image" => "image-x-generic",
        "audio" => "audio-x-generic",
        "video" => "video-x-generic",
        _ => "application-x-generic",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_lookup_prefers_globs2_then_builtin_extension_map() {
        let globs = vec![(
            100,
            "*.custom".to_string(),
            "application/x-custom".to_string(),
        )];
        assert_eq!(
            mime_for_path_with_globs(Path::new("/tmp/fixture/report.custom"), &globs).as_deref(),
            Some("application/x-custom")
        );
        assert_eq!(
            mime_for_path_with_globs(Path::new("/tmp/fixture/report.pdf"), &globs).as_deref(),
            Some("application/pdf")
        );
        assert_eq!(
            mime_for_path_with_globs(Path::new("/tmp/fixture/no-extension"), &globs),
            None
        );
    }

    #[test]
    fn freedesktop_icon_names_follow_mime_convention() {
        assert_eq!(file_icon_name("application/pdf"), "application-pdf");
        assert_eq!(file_icon_name("image/png"), "image-png");
        assert_eq!(generic_icon_name("text/plain"), "text-x-generic");
        assert_eq!(generic_icon_name("image/webp"), "image-x-generic");
        assert_eq!(generic_icon_name("audio/mpeg"), "audio-x-generic");
        assert_eq!(generic_icon_name("application/octet-stream"), "application-x-generic");
    }

    #[test]
    fn builtin_mime_types_cover_common_file_extensions() {
        assert_eq!(builtin_mime_for_extension("pdf"), Some("application/pdf"));
        assert_eq!(builtin_mime_for_extension("TXT"), None);
        assert_eq!(
            builtin_mime_for_extension("png"),
            Some("image/png")
        );
        assert_eq!(builtin_mime_for_extension("unknown-ext"), None);
    }

    #[test]
    fn rasterizes_simple_svg() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32"><rect width="32" height="32" fill="#ff0000"/></svg>"##;
        let png = rasterize_svg(svg).expect("svg rasterizes");
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        let decoded = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (64, 64));
    }
}
