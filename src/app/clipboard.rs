use std::path::PathBuf;

use crate::core::clipboard::{
    classify_text, fingerprint_files, fingerprint_text, ClipboardItem, ClipboardKind,
    ClipboardPayload,
};
use crate::storage;

use super::AppCore;

impl AppCore {
    pub fn save_clipboard(&self) {
        if let Err(error) = storage::save_clipboard(&self.clipboard) {
            eprintln!("mestlauch: failed to save clipboard history: {error}");
        }
    }

    pub fn capture_clipboard(
        &mut self,
        payload: ClipboardPayload,
        source_app: Option<String>,
        now: f64,
    ) -> bool {
        if !self.settings.clipboard_enabled {
            return false;
        }
        let source_app = source_app.filter(|app| !app.eq_ignore_ascii_case("mestlauch"));
        if let Some(app) = &source_app {
            if self.settings.is_app_ignored(app) {
                return false;
            }
        }
        let (kind, text, html, rtf, files, fingerprint, image) = match payload {
            ClipboardPayload::Text { text, html, rtf } => {
                let kind = classify_text(&text);
                let fingerprint = fingerprint_text(&text);
                (kind, Some(text), html, rtf, Vec::new(), fingerprint, None)
            }
            ClipboardPayload::Image {
                png,
                width,
                height,
                fingerprint,
            } => {
                if !self.settings.clipboard_capture_images {
                    return false;
                }
                (
                    ClipboardKind::Image,
                    None,
                    None,
                    None,
                    Vec::new(),
                    fingerprint,
                    Some((png, width, height)),
                )
            }
            ClipboardPayload::Files(files) => {
                if files.is_empty() {
                    return false;
                }
                let fingerprint = fingerprint_files(&files);
                (
                    ClipboardKind::Files,
                    None,
                    None,
                    None,
                    files,
                    fingerprint,
                    None,
                )
            }
        };

        if let Some(existing) = self.clipboard.find_by_fingerprint(&fingerprint) {
            let existing_id = existing.id.clone();
            let Some(mut item) = self.clipboard.remove(&existing_id) else {
                return false;
            };
            item.captured_at = now;
            if item.first_copied_at <= 0.0 {
                item.first_copied_at = now;
            }
            item.copy_count = item.copy_count.saturating_add(1);
            if source_app.is_some() {
                item.source_app = source_app;
            }
            item.html = html;
            item.rtf = rtf;
            if let Some(text) = text {
                item.text = Some(text);
            }
            self.clipboard.items.push(item);
            self.prune_clipboard(now);
            self.save_clipboard();
            return true;
        }

        let id = self.next_clipboard_id(now, &fingerprint);
        let mut item = ClipboardItem {
            id: id.clone(),
            kind,
            text,
            html,
            rtf,
            image_file: None,
            thumb_file: None,
            image_width: 0,
            image_height: 0,
            image_bytes: 0,
            files,
            source_app,
            captured_at: now,
            first_copied_at: now,
            copy_count: 1,
            pinned: false,
            custom_name: None,
            fingerprint,
        };
        if let Some((png, width, height)) = image {
            match storage::save_clipboard_image(&id, &png) {
                Ok((image_file, thumb_file, bytes)) => {
                    item.image_file = Some(image_file);
                    item.thumb_file = Some(thumb_file);
                    item.image_width = width;
                    item.image_height = height;
                    item.image_bytes = bytes;
                }
                Err(error) => {
                    eprintln!("mestlauch: failed to store clipboard image: {error}");
                    return false;
                }
            }
        }
        self.clipboard.items.push(item);
        self.prune_clipboard(now);
        self.save_clipboard();
        true
    }

    pub fn clear_clipboard(&mut self) -> usize {
        let removed = self.clipboard.clear();
        for item in &removed {
            cleanup_clipboard_files(item);
        }
        self.save_clipboard();
        removed.len()
    }

    pub fn prune_clipboard_now(&mut self, now: f64) -> usize {
        let removed = self.prune_clipboard(now);
        if !removed.is_empty() {
            self.save_clipboard();
        }
        removed.len()
    }

    pub fn bump_clipboard_item(&mut self, id: &str, now: f64, count_copy: bool) {
        if let Some(item) = self.clipboard.get_mut(id) {
            item.captured_at = now;
            if item.first_copied_at <= 0.0 {
                item.first_copied_at = now;
            }
            if count_copy {
                item.copy_count = item.copy_count.saturating_add(1);
            }
            self.save_clipboard();
        }
    }

    fn next_clipboard_id(&self, now: f64, fingerprint: &str) -> String {
        let millis = (now * 1000.0) as u64;
        let hash: String = fingerprint
            .rsplit(':')
            .next()
            .unwrap_or("0")
            .chars()
            .take(8)
            .collect();
        let base = format!("clip-{millis}-{hash}");
        if self.clipboard.get(&base).is_none() {
            return base;
        }
        let mut counter = 1u32;
        loop {
            let candidate = format!("{base}-{counter}");
            if self.clipboard.get(&candidate).is_none() {
                return candidate;
            }
            counter += 1;
        }
    }

    fn prune_clipboard(&mut self, now: f64) -> Vec<ClipboardItem> {
        let removed = self.clipboard.prune(
            self.settings.clipboard_max_items,
            self.settings.clipboard_retention_days,
            now,
        );
        for item in &removed {
            cleanup_clipboard_files(item);
        }
        removed
    }

    pub(super) fn clipboard_payload_for(&self, item: &ClipboardItem, plain: bool) -> Option<ClipboardPayload> {
        let image_png = if item.kind == ClipboardKind::Image {
            item.image_file
                .as_deref()
                .and_then(storage::load_clipboard_image)
        } else {
            None
        };
        item.payload(plain, image_png)
    }

    pub(super) fn export_clipboard_item(&self, item: &ClipboardItem) -> Result<PathBuf, String> {
        let stamp = (item.captured_at * 1000.0) as u64;
        match item.kind {
            ClipboardKind::Image => {
                let png = item
                    .image_file
                    .as_deref()
                    .and_then(storage::load_clipboard_image)
                    .ok_or_else(|| "Image file is missing".to_string())?;
                storage::export_clipboard_file(&format!("clipboard-{stamp}.png"), &png)
            }
            ClipboardKind::Files => {
                let mut saved = None;
                for file in &item.files {
                    let path = std::path::Path::new(file);
                    if path.is_file() {
                        let name = path
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or("clipboard-file");
                        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
                        saved = Some(storage::export_clipboard_file(name, &bytes)?);
                    }
                }
                saved.ok_or_else(|| "No files to save".to_string())
            }
            _ => {
                let text = item.text.clone().unwrap_or_default();
                let extension = match item.kind {
                    ClipboardKind::Link => "url",
                    _ => "txt",
                };
                storage::export_clipboard_file(
                    &format!("clipboard-{stamp}.{extension}"),
                    text.as_bytes(),
                )
            }
        }
    }
}

pub(super) fn cleanup_clipboard_files(item: &ClipboardItem) {
    if let Some(file) = &item.image_file {
        storage::delete_clipboard_image(file);
    }
    if let Some(file) = &item.thumb_file {
        storage::delete_clipboard_image(file);
    }
}
