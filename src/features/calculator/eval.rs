use jiff::tz::TimeZone;

use crate::core::CurrencyRates;

use super::datetime::{
    evaluate_datetime, parse_duration, DateTimeContext,
};
use super::format::{
    format_base, format_fraction, format_number, format_percent, format_timespan, NumberFormat,
};
use super::result::{CalcKind, CalcResult};
use super::units::{
    convert_value, divide_units, format_unit_value, lookup_currency, lookup_unit, multiply_units,
    parse_compound_unit, power_unit, Unit,
};

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Currency(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Percent,
    Bang,
    LParen,
    RParen,
    Comma,
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Number(f64),
    Percent(f64),
    Quantity { value: f64, unit: Unit },
}

impl Value {
    fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(value) => Some(*value),
            Value::Percent(value) => Some(*value / 100.0),
            Value::Quantity { value, unit } if unit.is_dimensionless() => Some(*value),
            _ => None,
        }
    }

    fn as_quantity(self) -> Option<(f64, Unit)> {
        match self {
            Value::Number(value) => Some((value, Unit::scalar())),
            Value::Percent(value) => Some((value / 100.0, Unit::scalar())),
            Value::Quantity { value, unit } => Some((value, unit)),
        }
    }

    fn is_percent(&self) -> bool {
        matches!(self, Value::Percent(_))
    }
}

const CURRENCY_SYMBOLS: &[&str] = &[
    "CLP$", "COL$", "MOP$", "Bds$", "CN¥", "US$", "CA$", "AU$", "AR$", "HK$", "NT$", "MX$",
    "NZ$", "RD$", "TT$", "BZ$", "EC$", "FJ$", "WS$", "SI$", "C$", "A$", "R$", "S$", "J$", "T$",
    "B$", "£", "€", "¥", "₹", "₽", "₩", "₺", "₴", "₦", "₱", "฿", "₫", "₪", "₡", "₿", "Ξ",
    "Ł", "Ð", "¢", "$",
];

fn is_operator_word(word: &str) -> bool {
    matches!(
        word,
        "plus"
            | "minus"
            | "times"
            | "multiplied"
            | "divided"
            | "by"
            | "over"
            | "mod"
            | "modulo"
            | "of"
            | "per"
            | "power"
            | "to"
            | "the"
            | "into"
            | "as"
            | "off"
            | "on"
            | "at"
            | "for"
            | "until"
            | "since"
            | "ago"
            | "nearest"
            | "base"
            | "fraction"
            | "improper"
            | "mixed"
            | "what"
            | "split"
            | "compounded"
            | "vat"
            | "tip"
            | "decrease"
            | "increase"
            | "from"
            | "and"
            | "x"
    )
}

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch.is_whitespace() {
            index += 1;
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && chars.get(index + 1).is_some_and(|next| next.is_ascii_digit())) {
            let start = index;
            let mut seen_exponent = false;
            while index < chars.len() {
                let current = chars[index];
                if current.is_ascii_digit() || current == '.' || current == ',' || current == '_' {
                    index += 1;
                } else if (current == 'e' || current == 'E') && !seen_exponent {
                    let next = chars.get(index + 1).copied();
                    let after_sign = if matches!(next, Some('+') | Some('-')) {
                        chars.get(index + 2).copied()
                    } else {
                        next
                    };
                    if after_sign.is_some_and(|digit| digit.is_ascii_digit()) {
                        seen_exponent = true;
                        index += 1;
                        if matches!(chars.get(index), Some('+') | Some('-')) {
                            index += 1;
                        }
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            let text: String = chars[start..index].iter().collect();
            let mut value = parse_number_text(&text)?;
            if chars.get(index) == Some(&'k')
                && !chars
                    .get(index + 1)
                    .is_some_and(|next| next.is_alphabetic() || next.is_ascii_digit())
            {
                value *= 1000.0;
                index += 1;
            }
            tokens.push(Token::Number(value));
            continue;
        }
        let remaining: String = chars[index..].iter().collect();
        let remaining_lower = remaining.to_lowercase();
        if let Some(symbol) = CURRENCY_SYMBOLS
            .iter()
            .find(|symbol| remaining_lower.starts_with(&symbol.to_lowercase()))
        {
            tokens.push(Token::Currency((*symbol).to_string()));
            index += symbol.chars().count();
            continue;
        }
        if ch.is_alphabetic()
            || matches!(ch, '_' | '°' | 'µ' | '′' | '″' | '\'' | '"')
        {
            let start = index;
            while index < chars.len() {
                let current = chars[index];
                if current.is_alphabetic()
                    || matches!(current, '_' | '°' | 'µ' | '′' | '″' | '\'' | '"')
                {
                    index += 1;
                } else {
                    break;
                }
            }
            let mut ident: String = chars[start..index].iter().collect();
            let digit_start = index;
            while index < chars.len() && chars[index].is_ascii_digit() {
                index += 1;
            }
            if index > digit_start {
                let candidate: String = chars[start..index].iter().collect();
                if lookup_unit(&candidate).is_some() {
                    ident = candidate;
                } else {
                    index = digit_start;
                }
            }
            tokens.push(Token::Ident(ident));
            continue;
        }
        match ch {
            '+' => {
                tokens.push(Token::Plus);
                index += 1;
            }
            '-' | '−' => {
                tokens.push(Token::Minus);
                index += 1;
            }
            '*' => {
                if chars.get(index + 1) == Some(&'*') {
                    tokens.push(Token::Caret);
                    index += 2;
                } else {
                    tokens.push(Token::Star);
                    index += 1;
                }
            }
            '×' | '·' => {
                tokens.push(Token::Star);
                index += 1;
            }
            '/' | '÷' => {
                tokens.push(Token::Slash);
                index += 1;
            }
            '^' => {
                tokens.push(Token::Caret);
                index += 1;
            }
            '%' => {
                tokens.push(Token::Percent);
                index += 1;
            }
            '!' => {
                tokens.push(Token::Bang);
                index += 1;
            }
            '(' => {
                tokens.push(Token::LParen);
                index += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                index += 1;
            }
            ',' => {
                tokens.push(Token::Comma);
                index += 1;
            }
            '²' => {
                tokens.push(Token::Caret);
                tokens.push(Token::Number(2.0));
                index += 1;
            }
            '³' => {
                tokens.push(Token::Caret);
                tokens.push(Token::Number(3.0));
                index += 1;
            }
            _ => return None,
        }
    }
    Some(tokens)
}

fn parse_number_text(text: &str) -> Option<f64> {
    let cleaned = text.replace('_', "");
    if cleaned.is_empty() {
        return None;
    }
    if cleaned.contains('e') || cleaned.contains('E') {
        return cleaned.replace(',', ".").parse::<f64>().ok();
    }
    let dots = cleaned.matches('.').count();
    let commas = cleaned.matches(',').count();
    let normalized = if dots > 0 && commas > 0 {
        let last_dot = cleaned.rfind('.').unwrap();
        let last_comma = cleaned.rfind(',').unwrap();
        if last_dot > last_comma {
            cleaned.replace(',', "")
        } else {
            cleaned.replace('.', "").replace(',', ".")
        }
    } else if dots > 0 {
        if dots > 1 {
            let last = cleaned.rfind('.').unwrap();
            let mut out = String::new();
            for (index, ch) in cleaned.chars().enumerate() {
                if ch == '.' && index != last {
                    continue;
                }
                out.push(ch);
            }
            out
        } else {
            cleaned
        }
    } else if commas > 0 {
        if commas > 1 {
            let last = cleaned.rfind(',').unwrap();
            let mut out = String::new();
            for (index, ch) in cleaned.chars().enumerate() {
                if ch == ',' && index != last {
                    continue;
                }
                out.push(if ch == ',' { '.' } else { ch });
            }
            out
        } else {
            let last = cleaned.rfind(',').unwrap();
            let after = cleaned.len() - last - 1;
            if after == 3 && last > 0 {
                cleaned.replace(',', "")
            } else {
                cleaned.replace(',', ".")
            }
        }
    } else {
        cleaned
    };
    normalized.parse::<f64>().ok()
}

struct Parser<'a> {
    tokens: Vec<Token>,
    pos: usize,
    rates: &'a CurrencyRates,
    prefer_currency: bool,
    had_operation: bool,
}

