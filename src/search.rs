use laravel::db::{self, Condition, col};
use laravel::str::Str;
use serde_json::{Map, Value, json};
use spatie_query_builder::AllowedFilter;

use crate::filter::scalar;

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

    pub(crate) fn allowed(&self) -> AllowedFilter {
        let columns = self.columns.clone();
        let parse_terms = self.parse_terms;

        AllowedFilter::callback(&self.key, move |query, value| {
            let text = scalar(value);

            let terms = if parse_terms {
                split_terms(&text)
            } else {
                vec![text]
            };

            let conditions: Vec<Condition> = terms
                .iter()
                .flat_map(|term| {
                    columns
                        .iter()
                        .map(move |column| col(column).like(format!("%{term}%")))
                })
                .collect();

            if conditions.is_empty() {
                return Ok(query);
            }

            Ok(query.filter(db::any(conditions)))
        })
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
    use super::split_terms;

    #[test]
    fn it_splits_on_spaces_like_str_getcsv() {
        assert_eq!(split_terms("desk  lamp"), ["desk", "lamp"]);
    }

    #[test]
    fn it_keeps_quoted_phrases_together() {
        assert_eq!(split_terms(r#""desk lamp" chair"#), ["desk lamp", "chair"]);
    }

    #[test]
    fn it_drops_blank_terms() {
        assert!(split_terms("   ").is_empty());
    }
}
