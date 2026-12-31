use std::any::Any;
use std::sync::{Arc, RwLock};

use crate::core::action::ActionSpec;
use crate::core::command::Command;
use crate::core::currency::CurrencyRates;
use crate::core::entry::Entry;
use crate::core::settings::Settings;

pub struct FeatureContext<'a> {
    pub settings: &'a Settings,
    pub now: f64,
    pub currency: &'a Arc<RwLock<CurrencyRates>>,
}

pub trait Feature: Any + Send + Sync {
    fn commands(&self) -> Vec<Command> {
        Vec::new()
    }

    fn entries(&self, _query: &str, _ctx: &FeatureContext) -> Vec<Entry> {
        Vec::new()
    }

    fn actions(&self, _entry: &Entry, _ctx: &FeatureContext) -> Vec<ActionSpec> {
        Vec::new()
    }

    fn refresh(&mut self) {}
}