impl<'a> Parser<'a> {
    fn new(
        tokens: Vec<Token>,
        rates: &'a CurrencyRates,
        prefer_currency: bool,
    ) -> Self {
        Self {
            tokens,
            pos: 0,
            rates,
            prefer_currency,
            had_operation: false,
        }
    }

    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.pos).cloned()
    }

    fn peek_at(&self, offset: usize) -> Option<Token> {
        self.tokens.get(self.pos + offset).cloned()
    }

    fn advance(&mut self) -> Option<Token> {
        let token = self.peek()?;
        self.pos += 1;
        Some(token)
    }

    fn peek_ident_lower(&self, offset: usize) -> Option<String> {
        match self.peek_at(offset) {
            Some(Token::Ident(word)) => Some(word.to_lowercase()),
            _ => None,
        }
    }

    fn expect_ident(&mut self, expected: &str) -> Option<()> {
        let word = self.peek_ident_lower(0)?;
        if word == expected {
            self.advance();
            Some(())
        } else {
            None
        }
    }

    fn parse_expression(&mut self) -> Option<Value> {
        let mut left = self.parse_term()?;
        loop {
            let subtract = match self.peek() {
                Some(Token::Plus) => {
                    self.advance();
                    false
                }
                Some(Token::Minus) => {
                    self.advance();
                    true
                }
                Some(Token::Ident(word)) if word.eq_ignore_ascii_case("plus") => {
                    self.advance();
                    false
                }
                Some(Token::Ident(word)) if word.eq_ignore_ascii_case("minus") => {
                    self.advance();
                    true
                }
                _ => break,
            };
            let right = self.parse_term()?;
            left = self.add(left, right, subtract)?;
            self.had_operation = true;
        }
        Some(left)
    }

    fn parse_term(&mut self) -> Option<Value> {
        let mut left = self.parse_unary()?;
        loop {
            let token = match self.peek() {
                Some(token) => token,
                None => break,
            };
            match token {
                Token::Star => {
                    self.advance();
                    let right = self.parse_unary()?;
                    left = self.mul(left, right)?;
                    self.had_operation = true;
                }
                Token::Slash => {
                    self.advance();
                    let right = self.parse_unary()?;
                    left = self.div(left, right)?;
                    self.had_operation = true;
                }
                Token::Ident(word) => {
                    let lower = word.to_lowercase();
                    match lower.as_str() {
                        "times" | "x" => {
                            self.advance();
                            let right = self.parse_unary()?;
                            left = self.mul(left, right)?;
                            self.had_operation = true;
                        }
                        "multiplied" => {
                            self.advance();
                            self.expect_ident("by")?;
                            let right = self.parse_unary()?;
                            left = self.mul(left, right)?;
                            self.had_operation = true;
                        }
                        "divided" => {
                            self.advance();
                            self.expect_ident("by")?;
                            let right = self.parse_unary()?;
                            left = self.div(left, right)?;
                            self.had_operation = true;
                        }
                        "over" | "per" => {
                            self.advance();
                            let right = self.parse_unary()?;
                            left = self.div(left, right)?;
                            self.had_operation = true;
                        }
                        "mod" | "modulo" => {
                            self.advance();
                            let right = self.parse_unary()?;
                            left = self.modulo(left, right)?;
                            self.had_operation = true;
                        }
                        "of" => {
                            self.advance();
                            let right = self.parse_unary()?;
                            left = self.percent_of(left, right)?;
                            self.had_operation = true;
                        }
                        _ => break,
                    }
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_unary(&mut self) -> Option<Value> {
        match self.peek()? {
            Token::Minus => {
                self.advance();
                let value = self.parse_unary()?;
                Some(negate(value))
            }
            Token::Plus => {
                self.advance();
                self.parse_unary()
            }
            _ => self.parse_implicit(),
        }
    }

    fn parse_implicit(&mut self) -> Option<Value> {
        let mut left = self.parse_power()?;
        loop {
            match self.peek() {
                Some(Token::Ident(word)) => {
                    let lower = word.to_lowercase();
                    if is_operator_word(&lower) {
                        break;
                    }
                    let bare_unit = lookup_unit(&word).is_some();
                    let right = self.parse_power()?;
                    left = self.mul(left, right)?;
                    if !bare_unit {
                        self.had_operation = true;
                    }
                }
                Some(Token::Number(_)) | Some(Token::Currency(_)) | Some(Token::LParen) => {
                    let right = self.parse_power()?;
                    left = self.mul(left, right)?;
                    self.had_operation = true;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_power(&mut self) -> Option<Value> {
        let base = self.parse_postfix()?;
        let is_power = match self.peek() {
            Some(Token::Caret) => {
                self.advance();
                true
            }
            Some(Token::Ident(word)) if word.eq_ignore_ascii_case("power") => {
                self.advance();
                true
            }
            Some(Token::Ident(word)) if word.eq_ignore_ascii_case("to") => {
                if self.peek_ident_lower(1).as_deref() == Some("the")
                    && self.peek_ident_lower(2).as_deref() == Some("power")
                    && self.peek_ident_lower(3).as_deref() == Some("of")
                {
                    self.advance();
                    self.advance();
                    self.advance();
                    self.advance();
                    true
                } else {
                    false
                }
            }
            _ => false,
        };
        if is_power {
            let exponent = self.parse_unary()?;
            self.had_operation = true;
            self.power(base, exponent)
        } else {
            Some(base)
        }
    }

    fn parse_postfix(&mut self) -> Option<Value> {
        let mut value = self.parse_primary()?;
        loop {
            match self.peek() {
                Some(Token::Percent) => {
                    self.advance();
                    value = match value {
                        Value::Number(number) => Value::Percent(number),
                        Value::Percent(percent) => Value::Percent(percent),
                        Value::Quantity { value, unit } if unit.is_dimensionless() => {
                            Value::Percent(value)
                        }
                        _ => return None,
                    };
                }
                Some(Token::Bang) => {
                    self.advance();
                    let number = value.as_number()?;
                    if number < 0.0 || number.fract() != 0.0 || number > 170.0 {
                        return None;
                    }
                    value = Value::Number(factorial(number as u32));
                    self.had_operation = true;
                }
                _ => break,
            }
        }
        Some(value)
    }

    fn parse_primary(&mut self) -> Option<Value> {
        match self.advance()? {
            Token::Number(number) => Some(Value::Number(number)),
            Token::Currency(symbol) => {
                let unit = lookup_currency(&symbol)?;
                let inner = self.parse_unary()?;
                match inner {
                    Value::Number(number) => Some(Value::Quantity {
                        value: number,
                        unit,
                    }),
                    Value::Quantity { value, unit: inner_unit } if inner_unit.is_dimensionless() => {
                        Some(Value::Quantity { value, unit })
                    }
                    _ => None,
                }
            }
            Token::Ident(word) => {
                let lower = word.to_lowercase();
                if lower == "square"
                    && self.peek_ident_lower(0).as_deref() == Some("root")
                    && self.peek_ident_lower(1).as_deref() == Some("of")
                {
                    self.advance();
                    self.advance();
                    let argument = self.parse_power()?;
                    self.had_operation = true;
                    return self.apply_function("sqrt", vec![argument]);
                }
                if lower == "cube"
                    && self.peek_ident_lower(0).as_deref() == Some("root")
                    && self.peek_ident_lower(1).as_deref() == Some("of")
                {
                    self.advance();
                    self.advance();
                    let argument = self.parse_power()?;
                    self.had_operation = true;
                    return self.apply_function("cbrt", vec![argument]);
                }
                if is_function(&lower) {
                    let arguments = if matches!(self.peek(), Some(Token::LParen)) {
                        self.advance();
                        let mut arguments = Vec::new();
                        if matches!(self.peek(), Some(Token::RParen)) {
                            self.advance();
                        } else {
                            loop {
                                arguments.push(self.parse_expression()?);
                                match self.peek() {
                                    Some(Token::Comma) => {
                                        self.advance();
                                    }
                                    Some(Token::RParen) => {
                                        self.advance();
                                        break;
                                    }
                                    _ => return None,
                                }
                            }
                        }
                        arguments
                    } else {
                        vec![self.parse_unary()?]
                    };
                    self.had_operation = true;
                    return self.apply_function(&lower, arguments);
                }
                if let Some(constant) = constant_value(&lower) {
                    return Some(Value::Number(constant));
                }
                let unit = if self.prefer_currency && matches!(lower.as_str(), "pound" | "pounds") {
                    lookup_currency("gbp")
                } else {
                    lookup_unit(&word)
                };
                if let Some(unit) = unit {
                    return Some(Value::Quantity { value: 1.0, unit });
                }
                None
            }
            Token::LParen => {
                let value = self.parse_expression()?;
                match self.advance()? {
                    Token::RParen => Some(value),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn add(&self, left: Value, right: Value, subtract: bool) -> Option<Value> {
        if let Value::Percent(percent) = right {
            if !left.is_percent() {
                let factor = if subtract {
                    1.0 - percent / 100.0
                } else {
                    1.0 + percent / 100.0
                };
                return Some(scale(left, factor));
            }
        }
        let left = match left {
            Value::Percent(percent) => Value::Number(percent / 100.0),
            other => other,
        };
        let right = match right {
            Value::Percent(percent) => Value::Number(percent / 100.0),
            other => other,
        };
        match (left, right) {
            (Value::Number(a), Value::Number(b)) => {
                Some(Value::Number(if subtract { a - b } else { a + b }))
            }
            (Value::Quantity { value, unit }, Value::Number(b)) => {
                if b == 0.0 {
                    Some(Value::Quantity { value, unit })
                } else {
                    None
                }
            }
            (Value::Number(a), Value::Quantity { value, unit }) => {
                if a == 0.0 {
                    Some(Value::Quantity { value, unit })
                } else {
                    None
                }
            }
            (
                Value::Quantity {
                    value: left_value,
                    unit: left_unit,
                },
                Value::Quantity {
                    value: right_value,
                    unit: right_unit,
                },
            ) => {
                let (converted, _) =
                    convert_value(right_value, &right_unit, &left_unit, self.rates)?;
                let result = if subtract {
                    left_value - converted
                } else {
                    left_value + converted
                };
                Some(Value::Quantity {
                    value: result,
                    unit: left_unit,
                })
            }
            _ => None,
        }
    }

    fn mul(&self, left: Value, right: Value) -> Option<Value> {
        let left = match left {
            Value::Percent(percent) => Value::Number(percent / 100.0),
            other => other,
        };
        let right = match right {
            Value::Percent(percent) => Value::Number(percent / 100.0),
            other => other,
        };
        match (left, right) {
            (Value::Number(a), Value::Number(b)) => Some(Value::Number(a * b)),
            (Value::Quantity { value, unit }, Value::Number(b)) => Some(Value::Quantity {
                value: value * b,
                unit,
            }),
            (Value::Number(a), Value::Quantity { value, unit }) => Some(Value::Quantity {
                value: a * value,
                unit,
            }),
            (
                Value::Quantity {
                    value: left_value,
                    unit: left_unit,
                },
                Value::Quantity {
                    value: right_value,
                    unit: right_unit,
                },
            ) => {
                let (right_value, right_unit) = self.align_currency(right_value, right_unit, &left_unit)?;
                let unit = multiply_units(&left_unit, &right_unit)?;
                if unit.is_dimensionless() {
                    let base = left_value * left_unit.factor * right_value * right_unit.factor;
                    Some(Value::Number(base))
                } else {
                    Some(Value::Quantity {
                        value: left_value * right_value,
                        unit,
                    })
                }
            }
            _ => None,
        }
    }

    fn div(&self, left: Value, right: Value) -> Option<Value> {
        let left = match left {
            Value::Percent(percent) => Value::Number(percent / 100.0),
            other => other,
        };
        let right = match right {
            Value::Percent(percent) => Value::Number(percent / 100.0),
            other => other,
        };
        match (left, right) {
            (Value::Number(a), Value::Number(b)) => {
                if b == 0.0 {
                    None
                } else {
                    Some(Value::Number(a / b))
                }
            }
            (Value::Quantity { value, unit }, Value::Number(b)) => {
                if b == 0.0 {
                    None
                } else {
                    Some(Value::Quantity {
                        value: value / b,
                        unit,
                    })
                }
            }
            (Value::Number(a), Value::Quantity { value, unit }) => {
                if value == 0.0 {
                    return None;
                }
                let result_unit = divide_units(&Unit::scalar(), &unit)?;
                if result_unit.is_dimensionless() {
                    Some(Value::Number(a / value))
                } else {
                    Some(Value::Quantity {
                        value: a / value,
                        unit: result_unit,
                    })
                }
            }
            (
                Value::Quantity {
                    value: left_value,
                    unit: left_unit,
                },
                Value::Quantity {
                    value: right_value,
                    unit: right_unit,
                },
            ) => {
                let (right_value, right_unit) = self.align_currency(right_value, right_unit, &left_unit)?;
                if right_value == 0.0 {
                    return None;
                }
                let result_unit = divide_units(&left_unit, &right_unit)?;
                if result_unit.is_dimensionless() {
                    let base = (left_value * left_unit.factor) / (right_value * right_unit.factor);
                    Some(Value::Number(base))
                } else {
                    Some(Value::Quantity {
                        value: left_value / right_value,
                        unit: result_unit,
                    })
                }
            }
            _ => None,
        }
    }

    fn align_currency(
        &self,
        value: f64,
        unit: Unit,
        target: &Unit,
    ) -> Option<(f64, Unit)> {
        match (unit.currency_code(), target.currency_code()) {
            (Some(from), Some(to)) if from != to => {
                let rate = self.rates.rate(from, to)?;
                let mut converted = unit.clone();
                converted.currency = Some(to.to_string());
                if let Some(symbol) = super::units::currency_symbol(to) {
                    converted.symbol = symbol.to_string();
                }
                Some((value * rate, converted))
            }
            _ => Some((value, unit)),
        }
    }

    fn modulo(&self, left: Value, right: Value) -> Option<Value> {
        let (left_value, left_unit) = left.as_quantity()?;
        let (right_value, right_unit) = right.as_quantity()?;
        if left_unit.is_dimensionless() && right_unit.is_dimensionless() {
            if right_value == 0.0 {
                return None;
            }
            return Some(Value::Number(left_value % right_value));
        }
        let (converted, _) = convert_value(right_value, &right_unit, &left_unit, self.rates)?;
        if converted == 0.0 {
            return None;
        }
        Some(Value::Quantity {
            value: left_value % converted,
            unit: left_unit,
        })
    }

    fn percent_of(&self, left: Value, right: Value) -> Option<Value> {
        match left {
            Value::Percent(percent) => Some(scale(right, percent / 100.0)),
            Value::Number(percent) if right.is_percent() => {
                let Value::Percent(right_percent) = right else {
                    return None;
                };
                Some(Value::Number(percent * right_percent / 100.0))
            }
            other => self.mul(other, right),
        }
    }

    fn power(&self, base: Value, exponent: Value) -> Option<Value> {
        let exponent = exponent.as_number()?;
        match base {
            Value::Number(number) => Some(Value::Number(number.powf(exponent))),
            Value::Percent(percent) => {
                Some(Value::Number((percent / 100.0).powf(exponent)))
            }
            Value::Quantity { value, unit } => {
                if unit.is_dimensionless() {
                    return Some(Value::Number(value.powf(exponent)));
                }
                if exponent.fract() != 0.0 || exponent.abs() > 20.0 {
                    return None;
                }
                let unit = power_unit(&unit, exponent as i32)?;
                Some(Value::Quantity {
                    value: value.powf(exponent),
                    unit,
                })
            }
        }
    }

    fn apply_function(&self, name: &str, arguments: Vec<Value>) -> Option<Value> {
        match name {
            "sqrt" => {
                let argument = arguments.into_iter().next()?;
                match argument {
                    Value::Quantity { value, unit } if !unit.is_dimensionless() => {
                        if unit.dims.iter().any(|exponent| exponent % 2 != 0) {
                            return None;
                        }
                        let mut dims = unit.dims;
                        for exponent in &mut dims {
                            *exponent /= 2;
                        }
                        let result_unit = Unit {
                            dims,
                            factor: unit.factor.sqrt(),
                            currency: None,
                            symbol: format!("sqrt({})", unit.symbol),
                            temperature: None,
                        };
                        Some(Value::Quantity {
                            value: value.sqrt(),
                            unit: result_unit,
                        })
                    }
                    other => Some(Value::Number(other.as_number()?.sqrt())),
                }
            }
            "cbrt" => {
                let argument = arguments.into_iter().next()?;
                match argument {
                    Value::Quantity { value, unit } if !unit.is_dimensionless() => {
                        if unit.dims.iter().any(|exponent| exponent % 3 != 0) {
                            return None;
                        }
                        let mut dims = unit.dims;
                        for exponent in &mut dims {
                            *exponent /= 3;
                        }
                        let result_unit = Unit {
                            dims,
                            factor: unit.factor.cbrt(),
                            currency: None,
                            symbol: format!("cbrt({})", unit.symbol),
                            temperature: None,
                        };
                        Some(Value::Quantity {
                            value: value.cbrt(),
                            unit: result_unit,
                        })
                    }
                    other => Some(Value::Number(other.as_number()?.cbrt())),
                }
            }
            "sin" | "cos" | "tan" | "cot" | "sec" | "csc" => {
                let argument = arguments.into_iter().next()?;
                let radians = angle_radians(argument)?;
                let result = match name {
                    "sin" => radians.sin(),
                    "cos" => radians.cos(),
                    "tan" => radians.tan(),
                    "cot" => 1.0 / radians.tan(),
                    "sec" => 1.0 / radians.cos(),
                    "csc" => 1.0 / radians.sin(),
                    _ => unreachable!(),
                };
                Some(Value::Number(result))
            }
            "asin" | "acos" | "atan" => {
                let argument = arguments.into_iter().next()?.as_number()?;
                let result = match name {
                    "asin" => argument.asin(),
                    "acos" => argument.acos(),
                    "atan" => argument.atan(),
                    _ => unreachable!(),
                };
                Some(Value::Number(result))
            }
            "sinh" | "cosh" | "tanh" | "asinh" | "acosh" | "atanh" => {
                let argument = arguments.into_iter().next()?.as_number()?;
                let result = match name {
                    "sinh" => argument.sinh(),
                    "cosh" => argument.cosh(),
                    "tanh" => argument.tanh(),
                    "asinh" => argument.asinh(),
                    "acosh" => argument.acosh(),
                    "atanh" => argument.atanh(),
                    _ => unreachable!(),
                };
                Some(Value::Number(result))
            }
            "log" | "log10" => {
                let argument = arguments.into_iter().next()?.as_number()?;
                Some(Value::Number(argument.log10()))
            }
            "ln" => {
                let argument = arguments.into_iter().next()?.as_number()?;
                Some(Value::Number(argument.ln()))
            }
            "log2" => {
                let argument = arguments.into_iter().next()?.as_number()?;
                Some(Value::Number(argument.log2()))
            }
            "exp" => {
                let argument = arguments.into_iter().next()?.as_number()?;
                Some(Value::Number(argument.exp()))
            }
            "abs" => {
                let argument = arguments.into_iter().next()?;
                Some(match argument {
                    Value::Number(number) => Value::Number(number.abs()),
                    Value::Percent(percent) => Value::Percent(percent.abs()),
                    Value::Quantity { value, unit } => Value::Quantity {
                        value: value.abs(),
                        unit,
                    },
                })
            }
            "floor" | "ceil" => {
                let argument = arguments.into_iter().next()?;
                let apply = |value: f64| {
                    if name == "floor" {
                        value.floor()
                    } else {
                        value.ceil()
                    }
                };
                Some(match argument {
                    Value::Number(number) => Value::Number(apply(number)),
                    Value::Percent(percent) => Value::Percent(apply(percent)),
                    Value::Quantity { value, unit } => Value::Quantity {
                        value: apply(value),
                        unit,
                    },
                })
            }
            "round" => {
                let mut arguments = arguments.into_iter();
                let value = arguments.next()?;
                let digits = arguments
                    .next()
                    .and_then(|value| value.as_number())
                    .unwrap_or(0.0) as i32;
                let factor = 10f64.powi(digits);
                let round = |value: f64| (value * factor).round() / factor;
                Some(match value {
                    Value::Number(number) => Value::Number(round(number)),
                    Value::Percent(percent) => Value::Percent(round(percent)),
                    Value::Quantity { value, unit } => Value::Quantity {
                        value: round(value),
                        unit,
                    },
                })
            }
            "min" | "max" | "sum" => {
                if arguments.is_empty() {
                    return None;
                }
                let mut iter = arguments.into_iter();
                let first = iter.next()?;
                let (mut acc, unit) = first.as_quantity()?;
                for argument in iter {
                    let (value, argument_unit) = argument.as_quantity()?;
                    let (converted, _) = convert_value(value, &argument_unit, &unit, self.rates)?;
                    acc = match name {
                        "min" => acc.min(converted),
                        "max" => acc.max(converted),
                        _ => acc + converted,
                    };
                }
                if unit.is_dimensionless() {
                    Some(Value::Number(acc))
                } else {
                    Some(Value::Quantity { value: acc, unit })
                }
            }
            "gcd" | "lcm" => {
                let mut iter = arguments.into_iter();
                let mut acc = iter.next()?.as_number()?.round() as i64;
                for argument in iter {
                    let value = argument.as_number()?.round() as i64;
                    acc = if name == "gcd" {
                        gcd_i64(acc, value)
                    } else if acc == 0 || value == 0 {
                        0
                    } else {
                        (acc / gcd_i64(acc, value) * value).abs()
                    };
                }
                Some(Value::Number(acc as f64))
            }
            "pow" => {
                let mut iter = arguments.into_iter();
                let base = iter.next()?;
                let exponent = iter.next()?;
                self.power(base, exponent)
            }
            "fact" => {
                let number = arguments.into_iter().next()?.as_number()?;
                if number < 0.0 || number.fract() != 0.0 || number > 170.0 {
                    return None;
                }
                Some(Value::Number(factorial(number as u32)))
            }
            "sign" => {
                let number = arguments.into_iter().next()?.as_number()?;
                Some(Value::Number(if number > 0.0 {
                    1.0
                } else if number < 0.0 {
                    -1.0
                } else {
                    0.0
                }))
            }
            "hypot" => {
                let mut iter = arguments.into_iter();
                let a = iter.next()?.as_number()?;
                let b = iter.next()?.as_number()?;
                Some(Value::Number(a.hypot(b)))
            }
            "deg" => {
                let number = arguments.into_iter().next()?.as_number()?;
                Some(Value::Number(number.to_degrees()))
            }
            "rad" => {
                let number = arguments.into_iter().next()?.as_number()?;
                Some(Value::Number(number.to_radians()))
            }
            _ => None,
        }
    }
}

fn is_function(name: &str) -> bool {
    matches!(
        name,
        "sqrt"
            | "cbrt"
            | "sin"
            | "cos"
            | "tan"
            | "cot"
            | "sec"
            | "csc"
            | "asin"
            | "acos"
            | "atan"
            | "sinh"
            | "cosh"
            | "tanh"
            | "asinh"
            | "acosh"
            | "atanh"
            | "log"
            | "log10"
            | "ln"
            | "log2"
            | "exp"
            | "abs"
            | "round"
            | "floor"
            | "ceil"
            | "min"
            | "max"
            | "sum"
            | "gcd"
            | "lcm"
            | "pow"
            | "fact"
            | "sign"
            | "hypot"
            | "deg"
            | "rad"
    )
}

fn constant_value(name: &str) -> Option<f64> {
    match name {
        "pi" | "π" => Some(std::f64::consts::PI),
        "e" => Some(std::f64::consts::E),
        "tau" | "τ" => Some(std::f64::consts::TAU),
        "phi" | "φ" => Some(1.618033988749895),
        _ => None,
    }
}

fn angle_radians(value: Value) -> Option<f64> {
    match value {
        Value::Number(number) => Some(number),
        Value::Percent(percent) => Some(percent / 100.0),
        Value::Quantity { value, unit } => {
            if unit.is_dimensionless() {
                Some(value)
            } else if unit.dims[super::units::ANGLE] == 1
                && unit
                    .dims
                    .iter()
                    .enumerate()
                    .all(|(index, exponent)| index == super::units::ANGLE || *exponent == 0)
            {
                Some(value * unit.factor)
            } else {
                None
            }
        }
    }
}

fn negate(value: Value) -> Value {
    match value {
        Value::Number(number) => Value::Number(-number),
        Value::Percent(percent) => Value::Percent(-percent),
        Value::Quantity { value, unit } => Value::Quantity {
            value: -value,
            unit,
        },
    }
}

fn scale(value: Value, factor: f64) -> Value {
    match value {
        Value::Number(number) => Value::Number(number * factor),
        Value::Percent(percent) => Value::Percent(percent * factor),
        Value::Quantity { value, unit } => Value::Quantity {
            value: value * factor,
            unit,
        },
    }
}

fn factorial(value: u32) -> f64 {
    let mut result = 1.0;
    for number in 2..=value {
        result *= number as f64;
    }
    result
}

fn gcd_i64(mut a: i64, mut b: i64) -> i64 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let remainder = a % b;
        a = b;
        b = remainder;
    }
    a
}

fn eval_expr(
    input: &str,
    rates: &CurrencyRates,
    _format: NumberFormat,
    prefer_currency: bool,
) -> Option<Value> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return None;
    }
    let mut parser = Parser::new(tokens, rates, prefer_currency);
    let value = parser.parse_expression()?;
    if parser.pos != parser.tokens.len() {
        return None;
    }
    Some(value)
}

fn eval_expression_with_operation(
    input: &str,
    rates: &CurrencyRates,
    _format: NumberFormat,
) -> Option<Value> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return None;
    }
    let mut parser = Parser::new(tokens, rates, false);
    let value = parser.parse_expression()?;
    if parser.pos != parser.tokens.len() || !parser.had_operation {
        return None;
    }
    Some(value)
}

fn parse_unit_target(input: &str, rates: &CurrencyRates) -> Option<Unit> {
    if let Some(unit) = parse_compound_unit(input) {
        return Some(unit);
    }
    let value = eval_expr(input, rates, NumberFormat::DOT_COMMA, true)?;
    match value {
        Value::Quantity { value, unit } if (value - 1.0).abs() < 1e-9 => Some(unit),
        _ => None,
    }
}

fn format_value(value: &Value, format: NumberFormat) -> String {
    match value {
        Value::Number(number) => format_number(*number, format),
        Value::Percent(percent) => format_percent(*percent, format),
        Value::Quantity { value, unit } => format_unit_value(*value, unit, format),
    }
}

fn raw_value(value: &Value, format: NumberFormat) -> String {
    match value {
        Value::Number(number) => format_number(*number, format),
        Value::Percent(percent) => format_number(*percent, format),
        Value::Quantity { value, .. } => format_number(*value, format),
    }
}

fn value_kind(value: &Value) -> CalcKind {
    match value {
        Value::Quantity { unit, .. } if unit.currency.is_some() => CalcKind::Currency,
        Value::Percent(_) => CalcKind::Percentage,
        _ => CalcKind::Math,
    }
}

fn value_can_chain(value: &Value) -> bool {
    !matches!(value, Value::Percent(_))
}

pub fn evaluate_query(
    query: &str,
    now: f64,
    format: NumberFormat,
    rates: &CurrencyRates,
    local_tz: TimeZone,
) -> Option<CalcResult> {
    let trimmed = query.trim();
    let expression = trimmed.strip_prefix('=').unwrap_or(trimmed).trim();
    if expression.is_empty() {
        return None;
    }
    let normalized = collapse_whitespace(expression);
    let lower = normalized.to_lowercase();

    if let Some(ctx) = DateTimeContext::new(now, local_tz) {
        if let Some(answer) = evaluate_datetime(&normalized, &ctx, format) {
            return Some(CalcResult {
                expression: expression.to_string(),
                answer: answer.answer,
                raw: answer.raw,
                kind: answer.kind,
                swap_query: None,
                can_chain: answer.can_chain,
            });
        }
    }

    if let Some(result) = evaluate_timespan(&normalized, &lower, format) {
        return Some(result);
    }
    if let Some(result) = evaluate_percentage_phrases(&normalized, &lower, format, rates) {
        return Some(result);
    }
    if let Some(result) = evaluate_conversion(&normalized, &lower, format, rates) {
        return Some(result);
    }
    if let Some(value) = eval_expression_with_operation(&normalized, rates, format) {

        let answer = format_value(&value, format);
        let raw = raw_value(&value, format);
        let kind = value_kind(&value);
        let can_chain = value_can_chain(&value);
        return Some(CalcResult {
            expression: expression.to_string(),
            answer,
            raw,
            kind,
            swap_query: None,
            can_chain,
        });
    }
    None
}

fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn evaluate_timespan(
    normalized: &str,
    lower: &str,
    format: NumberFormat,
) -> Option<CalcResult> {
    let suffixes = [
        " to timespan",
        " in timespan",
        " as timespan",
        " to mixed",
        " as mixed",
    ];
    let suffix = suffixes.iter().find(|suffix| lower.ends_with(**suffix))?;
    let prefix = &normalized[..normalized.len() - suffix.len()];
    let seconds = parse_duration(prefix)?;
    let answer = format_timespan(seconds);
    Some(CalcResult {
        expression: normalized.to_string(),
        answer: answer.clone(),
        raw: format_number(seconds, format),
        kind: CalcKind::Timespan,
        swap_query: None,
        can_chain: false,
    })
}

fn evaluate_percentage_phrases(
    normalized: &str,
    lower: &str,
    format: NumberFormat,
    rates: &CurrencyRates,
) -> Option<CalcResult> {
    if let Some(result) = evaluate_percent_of(normalized, lower, format, rates) {
        return Some(result);
    }
    if let Some(result) = evaluate_percent_change(normalized, lower, format, rates) {
        return Some(result);
    }
    if let Some(result) = evaluate_ratio_percent(normalized, lower, format, rates) {
        return Some(result);
    }
    if let Some(result) = evaluate_fraction_phrase(normalized, lower, format, rates) {
        return Some(result);
    }
    if let Some(result) = evaluate_rounding_phrase(normalized, lower, format, rates) {
        return Some(result);
    }
    if let Some(result) = evaluate_base_phrase(normalized, lower, format, rates) {
        return Some(result);
    }
    if let Some(result) = evaluate_compound_interest(normalized, lower, format, rates) {
        return Some(result);
    }
    None
}

fn parse_percent_left(
    input: &str,
    rates: &CurrencyRates,
    format: NumberFormat,
) -> Option<f64> {
    let value = eval_expr(input.trim(), rates, format, false)?;
    match value {
        Value::Percent(percent) => Some(percent),
        Value::Number(number) => Some(number),
        _ => None,
    }
}

fn evaluate_percent_of(
    normalized: &str,
    lower: &str,
    format: NumberFormat,
    rates: &CurrencyRates,
) -> Option<CalcResult> {
    let index = lower.rfind(" of ")?;
    let left = &normalized[..index];
    let right = &normalized[index + 4..];
    if !left.trim_end().ends_with('%') && !left.to_lowercase().contains("percent") {
        return None;
    }
    let percent = parse_percent_left(left, rates, format)?;
    let value = eval_expr(right, rates, format, false)?;
    let result = scale(value, percent / 100.0);
    let answer = format_value(&result, format);
    let raw = raw_value(&result, format);
    Some(CalcResult {
        expression: normalized.to_string(),
        answer,
        raw,
        kind: value_kind(&result),
        swap_query: None,
        can_chain: value_can_chain(&result),
    })
}

fn evaluate_percent_change(
    normalized: &str,
    lower: &str,
    format: NumberFormat,
    rates: &CurrencyRates,
) -> Option<CalcResult> {
    let patterns: &[(&str, f64, bool)] = &[
        (" off ", -1.0, false),
        (" tip on ", 1.0, false),
        (" vat in ", 0.0, true),
        (" decrease from ", -1.0, false),
        (" increase from ", 1.0, false),
    ];
    for (pattern, direction, vat) in patterns {
        let Some(index) = lower.find(pattern) else {
            continue;
        };
        let left = &normalized[..index];
        let mut right = &normalized[index + pattern.len()..];
        let percent = parse_percent_left(left, rates, format)?;
        let mut split = None;
        if *pattern == " off " {
            if let Some(split_index) = right.to_lowercase().rfind(" split ") {
                let count = right[split_index + 7..].trim().parse::<f64>().ok()?;
                if count <= 0.0 {
                    return None;
                }
                split = Some(count);
                right = &right[..split_index];
            }
        }
        let value = eval_expr(right, rates, format, false)?;
        let result = if *vat {
            scale(value, percent / (100.0 + percent))
        } else {
            scale(value, 1.0 + direction * percent / 100.0)
        };
        let result = match split {
            Some(count) => scale(result, 1.0 / count),
            None => result,
        };
        let answer = format_value(&result, format);
        let raw = raw_value(&result, format);
        return Some(CalcResult {
            expression: normalized.to_string(),
            answer,
            raw,
            kind: value_kind(&result),
            swap_query: None,
            can_chain: value_can_chain(&result),
        });
    }
    None
}

fn evaluate_ratio_percent(
    normalized: &str,
    lower: &str,
    format: NumberFormat,
    rates: &CurrencyRates,
) -> Option<CalcResult> {
    for pattern in [" as % of ", " as percent of "] {
        if let Some(index) = lower.find(pattern) {
            let left = &normalized[..index];
            let right = &normalized[index + pattern.len()..];
            let left_value = eval_expr(left, rates, format, false)?;
            let right_value = eval_expr(right, rates, format, false)?;
            let ratio = divide_values(left_value, right_value, rates)?;
            let percent = ratio * 100.0;
            let answer = format_percent(percent, format);
            return Some(CalcResult {
                expression: normalized.to_string(),
                answer,
                raw: format_number(percent, format),
                kind: CalcKind::Percentage,
                swap_query: None,
                can_chain: false,
            });
        }
    }
    for suffix in [" is what %", " is what percent"] {
        if lower.ends_with(suffix) {
            let left = &normalized[..normalized.len() - suffix.len()];
            let value = eval_expr(left, rates, format, false)?;
            let number = value.as_number()?;
            let percent = number * 100.0;
            let answer = format_percent(percent, format);
            return Some(CalcResult {
                expression: normalized.to_string(),
                answer,
                raw: format_number(percent, format),
                kind: CalcKind::Percentage,
                swap_query: None,
                can_chain: false,
            });
        }
    }
    None
}

fn divide_values(left: Value, right: Value, rates: &CurrencyRates) -> Option<f64> {
    let (left_value, left_unit) = left.as_quantity()?;
    let (right_value, right_unit) = right.as_quantity()?;
    if right_value == 0.0 {
        return None;
    }
    if left_unit.is_dimensionless() && right_unit.is_dimensionless() {
        return Some(left_value / right_value);
    }
    let (converted, _) = convert_value(right_value, &right_unit, &left_unit, rates)?;
    if converted == 0.0 {
        return None;
    }
    Some(left_value / converted)
}

fn evaluate_fraction_phrase(
    normalized: &str,
    lower: &str,
    format: NumberFormat,
    rates: &CurrencyRates,
) -> Option<CalcResult> {
    let (suffix, improper) = if lower.ends_with(" as improper") {
        (" as improper", true)
    } else if lower.ends_with(" as mixed") {
        (" as mixed", false)
    } else if lower.ends_with(" as fraction") {
        (" as fraction", false)
    } else {
        return None;
    };
    let left = &normalized[..normalized.len() - suffix.len()];
    let value = eval_expr(left, rates, format, false)?;
    let number = value.as_number()?;
    let answer = format_fraction(number, improper)?;
    Some(CalcResult {
        expression: normalized.to_string(),
        answer,
        raw: format_number(number, format),
        kind: CalcKind::Math,
        swap_query: None,
        can_chain: false,
    })
}

fn evaluate_rounding_phrase(
    normalized: &str,
    lower: &str,
    format: NumberFormat,
    rates: &CurrencyRates,
) -> Option<CalcResult> {
    let index = lower.rfind(" to nearest ")?;
    let left = &normalized[..index];
    let place = lower[index + " to nearest ".len()..].trim();
    let digits = match place {
        "tenth" | "tenths" | "one decimal place" => 1,
        "hundredth" | "hundredths" | "two decimal places" => 2,
        "thousandth" | "thousandths" | "three decimal places" => 3,
        "whole" | "integer" | "unit" => 0,
        "ten" | "tens" => -1,
        "hundred" | "hundreds" => -2,
        "thousand" | "thousands" => -3,
        "million" | "millions" => -6,
        _ => return None,
    };
    let value = eval_expr(left, rates, format, false)?;
    let factor = 10f64.powi(digits);
    let rounded = match value {
        Value::Number(number) => Value::Number((number * factor).round() / factor),
        Value::Percent(percent) => Value::Percent((percent * factor).round() / factor),
        Value::Quantity { value, unit } => Value::Quantity {
            value: (value * factor).round() / factor,
            unit,
        },
    };
    let answer = format_value(&rounded, format);
    let raw = raw_value(&rounded, format);
    Some(CalcResult {
        expression: normalized.to_string(),
        answer,
        raw,
        kind: value_kind(&rounded),
        swap_query: None,
        can_chain: value_can_chain(&rounded),
    })
}

fn evaluate_base_phrase(
    normalized: &str,
    lower: &str,
    format: NumberFormat,
    rates: &CurrencyRates,
) -> Option<CalcResult> {
    let (left, base) = if let Some(index) = lower.rfind(" to base ") {
        let base = normalized[index + " to base ".len()..].trim().parse::<u32>().ok()?;
        (&normalized[..index], base)
    } else if lower.ends_with(" to hex") {
        (&normalized[..normalized.len() - " to hex".len()], 16)
    } else if lower.ends_with(" to hexadecimal") {
        (&normalized[..normalized.len() - " to hexadecimal".len()], 16)
    } else if lower.ends_with(" to binary") {
        (&normalized[..normalized.len() - " to binary".len()], 2)
    } else if lower.ends_with(" to octal") {
        (&normalized[..normalized.len() - " to octal".len()], 8)
    } else if lower.ends_with(" to decimal") {
        (&normalized[..normalized.len() - " to decimal".len()], 10)
    } else {
        return None;
    };
    let value = eval_expr(left, rates, format, false)?;
    let number = value.as_number()?;
    let answer = format_base(number, base)?;
    Some(CalcResult {
        expression: normalized.to_string(),
        answer: answer.clone(),
        raw: answer,
        kind: CalcKind::Math,
        swap_query: None,
        can_chain: false,
    })
}

fn evaluate_compound_interest(
    normalized: &str,
    lower: &str,
    format: NumberFormat,
    rates: &CurrencyRates,
) -> Option<CalcResult> {
    let at_index = lower.find(" at ")?;
    let for_index = lower.find(" for ")?;
    if for_index <= at_index {
        return None;
    }
    let amount_part = &normalized[..at_index];
    let rate_part = &normalized[at_index + 4..for_index];
    let rest = &normalized[for_index + 5..];
    let lower_rest = rest.to_lowercase();
    let years_index = lower_rest.find(" years")?;
    let years = rest[..years_index].trim().parse::<f64>().ok()?;
    let rate_text = rate_part.trim().trim_end_matches('%').trim();
    let rate = rate_text.parse::<f64>().ok()?;
    let frequency = if let Some(index) = lower_rest.find("compounded ") {
        let word = lower_rest[index + "compounded ".len()..].trim();
        match word {
            "annually" | "yearly" | "annual" | "year" => 1.0,
            "semiannually" | "semi-annually" | "half-yearly" => 2.0,
            "quarterly" | "quarter" => 4.0,
            "monthly" | "month" => 12.0,
            "weekly" | "week" => 52.0,
            "daily" | "day" => 365.0,
            _ => return None,
        }
    } else {
        1.0
    };
    let amount = eval_expr(amount_part, rates, format, false)?;
    let factor = (1.0 + rate / 100.0 / frequency).powf(frequency * years);
    let result = scale(amount, factor);
    let answer = format_value(&result, format);
    let raw = raw_value(&result, format);
    Some(CalcResult {
        expression: normalized.to_string(),
        answer,
        raw,
        kind: value_kind(&result),
        swap_query: None,
        can_chain: value_can_chain(&result),
    })
}

fn evaluate_conversion(
    normalized: &str,
    lower: &str,
    format: NumberFormat,
    rates: &CurrencyRates,
) -> Option<CalcResult> {
    let mut candidates: Vec<(usize, usize, &'static str)> = Vec::new();
    for keyword in [" into ", " to ", " in "] {
        let mut search_from = 0usize;
        while let Some(relative) = lower[search_from..].find(keyword) {
            let index = search_from + relative;
            candidates.push((index, keyword.len(), keyword));
            search_from = index + keyword.len();
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    for (index, keyword_len, keyword) in candidates {
        let left = &normalized[..index];
        let right = &normalized[index + keyword_len..];
        let right_trimmed = right.trim();
        if right_trimmed.is_empty() {
            continue;
        }
        let Some(target_unit) = parse_unit_target(right_trimmed, rates) else {
            continue;
        };
        let prefer_currency = target_unit.currency.is_some();
        let Some(left_value) = eval_expr(left, rates, format, prefer_currency) else {
            continue;
        };
        let Value::Quantity {
            value: left_number,
            unit: left_unit,
        } = left_value
        else {
            continue;
        };
        let Some((converted, result_unit)) =
            convert_value(left_number, &left_unit, &target_unit, rates)
        else {
            continue;
        };
        let answer = format_unit_value(converted, &result_unit, format);
        let raw = format_number(converted, format);
        let kind = if left_unit.currency.is_some() || result_unit.currency.is_some() {
            CalcKind::Currency
        } else {
            CalcKind::UnitConversion
        };
        let swap_query = build_swap_query(left, right_trimmed, keyword.trim(), format, rates);
        return Some(CalcResult {
            expression: normalized.to_string(),
            answer,
            raw,
            kind,
            swap_query,
            can_chain: true,
        });
    }
    None
}

fn build_swap_query(
    left: &str,
    target: &str,
    keyword: &str,
    format: NumberFormat,
    rates: &CurrencyRates,
) -> Option<String> {
    let tokens = tokenize(left)?;
    let (value_text, source_token) = match tokens.as_slice() {
        [Token::Number(number), Token::Ident(unit)] => {
            (format_number(*number, format), unit.clone())
        }
        [Token::Currency(symbol), Token::Number(number)] => {
            let unit = lookup_currency(symbol)?;
            let code = unit.currency_code()?.to_lowercase();
            (format_number(*number, format), code)
        }
        _ => return None,
    };
    if lookup_unit(&source_token).is_none() {
        return None;
    }
    let _ = rates;
    Some(format!("{value_text} {target} {keyword} {source_token}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rates() -> CurrencyRates {
        let mut rates = CurrencyRates::default();
        rates.rates.insert("USD".into(), 1.0);
        rates.rates.insert("GBP".into(), 0.5);
        rates.rates.insert("JPY".into(), 100.0);
        rates.rates.insert("INR".into(), 50.0);
        rates.rates.insert("BTC".into(), 1.0 / 50_000.0);
        rates
    }

    fn answer(query: &str) -> Option<String> {
        evaluate_query(
            query,
            1_800_000_000.0,
            NumberFormat::DOT_COMMA,
            &rates(),
            TimeZone::UTC,
        )
        .map(|result| result.answer)
    }

    #[test]
    fn evaluates_math_and_natural_language() {
        assert_eq!(answer("60 + 74").as_deref(), Some("134"));
        assert_eq!(answer("4 power 6").as_deref(), Some("4,096"));
        assert_eq!(answer("2 power 10").as_deref(), Some("1,024"));
        assert_eq!(answer("square root of 625").as_deref(), Some("25"));
        assert_eq!(answer("32% of 5").as_deref(), Some("1.6"));
        assert_eq!(answer("52% of 900").as_deref(), Some("468"));
        assert_eq!(answer("19m + 47%").as_deref(), Some("27.93 m"));
        assert_eq!(answer("2^3^2").as_deref(), Some("512"));
        assert_eq!(answer("(2 + 3) * 4").as_deref(), Some("20"));
    }

    #[test]
    fn rejects_bare_values_and_non_math() {
        assert_eq!(answer("42"), None);
        assert_eq!(answer("5 kg"), None);
        assert_eq!(answer("$100"), None);
        assert_eq!(answer("code"), None);
        assert_eq!(answer("2 +"), None);
        assert_eq!(answer("1 / 0"), None);
        assert_eq!(answer(""), None);
    }

    #[test]
    fn converts_units_and_currencies() {
        assert_eq!(answer("23C to F").as_deref(), Some("73.4 °F"));
        assert_eq!(answer("29 inches to cm").as_deref(), Some("73.66 cm"));
        assert_eq!(answer("4 feet to cm").as_deref(), Some("121.92 cm"));
        assert_eq!(answer("3 teaspoon in ml").as_deref(), Some("14.786765 ml"));
        assert_eq!(answer("10ft in m").as_deref(), Some("3.048 m"));
        assert_eq!(answer("10 usd in gbp").as_deref(), Some("£5.00"));
        assert_eq!(answer("45 jpy to inr").as_deref(), Some("₹22.50"));
        assert_eq!(answer("5 btc in gbp").as_deref(), Some("£125,000.00"));
        assert_eq!(answer("8 dollars/hour in gbp").as_deref(), Some("£4.00/hour"));
    }

    #[test]
    fn handles_percentage_phrases() {
        assert_eq!(answer("20% off 80").as_deref(), Some("64"));
        assert_eq!(answer("15% tip on $80").as_deref(), Some("$92.00"));
        assert_eq!(answer("25% off $60 split 3").as_deref(), Some("$15.00"));
        assert_eq!(answer("15% decrease from 813").as_deref(), Some("691.05"));
        assert_eq!(answer("20% vat in 120").as_deref(), Some("20"));
        assert_eq!(answer("750 m as % of 3 km").as_deref(), Some("25%"));
        assert_eq!(answer("1/8 is what %").as_deref(), Some("12.5%"));
    }

    #[test]
    fn handles_timespans_and_extras() {
        assert_eq!(answer("145 mins to timespan").as_deref(), Some("2 hours 25 minutes"));
        assert_eq!(answer("1.75 as fraction").as_deref(), Some("1 ¾"));
        assert_eq!(answer("1.75 as improper").as_deref(), Some("7/4"));
        assert_eq!(answer("3.14159 to nearest hundredth").as_deref(), Some("3.14"));
        assert_eq!(answer("255 to base 7").as_deref(), Some("513"));
        assert_eq!(
            answer("$1000 at 5% for 10 years compounded annually").as_deref(),
            Some("$1,628.89")
        );
    }

    #[test]
    fn builds_swap_queries() {
        let result = evaluate_query(
            "10ft in m",
            1_800_000_000.0,
            NumberFormat::DOT_COMMA,
            &rates(),
            TimeZone::UTC,
        )
        .unwrap();
        assert_eq!(result.swap_query.as_deref(), Some("10 m in ft"));
        let result = evaluate_query(
            "23C to F",
            1_800_000_000.0,
            NumberFormat::DOT_COMMA,
            &rates(),
            TimeZone::UTC,
        )
        .unwrap();
        assert_eq!(result.swap_query.as_deref(), Some("23 F to C"));
    }

    #[test]
    fn handles_unit_arithmetic() {
        assert_eq!(answer("5 km + 500 m").as_deref(), Some("5.5 km"));
        assert_eq!(answer("10 m / 2 m").as_deref(), Some("5"));
        assert_eq!(answer("10 km / 500 m").as_deref(), Some("20"));
        assert_eq!(answer("3 kg * 2 m").as_deref(), Some("6 kg·m"));
    }
}
