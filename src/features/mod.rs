pub mod applications;
pub mod calculator;
pub mod clipboard;
pub mod emoji;
pub mod files;
pub mod settings_feature;
pub mod system_actions;
pub mod web_search;

use crate::core::Feature;
use crate::features::applications::ApplicationsFeature;
use crate::features::calculator::CalculatorFeature;
use crate::features::clipboard::ClipboardFeature;
use crate::features::emoji::EmojiFeature;
use crate::features::files::FilesFeature;
use crate::features::settings_feature::SettingsFeature;
use crate::features::system_actions::SystemActionsFeature;
use crate::features::web_search::WebSearchFeature;

pub fn builtin_features() -> Vec<Box<dyn Feature>> {
    vec![
        Box::new(ApplicationsFeature::new()),
        Box::new(SystemActionsFeature),
        Box::new(CalculatorFeature),
        Box::new(WebSearchFeature),
        Box::new(SettingsFeature),
        Box::new(ClipboardFeature),
        Box::new(EmojiFeature),
        Box::new(FilesFeature::new()),
    ]
}
