use crate::core::settings::{
    ClipboardPrimaryAction, DecimalSeparator, Settings,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectKind {
    UiScale,
    FontSize,
    FontWeight,
    WindowWidth,
    WindowHeight,
    WindowRadius,
    WindowBlurSigma,
    DecimalSeparator,
    ClipboardRetention,
    ClipboardMaxItems,
    ClipboardPrimaryAction,
}

pub struct SelectOptions {
    pub current_label: String,
    pub choices: Vec<(String, String)>,
}

fn format_percent(value: f32) -> String {
    format!("{}%", (value * 100.0).round() as i32)
}

fn format_font_size(size: f32) -> String {
    format_pixels(size)
}

fn format_pixels(value: f32) -> String {
    if (value - value.round()).abs() < 0.01 {
        format!("{} px", value.round() as i32)
    } else {
        format!("{value:.1} px")
    }
}

/// Parses a typed window-opacity percentage (`0`–`100`, optional `%`) into `0.0..=1.0`.
pub fn parse_opacity_percent(input: &str) -> Option<f32> {
    let trimmed = input.trim().trim_end_matches('%').trim();
    if trimmed.is_empty() {
        return None;
    }
    let percent = trimmed.parse::<f32>().ok()?;
    if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
        return None;
    }
    Some(percent / 100.0)
}

fn finish(
    mut choices: Vec<(String, String)>,
    current_value: String,
    fallback_label: impl FnOnce() -> String,
) -> SelectOptions {
    if !choices.iter().any(|(_, value)| value == &current_value) {
        choices.push((fallback_label(), current_value.clone()));
    }
    let current_label = choices
        .iter()
        .find(|(_, value)| value == &current_value)
        .map(|(label, _)| label.clone())
        .unwrap_or_else(|| current_value.clone());
    SelectOptions {
        current_label,
        choices,
    }
}

pub fn options_for(kind: SelectKind, settings: &Settings) -> SelectOptions {
    match kind {
        SelectKind::UiScale => {
            let choices = [0.8f32, 0.9, 1.0, 1.1, 1.2, 1.3]
                .into_iter()
                .map(|scale| (format_percent(scale), scale.to_string()))
                .collect();
            let current = settings.ui_scale;
            finish(choices, current.to_string(), || format_percent(current))
        }
        SelectKind::FontSize => {
            let choices = [12.0f32, 13.0, 14.0, 15.0, 16.0, 18.0, 20.0]
                .into_iter()
                .map(|size| (format_font_size(size), size.to_string()))
                .collect();
            let current = settings.font_size;
            finish(choices, current.to_string(), || format_font_size(current))
        }
        SelectKind::FontWeight => {
            let choices = [
                (400u16, "Regular"),
                (500, "Medium"),
                (600, "Semibold"),
                (700, "Bold"),
            ]
            .into_iter()
            .map(|(weight, label)| (label.to_string(), weight.to_string()))
            .collect();
            let current = settings.font_weight;
            finish(choices, current.to_string(), || current.to_string())
        }
        SelectKind::WindowWidth => {
            let choices = [600.0f32, 680.0, 760.0, 860.0, 960.0, 1080.0, 1200.0]
                .into_iter()
                .map(|width| (format_pixels(width), width.to_string()))
                .collect();
            let current = settings.window_width;
            finish(choices, current.to_string(), || format_pixels(current))
        }
        SelectKind::WindowHeight => {
            let choices = [360.0f32, 420.0, 480.0, 540.0, 600.0, 680.0, 760.0]
                .into_iter()
                .map(|height| (format_pixels(height), height.to_string()))
                .collect();
            let current = settings.window_height;
            finish(choices, current.to_string(), || format_pixels(current))
        }
        SelectKind::WindowRadius => {
            let choices = [0.0f32, 4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0]
                .into_iter()
                .map(|radius| (format_pixels(radius), radius.to_string()))
                .collect();
            let current = settings.window_radius;
            finish(choices, current.to_string(), || format_pixels(current))
        }
        SelectKind::WindowBlurSigma => {
            let choices = [0.0f32, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 64.0]
                .into_iter()
                .map(|sigma| {
                    let label = if sigma <= 0.0 {
                        "Off".to_string()
                    } else {
                        format_pixels(sigma)
                    };
                    (label, sigma.to_string())
                })
                .collect();
            let current = settings.window_blur_sigma;
            finish(choices, current.to_string(), || {
                if current <= 0.0 {
                    "Off".to_string()
                } else {
                    format_pixels(current)
                }
            })
        }
        SelectKind::DecimalSeparator => {
            let choices = DecimalSeparator::ALL
                .into_iter()
                .map(|separator| (separator.label().to_string(), separator.label().to_string()))
                .collect();
            let current = settings.calculator_decimal_separator.label().to_string();
            finish(choices, current.clone(), || current)
        }
        SelectKind::ClipboardRetention => {
            let choices = [
                (1u32, "1 Day"),
                (7, "1 Week"),
                (30, "1 Month"),
                (90, "3 Months"),
                (180, "6 Months"),
                (365, "1 Year"),
                (0, "Unlimited"),
            ]
            .into_iter()
            .map(|(days, label)| (label.to_string(), days.to_string()))
            .collect();
            let current = settings.clipboard_retention_days;
            finish(choices, current.to_string(), || match current {
                0 => "Unlimited".to_string(),
                1 => "1 Day".to_string(),
                days => format!("{days} Days"),
            })
        }
        SelectKind::ClipboardMaxItems => {
            let choices = [50usize, 100, 200, 500, 1000]
                .into_iter()
                .map(|max_items| (format!("{max_items} items"), max_items.to_string()))
                .collect();
            let current = settings.clipboard_max_items;
            finish(choices, current.to_string(), || format!("{current} items"))
        }
        SelectKind::ClipboardPrimaryAction => {
            let choices = ClipboardPrimaryAction::ALL
                .into_iter()
                .map(|action| (action.label().to_string(), action.label().to_string()))
                .collect();
            let current = settings.clipboard_primary_action.label().to_string();
            finish(choices, current.clone(), || current)
        }
    }
}
