use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{Select, SelectState};
use gpui_kit::component::{IndexPath, Sizable as _};
use gpui_kit::*;

use crate::core::settings::{
    BackgroundMaterial, ClipboardPrimaryAction, DecimalSeparator, Settings,
};
use crate::ui::{PaletteTheme, sp};

#[derive(Clone)]
pub(super) struct Choice<T> {
    label: SharedString,
    value: T,
}

impl<T> Choice<T> {
    fn new(label: impl Into<SharedString>, value: T) -> Self {
        Self {
            label: label.into(),
            value,
        }
    }
}

impl<T: Clone + PartialEq + 'static> SearchableListItem for Choice<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.value
    }
}

pub(super) type ChoiceDelegate<T> = SearchableVec<Choice<T>>;
pub(super) type ChoiceSelect<T> = Entity<SelectState<ChoiceDelegate<T>>>;

#[derive(Clone)]
pub(super) struct SettingsSelects {
    pub ui_scale: ChoiceSelect<f32>,
    pub font_size: ChoiceSelect<f32>,
    pub font_weight: ChoiceSelect<u16>,
    pub background_material: ChoiceSelect<BackgroundMaterial>,
    pub background_opacity: ChoiceSelect<f32>,
    pub window_width: ChoiceSelect<f32>,
    pub window_height: ChoiceSelect<f32>,
    pub decimal_separator: ChoiceSelect<DecimalSeparator>,
    pub clipboard_retention: ChoiceSelect<u32>,
    pub clipboard_max_items: ChoiceSelect<usize>,
    pub clipboard_primary_action: ChoiceSelect<ClipboardPrimaryAction>,
}

impl SettingsSelects {
    pub(super) fn new<V: 'static>(
        window: &mut Window,
        cx: &mut Context<V>,
        settings: &Settings,
    ) -> Self {
        let scale_options = [0.8f32, 0.9, 1.0, 1.1, 1.2, 1.3]
            .into_iter()
            .map(|scale| Choice::new(format_percent(scale), scale))
            .collect();
        let (scale_options, scale_selected) =
            with_current_f32(scale_options, settings.ui_scale, format_percent);

        let size_options = [12.0f32, 13.0, 14.0, 15.0, 16.0, 18.0, 20.0]
            .into_iter()
            .map(|size| Choice::new(format_font_size(size), size))
            .collect();
        let (size_options, size_selected) =
            with_current_f32(size_options, settings.font_size, format_font_size);

        let weight_options = [
            (400u16, "Regular"),
            (500, "Medium"),
            (600, "Semibold"),
            (700, "Bold"),
        ]
        .into_iter()
        .map(|(weight, label)| Choice::new(label, weight))
        .collect();
        let (weight_options, weight_selected) = with_current(
            weight_options,
            settings.font_weight,
            |weight| weight.to_string(),
        );

        let material_options = BackgroundMaterial::ALL
            .into_iter()
            .map(|material| Choice::new(material.label(), material))
            .collect();
        let (material_options, material_selected) = with_current(
            material_options,
            settings.background_material,
            |material| material.label().to_string(),
        );

        let opacity_options = [0.4f32, 0.55, 0.7, 0.85, 1.0]
            .into_iter()
            .map(|opacity| Choice::new(format_percent(opacity), opacity))
            .collect();
        let (opacity_options, opacity_selected) = with_current_f32(
            opacity_options,
            settings.background_opacity,
            format_percent,
        );

        let width_options = [600.0f32, 680.0, 760.0, 860.0, 960.0, 1080.0, 1200.0]
            .into_iter()
            .map(|width| Choice::new(format_pixels(width), width))
            .collect();
        let (width_options, width_selected) =
            with_current_f32(width_options, settings.window_width, format_pixels);

        let height_options = [360.0f32, 420.0, 480.0, 540.0, 600.0, 680.0, 760.0]
            .into_iter()
            .map(|height| Choice::new(format_pixels(height), height))
            .collect();
        let (height_options, height_selected) =
            with_current_f32(height_options, settings.window_height, format_pixels);

        let separator_options = DecimalSeparator::ALL
            .into_iter()
            .map(|separator| Choice::new(separator.label(), separator))
            .collect();
        let (separator_options, separator_selected) = with_current(
            separator_options,
            settings.calculator_decimal_separator,
            |separator| separator.label().to_string(),
        );

        let retention_options = [
            (1u32, "1 Day"),
            (7, "1 Week"),
            (30, "1 Month"),
            (90, "3 Months"),
            (180, "6 Months"),
            (365, "1 Year"),
            (0, "Unlimited"),
        ]
        .into_iter()
        .map(|(days, label)| Choice::new(label, days))
        .collect();
        let (retention_options, retention_selected) = with_current(
            retention_options,
            settings.clipboard_retention_days,
            |days| match days {
                0 => "Unlimited".to_string(),
                1 => "1 Day".to_string(),
                days => format!("{days} Days"),
            },
        );

        let max_items_options = [50usize, 100, 200, 500, 1000]
            .into_iter()
            .map(|max_items| Choice::new(format!("{max_items} items"), max_items))
            .collect();
        let (max_items_options, max_items_selected) = with_current(
            max_items_options,
            settings.clipboard_max_items,
            |max_items| format!("{max_items} items"),
        );

        let primary_options = ClipboardPrimaryAction::ALL
            .into_iter()
            .map(|action| Choice::new(action.label(), action))
            .collect();
        let (primary_options, primary_selected) = with_current(
            primary_options,
            settings.clipboard_primary_action,
            |action| action.label().to_string(),
        );

        Self {
            ui_scale: new_select(scale_options, scale_selected, window, cx),
            font_size: new_select(size_options, size_selected, window, cx),
            font_weight: new_select(weight_options, weight_selected, window, cx),
            background_material: new_select(material_options, material_selected, window, cx),
            background_opacity: new_select(opacity_options, opacity_selected, window, cx),
            window_width: new_select(width_options, width_selected, window, cx),
            window_height: new_select(height_options, height_selected, window, cx),
            decimal_separator: new_select(separator_options, separator_selected, window, cx),
            clipboard_retention: new_select(retention_options, retention_selected, window, cx),
            clipboard_max_items: new_select(max_items_options, max_items_selected, window, cx),
            clipboard_primary_action: new_select(primary_options, primary_selected, window, cx),
        }
    }
}

