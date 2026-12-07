use laravel::db::{self, Builder, Condition};
use laravel::str::Str;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::csv::php_float;
use crate::dotted;
use crate::scope::ColumnScope;

const PHP_FALSY_SEARCH_VALUE: &str = "0";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchPlacement {
    #[default]
    Inline,
    Above,
}

#[derive(Debug, Clone)]
#[must_use]
pub struct SearchInput {
    pub(crate) key: String,
    label: String,
    columns: Vec<String>,
    default_value: Option<String>,
    parse_terms: bool,
}

impl SearchInput {
    pub fn new(
        key: impl Into<String>,
        columns: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        let key = key.into();

        Self {
            label: key.headline(),
            key,
            columns: columns.into_iter().map(Into::into).collect(),
            default_value: None,
            parse_terms: true,
        }
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn default_value(mut self, value: impl Into<String>) -> Self {
        self.default_value = Some(value.into());
        self
    }

    pub fn parse_terms(mut self, parse_terms: bool) -> Self {
        self.parse_terms = parse_terms;
        self
    }

    pub(crate) fn term(&self, value: &str) -> Option<String> {
        if value.is_empty() || value == PHP_FALSY_SEARCH_VALUE {
            return None;
        }

        Some(value.to_owned())
    }

    pub(crate) fn columns(&self) -> impl Iterator<Item = &str> {
        self.columns.iter().map(String::as_str)
    }

    pub(crate) fn value(&self, requested: Option<&Map<String, Value>>) -> Option<String> {
        match requested.and_then(|filters| filters.get(&self.key)) {
            Some(Value::String(value)) if value.is_empty() => None,
            Some(Value::String(value)) => Some(value.clone()),
            Some(_) => None,
            None => self.default_value.clone(),
        }
    }

    pub(crate) fn props(&self, value: Option<&str>) -> Value {
        let columns: Map<String, Value> = self
            .columns
            .iter()
            .map(|column| (column.clone(), Value::Null))
            .collect();

        json!({
            "key": self.key,
            "columns": columns,
            "label": self.label,
            "value": value,
        })
    }

    pub(crate) fn apply(&self, query: Builder, value: &str, scope: &ColumnScope) -> Builder {
        let terms = if self.parse_terms {
            split_terms(value)
        } else {
            vec![value.to_owned()]
        };

        let conditions: Vec<Condition> = terms
            .iter()
            .flat_map(|term| {
                self.columns
                    .iter()
                    .map(move |column| scope.condition(column, |column| column.contains(term)))
            })
            .collect();

        if conditions.is_empty() {
            return query;
        }

        query.filter(db::any(conditions))
    }

    pub(crate) fn matches(&self, item: &Value, lowercase_term: &str) -> bool {
        self.columns.iter().any(|column| {
            php_string(dotted::get(item, column))
                .to_ascii_lowercase()
                .contains(lowercase_term)
        })
    }
}

fn php_string(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(true)) => "1".to_owned(),
        Some(Value::Number(number)) => match (number.as_i64(), number.as_u64(), number.as_f64()) {
            (Some(integer), _, _) => integer.to_string(),
            (None, Some(integer), _) => integer.to_string(),
            (None, None, Some(float)) => php_float(float),
            (None, None, None) => number.to_string(),
        },
        _ => String::new(),
    }
}

pub(crate) fn split_terms(text: &str) -> Vec<String> {
    let mut terms = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut characters = text.chars().peekable();

    while let Some(character) = characters.next() {
        match character {
            '\\' if quoted => {
                current.push(character);

                if let Some(next) = characters.next() {
                    current.push(next);
                }
            }
            '"' if quoted && characters.peek() == Some(&'"') => {
                characters.next();
                current.push('"');
            }
            '"' => quoted = !quoted,
            ' ' if !quoted => terms.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }

    terms.push(current);

    terms
        .into_iter()
        .filter(|term| !term.trim().is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{SearchInput, split_terms};

    #[test]
    fn it_splits_on_spaces_like_str_getcsv() {
        assert_eq!(split_terms("desk  lamp"), ["desk", "lamp"]);
    }

    #[test]
    fn it_keeps_quoted_phrases_together() {
        assert_eq!(split_terms(r#""desk lamp" chair"#), ["desk lamp", "chair"]);
    }

    #[test]
    fn it_matches_a_row_like_the_collection_search_of_php() {
        let search = SearchInput::new("global", ["name", "team.name", "calls", "rate", "vip"]);
        let row = json!({ "name": "Jan de Vries", "team": { "name": "Sales" }, "calls": 12, "rate": 2.5, "vip": true });

        assert!(search.matches(&row, "de v"));
        assert!(search.matches(&row, "sales"));
        assert!(search.matches(&row, "12"));
        assert!(search.matches(&row, "2.5"));
        assert!(SearchInput::new("vip", ["vip"]).matches(&row, "1"));
        assert!(!search.matches(&row, "jan vries"));
        assert!(!search.matches(&json!({ "name": null }), "null"));
    }

    #[test]
    fn it_skips_an_empty_value_and_the_value_zero_like_php() {
        let search = SearchInput::new("name", ["name"]);

        assert_eq!(search.term(""), None);
        assert_eq!(search.term("0"), None);
        assert_eq!(search.term("0 ").as_deref(), Some("0 "));
    }

    #[test]
    fn it_drops_blank_terms() {
        assert!(split_terms("   ").is_empty());
    }
}
