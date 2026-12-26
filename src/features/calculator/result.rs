#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalcKind {
    Math,
    UnitConversion,
    Currency,
    Date,
    Time,
    TimeZone,
    Timespan,
    Percentage,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalcResult {
    pub expression: String,
    pub answer: String,
    pub raw: String,
    pub kind: CalcKind,
    pub swap_query: Option<String>,
    pub can_chain: bool,
}
