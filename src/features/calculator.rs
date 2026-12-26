pub mod datetime;
pub mod eval;
pub mod format;
pub mod history;
pub mod result;
pub mod units;

use jiff::tz::TimeZone;

use crate::core::{
    ActionCommand, ActionSpec, Command, Entry, EntryKind, EntryPayload, Feature, FeatureContext,
    Icon,
};
use crate::features::calculator::format::NumberFormat;
use crate::features::calculator::result::CalcResult;

pub use eval::evaluate_query;

pub struct CalculatorFeature;

impl Feature for CalculatorFeature {
    fn id(&self) -> &'static str {
        "calculator"
    }

    fn commands(&self) -> Vec<Command> {
        vec![
            Command::new("calculator.history", "Calculator History", Icon::Clock)
                .subtitle("Calculator")
                .keywords(&["calculator", "history", "calc", "math"])
                .action(ActionCommand::CalculatorShowHistory),
            Command::new(
                "calculator.refresh-currencies",
                "Refresh Currency Rates",
                Icon::RefreshCw,
            )
            .subtitle("Calculator")
            .keywords(&["calculator", "currency", "exchange", "rates"])
            .action(ActionCommand::CalculatorRefreshCurrencies),
        ]
    }

    fn entries(&self, query: &str, ctx: &FeatureContext) -> Vec<Entry> {
        let Some(result) = evaluate_with_context(query, ctx) else {
            return Vec::new();
        };
        vec![
            Entry::new(
                "calc:result",
                result.answer.clone(),
                EntryKind::Calculator,
                Icon::Calculator,
                EntryPayload::Calculator {
                    expression: result.expression.clone(),
                    answer: result.answer.clone(),
                    raw: result.raw.clone(),
                    swap_query: result.swap_query.clone(),
                    can_chain: result.can_chain,
                },
            )
            .subtitle("Calculator")
            .keywords(&["calculator", "math"]),
        ]
    }

    fn actions(&self, entry: &Entry, _ctx: &FeatureContext) -> Vec<ActionSpec> {
        let EntryPayload::Calculator {
            expression,
            answer,
            raw,
            swap_query,
            can_chain,
        } = &entry.payload
        else {
            return Vec::new();
        };
        let mut actions = vec![
            ActionSpec::new(
                "calc.copy",
                "Copy Answer",
                "Actions",
                ActionCommand::CalculatorCopy {
                    expression: expression.clone(),
                    answer: answer.clone(),
                    raw: raw.clone(),
                },
            )
            .shortcut("Enter")
            .icon(Icon::Copy)
            .primary(),
        ];
        if *can_chain {
            actions.push(
                ActionSpec::new(
                    "calc.put-in-search",
                    "Put Answer in Search Bar",
                    "Actions",
                    ActionCommand::CalculatorPutInSearch {
                        expression: expression.clone(),
                        answer: answer.clone(),
                        raw: raw.clone(),
                    },
                )
                .shortcut("Ctrl+Enter")
                .icon(Icon::Search),
            );
        }
        actions.push(
            ActionSpec::new(
                "calc.copy-calculation",
                "Copy Calculation",
                "Actions",
                ActionCommand::CalculatorCopyCalculation {
                    expression: expression.clone(),
                    answer: answer.clone(),
                    raw: raw.clone(),
                },
            )
            .shortcut("Ctrl+Shift+Enter")
            .icon(Icon::Copy),
        );
        actions.push(
            ActionSpec::new(
                "calc.copy-unformatted",
                "Copy Unformatted Answer",
                "Actions",
                ActionCommand::CalculatorCopyUnformatted {
                    expression: expression.clone(),
                    answer: answer.clone(),
                    raw: raw.clone(),
                },
            )
            .shortcut("Ctrl+Alt+C")
            .icon(Icon::Hash),
        );
        if let Some(swap_query) = swap_query {
            actions.push(
                ActionSpec::new(
                    "calc.swap-units",
                    "Swap Units",
                    "Calculator",
                    ActionCommand::CalculatorSwapUnits {
                        query: swap_query.clone(),
                    },
                )
                .icon(Icon::RefreshCw),
            );
        }
        actions.push(
            ActionSpec::new(
                "calc.history",
                "Show History",
                "Calculator",
                ActionCommand::CalculatorShowHistory,
            )
            .icon(Icon::Clock),
        );
        actions.push(
            ActionSpec::new(
                "calc.refresh-currencies",
                "Refresh Currencies",
                "Calculator",
                ActionCommand::CalculatorRefreshCurrencies,
            )
            .icon(Icon::RefreshCw),
        );
        actions
    }
}

pub fn evaluate_with_context(query: &str, ctx: &FeatureContext) -> Option<CalcResult> {
    let format = NumberFormat::from_separator(ctx.settings.calculator_decimal_separator);
    let guard = ctx
        .currency
        .read()
        .unwrap_or_else(|error| error.into_inner());
    evaluate_query(query, ctx.now, format, &guard, TimeZone::system())
}
