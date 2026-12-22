use laravel::db::{self, Condition, Expr, IntoExpr, col};

use crate::csv::is_php_numeric;
use crate::search::PHP_TRIMMED_CHARACTERS;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Number {
    Integer(i64),
    Float(f64),
}

impl Number {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let value = value.trim_matches(PHP_TRIMMED_CHARACTERS);

        if value.is_empty() || !is_php_numeric(value) {
            return None;
        }

        let value = value.trim_matches(|character: char| character.is_ascii_whitespace());
        let is_whole = !value.contains(['.', 'e', 'E']);

        if is_whole && let Ok(integer) = value.parse::<i64>() {
            return Some(Self::Integer(integer));
        }

        value.parse::<f64>().ok().map(Self::Float)
    }

    fn expr(self) -> Expr {
        match self {
            Self::Integer(integer) => integer.into_expr(),
            Self::Float(float) => float.into_expr(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NumberCondition {
    pub(crate) from: Option<Number>,
    pub(crate) to: Option<Number>,
    pub(crate) from_inclusive: bool,
    pub(crate) to_inclusive: bool,
}

impl NumberCondition {
    const fn between(from: Option<Number>, to: Option<Number>) -> Self {
        Self {
            from,
            to,
            from_inclusive: true,
            to_inclusive: true,
        }
    }

    pub(crate) fn range(value: &str) -> Self {
        match value.split_once("..") {
            Some((from, to)) => Self::between(Number::parse(from), Number::parse(to)),
            None => {
                let number = Number::parse(value);

                Self::between(number, number)
            }
        }
    }

    pub(crate) fn condition(&self, column: &str) -> Option<Condition> {
        let mut conditions = Vec::new();

        if let Some(from) = self.from {
            conditions.push(if self.from_inclusive {
                col(column).ge(from.expr())
            } else {
                col(column).gt(from.expr())
            });
        }

        if let Some(to) = self.to {
            conditions.push(if self.to_inclusive {
                col(column).le(to.expr())
            } else {
                col(column).lt(to.expr())
            });
        }

        if conditions.is_empty() {
            return None;
        }

        Some(db::all(conditions))
    }
}

#[cfg(test)]
mod tests {
    use super::{Number, NumberCondition};

    #[test]
    fn it_reads_numbers_like_php_adds_zero_to_a_numeric_string() {
        assert_eq!(Number::parse(" 42 "), Some(Number::Integer(42)));
        assert_eq!(Number::parse("+7"), Some(Number::Integer(7)));
        assert_eq!(Number::parse("1.5"), Some(Number::Float(1.5)));
        assert_eq!(Number::parse("1e3"), Some(Number::Float(1000.0)));
        assert_eq!(Number::parse(".5"), Some(Number::Float(0.5)));
        assert_eq!(Number::parse("4,5"), None);
        assert_eq!(Number::parse("0x1A"), None);
        assert_eq!(Number::parse(""), None);
    }

    #[test]
    fn it_reads_a_filter_value_as_a_range_or_an_exact_number() {
        assert_eq!(
            NumberCondition::range("10..50"),
            NumberCondition::range("10 .. 50")
        );
        assert_eq!(
            NumberCondition::range("abc..50").from,
            None,
            "a bound that is not a number is ignored"
        );
        assert_eq!(NumberCondition::range("50").to, Some(Number::Integer(50)));
        assert_eq!(NumberCondition::range("50").from, Some(Number::Integer(50)));
        assert!(NumberCondition::range("abc").condition("price").is_none());
    }
}
