use laravel::db::{self, Condition, Expr, IntoExpr, col};

use crate::csv::is_php_numeric;
use crate::search::PHP_TRIMMED_CHARACTERS;

const OPERATORS: [&str; 5] = [">=", "<=", ">", "<", "="];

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
            Self::Integer(integer) => (integer as f64).into_expr(),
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

    pub(crate) fn parse(value: &str) -> Option<Self> {
        if let Some((from, to)) = value.split_once("..") {
            return Self::parse_range(from, to);
        }

        let Some((operator, number)) = OPERATORS
            .iter()
            .find_map(|operator| value.strip_prefix(operator).map(|rest| (*operator, rest)))
        else {
            return Number::parse(value).map(|number| Self::between(Some(number), Some(number)));
        };

        let number = Number::parse(number)?;

        Some(match operator {
            ">" => Self {
                from_inclusive: false,
                ..Self::between(Some(number), None)
            },
            ">=" => Self::between(Some(number), None),
            "<" => Self {
                to_inclusive: false,
                ..Self::between(None, Some(number))
            },
            "<=" => Self::between(None, Some(number)),
            _ => Self::between(Some(number), Some(number)),
        })
    }

    fn parse_range(from: &str, to: &str) -> Option<Self> {
        let from_number = Number::parse(from);
        let to_number = Number::parse(to);

        let is_filled = |bound: &str| !bound.trim_matches(PHP_TRIMMED_CHARACTERS).is_empty();

        if (is_filled(from) && from_number.is_none()) || (is_filled(to) && to_number.is_none()) {
            return None;
        }

        if from_number.is_none() && to_number.is_none() {
            return None;
        }

        Some(Self::between(from_number, to_number))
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

    fn bounds(value: &str) -> Option<(Option<Number>, Option<Number>, bool, bool)> {
        NumberCondition::parse(value).map(|condition| {
            (
                condition.from,
                condition.to,
                condition.from_inclusive,
                condition.to_inclusive,
            )
        })
    }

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

    #[test]
    fn it_parses_number_conditions_like_php() {
        let integer = |value| Some(Number::Integer(value));

        assert_eq!(bounds("42"), Some((integer(42), integer(42), true, true)));
        assert_eq!(
            bounds("=1.5"),
            Some((
                Some(Number::Float(1.5)),
                Some(Number::Float(1.5)),
                true,
                true
            ))
        );
        assert_eq!(bounds(">2000"), Some((integer(2000), None, false, true)));
        assert_eq!(bounds(">=10"), Some((integer(10), None, true, true)));
        assert_eq!(bounds("<5"), Some((None, integer(5), true, false)));
        assert_eq!(bounds("<=5"), Some((None, integer(5), true, true)));
        assert_eq!(
            bounds("10..50"),
            Some((integer(10), integer(50), true, true))
        );
        assert_eq!(bounds("10.."), Some((integer(10), None, true, true)));

        for invalid in ["many", "10..x", "..", ">"] {
            assert_eq!(bounds(invalid), None, "{invalid} is no condition");
        }
    }
}
