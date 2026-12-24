use crate::core::action::ActionSpec;
use crate::core::command::{Command, CommandView};
use crate::core::entry::Entry;
use crate::core::settings::Settings;

pub struct FeatureContext<'a> {
    pub settings: &'a Settings,
    pub now: f64,
}

pub trait Feature: Send + Sync {
    fn id(&self) -> &'static str;

    fn commands(&self) -> Vec<Command> {
        Vec::new()
    }

    fn entries(&self, _query: &str, _ctx: &FeatureContext) -> Vec<Entry> {
        Vec::new()
    }

    fn actions(&self, _entry: &Entry, _ctx: &FeatureContext) -> Vec<ActionSpec> {
        Vec::new()
    }

    fn view(&self, _command_id: &str) -> Option<CommandView> {
        None
    }

    fn refresh(&mut self) {}
}
