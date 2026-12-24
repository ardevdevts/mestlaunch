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