fn new_select<T: Clone + PartialEq + 'static, V: 'static>(
    options: Vec<Choice<T>>,
    selected: Option<usize>,
    window: &mut Window,
    cx: &mut Context<V>,
) -> ChoiceSelect<T> {
    cx.new(|cx| {
        SelectState::new(
            SearchableVec::new(options),
            selected.map(IndexPath::new),
            window,
            cx,
        )
    })
}

fn with_current<T: Clone + PartialEq>(
    mut options: Vec<Choice<T>>,
    current: T,
    label: impl FnOnce(&T) -> String,
) -> (Vec<Choice<T>>, Option<usize>) {
    if let Some(index) = options.iter().position(|option| option.value == current) {
        return (options, Some(index));
    }
    let label = label(&current);
    options.push(Choice::new(label, current));
    let index = options.len() - 1;
    (options, Some(index))
}

fn with_current_f32(
    mut options: Vec<Choice<f32>>,
    current: f32,
    label: impl FnOnce(f32) -> String,
) -> (Vec<Choice<f32>>, Option<usize>) {
    if let Some(index) = options
        .iter()
        .position(|option| (option.value - current).abs() < 0.001)
    {
        return (options, Some(index));
    }
    options.push(Choice::new(label(current), current));
    let index = options.len() - 1;
    (options, Some(index))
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

pub(super) fn settings_select<T: Clone + PartialEq + 'static>(
    state: &ChoiceSelect<T>,
    width: f32,
    label: &'static str,
) -> AnyElement {
    settings_select_with_disabled(state, width, label, false)
}

pub(super) fn settings_select_with_disabled<T: Clone + PartialEq + 'static>(
    state: &ChoiceSelect<T>,
    width: f32,
    label: &'static str,
    disabled: bool,
) -> AnyElement {
    let id = format!(
        "settings-select-{}",
        label.to_lowercase().replace(' ', "-")
    );
    let theme = PaletteTheme::dark();
    div()
        .w(sp(width))
        .flex_shrink_0()
        .child(
            Select::new(state)
                .id(id)
                .small()
                .bg(theme.search_bg)
                .border_1()
                .border_color(theme.search_border)
                .accessibility_label(label)
                .disabled(disabled),
        )
        .into_any_element()
}
