use crate::core::{
    ActionCommand, ActionSpec, Entry, EntryKind, EntryPayload, Feature, FeatureContext, Icon,
};

pub struct CalculatorFeature;

impl Feature for CalculatorFeature {
    fn id(&self) -> &'static str {
        "calculator"
    }

    fn entries(&self, query: &str, _ctx: &FeatureContext) -> Vec<Entry> {
        let Some(value) = evaluate(query) else {
            return Vec::new();
        };
        let formatted = format_number(value);
        vec![
            Entry::new(
                "calc:result",
                formatted.clone(),
                EntryKind::QueryResult,
                Icon::Calculator,
                EntryPayload::QueryResult {
                    action: ActionCommand::CopyText(formatted),
                },
            )
            .subtitle("Calculator")
            .keywords(&["calculator", "math"]),
        ]
    }

    fn actions(&self, entry: &Entry, _ctx: &FeatureContext) -> Vec<ActionSpec> {
        let EntryPayload::QueryResult { action } = &entry.payload else {
            return Vec::new();
        };
        vec![
            ActionSpec::new("calc.copy", "Copy Result", "Actions", action.clone())
                .shortcut("Enter")
                .icon(Icon::Copy)
                .primary(),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Number(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LeftParen,
    RightParen,
}

pub fn evaluate(query: &str) -> Option<f64> {
    let trimmed = query.trim();
    let expression = trimmed.strip_prefix('=').unwrap_or(trimmed).trim();
    if expression.is_empty() {
        return None;
    }
    let tokens = tokenize(expression)?;
    if tokens.is_empty() {
        return None;
    }
    let mut parser = Parser { tokens, position: 0 };
    let value = parser.parse_expression()?;
    if parser.position != parser.tokens.len() || !value.is_finite() {
        return None;
    }
    Some(value)
}

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = input.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if ch.is_whitespace() {
            index += 1;
            continue;
        }
        match ch {
            '+' => {
                tokens.push(Token::Plus);
                index += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                index += 1;
            }
            '*' | '×' => {
                tokens.push(Token::Star);
                index += 1;
            }
            '/' | '÷' => {
                tokens.push(Token::Slash);
                index += 1;
            }
            '%' => {
                tokens.push(Token::Percent);
                index += 1;
            }
            '^' => {
                tokens.push(Token::Caret);
                index += 1;
            }
            '(' => {
                tokens.push(Token::LeftParen);
                index += 1;
            }
            ')' => {
                tokens.push(Token::RightParen);
                index += 1;
            }
            _ if ch.is_ascii_digit() || ch == '.' => {
                let start = index;
                let mut seen_dot = false;
                while index < chars.len() {
                    let current = chars[index];
                    if current.is_ascii_digit() {
                        index += 1;
                    } else if current == '.' && !seen_dot {
                        seen_dot = true;
                        index += 1;
                    } else {
                        break;
                    }
                }
                let text: String = chars[start..index].iter().collect();
                let value = text.parse::<f64>().ok()?;
                tokens.push(Token::Number(value));
            }
            _ => return None,
        }
    }
    Some(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    position: usize,
}

impl Parser {
    fn peek(&self) -> Option<Token> {
        self.tokens.get(self.position).copied()
    }

    fn advance(&mut self) -> Option<Token> {
        let token = self.peek()?;
        self.position += 1;
        Some(token)
    }

    fn parse_expression(&mut self) -> Option<f64> {
        let mut value = self.parse_term()?;
        while let Some(token) = self.peek() {
            match token {
                Token::Plus => {
                    self.advance();
                    value += self.parse_term()?;
                }
                Token::Minus => {
                    self.advance();
                    value -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(value)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut value = self.parse_power()?;
        while let Some(token) = self.peek() {
            match token {
                Token::Star => {
                    self.advance();
                    value *= self.parse_power()?;
                }
                Token::Slash => {
                    self.advance();
                    let divisor = self.parse_power()?;
                    if divisor == 0.0 {
                        return None;
                    }
                    value /= divisor;
                }
                Token::Percent => {
                    self.advance();
                    let divisor = self.parse_power()?;
                    if divisor == 0.0 {
                        return None;
                    }
                    value %= divisor;
                }
                _ => break,
            }
        }
        Some(value)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.advance();
            let exponent = self.parse_power()?;
            Some(base.powf(exponent))
        } else {
            Some(base)
        }
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek()? {
            Token::Minus => {
                self.advance();
                Some(-self.parse_unary()?)
            }
            Token::Plus => {
                self.advance();
                self.parse_unary()
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.advance()? {
            Token::Number(value) => Some(value),
            Token::LeftParen => {
                let value = self.parse_expression()?;
                if matches!(self.advance(), Some(Token::RightParen)) {
                    Some(value)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

pub fn format_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    let rounded = (value * 1e10).round() / 1e10;
    if rounded.fract() == 0.0 && rounded.abs() < 1e15 {
        return format!("{}", rounded as i64);
    }
    let mut text = format!("{rounded:.10}");
    while text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_basic_arithmetic() {
        assert_eq!(evaluate("2+2"), Some(4.0));
        assert_eq!(evaluate("2 + 3 * 4"), Some(14.0));
        assert_eq!(evaluate("(2 + 3) * 4"), Some(20.0));
        assert_eq!(evaluate("2^3^2"), Some(512.0));
        assert_eq!(evaluate("-5 + 2"), Some(-3.0));
        assert_eq!(evaluate("=10 / 4"), Some(2.5));
        assert_eq!(evaluate("7 % 3"), Some(1.0));
    }

    #[test]
    fn rejects_non_math() {
        assert_eq!(evaluate("code"), None);
        assert_eq!(evaluate("1 / 0"), None);
        assert_eq!(evaluate("2 +"), None);
        assert_eq!(evaluate(""), None);
    }

    #[test]
    fn formats_numbers() {
        assert_eq!(format_number(4.0), "4");
        assert_eq!(format_number(0.1 + 0.2), "0.3");
        assert_eq!(format_number(2.5), "2.5");
        assert_eq!(format_number(-0.0), "0");
    }
}
