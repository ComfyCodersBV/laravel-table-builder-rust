use std::cmp::Ordering;

use laravel::db::{AnyRow, Decode};
use serde_json::Value;

const DEFAULT_COLUMN: &str = "sort_order";

#[must_use]
#[derive(Debug, Clone)]
pub struct Reorder {
    pub(crate) column: String,
    pub(crate) url: Option<String>,
    pub(crate) authorized: bool,
}

impl Default for Reorder {
    fn default() -> Self {
        Self::new()
    }
}

impl Reorder {
    pub fn new() -> Self {
        Self {
            column: DEFAULT_COLUMN.to_owned(),
            url: None,
            authorized: true,
        }
    }

    pub fn column(mut self, column: impl Into<String>) -> Self {
        self.column = column.into();
        self
    }

    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    pub fn authorize(mut self, authorized: bool) -> Self {
        self.authorized = authorized;
        self
    }
}

pub(crate) struct StoredKey(pub(crate) Value);

impl StoredKey {
    pub(crate) fn text(&self) -> String {
        match &self.0 {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        }
    }
}

impl Decode for StoredKey {
    fn decode(row: &AnyRow, index: usize) -> laravel::Result<Self> {
        if let Ok(integer) = i64::decode(row, index) {
            return Ok(Self(Value::from(integer)));
        }

        String::decode(row, index).map(|text| Self(Value::String(text)))
    }
}

pub(crate) struct StoredPosition(Option<f64>);

impl StoredPosition {
    pub(crate) fn is(&self, position: i64) -> bool {
        self.0 == Some(position as f64)
    }
}

pub(crate) fn sort_by_position(rows: &mut [(StoredKey, Option<StoredPosition>)], nulls_last: bool) {
    let null_order = if nulls_last {
        Ordering::Greater
    } else {
        Ordering::Less
    };

    rows.sort_by(|(_, first), (_, second)| {
        let first = first.as_ref().and_then(|position| position.0);
        let second = second.as_ref().and_then(|position| position.0);

        match (first, second) {
            (Some(first), Some(second)) => first.total_cmp(&second),
            (None, Some(_)) => null_order,
            (Some(_), None) => null_order.reverse(),
            (None, None) => Ordering::Equal,
        }
    });
}

impl Decode for StoredPosition {
    const NULLABLE: bool = true;

    fn decode(row: &AnyRow, index: usize) -> laravel::Result<Self> {
        if let Ok(integer) = i64::decode(row, index) {
            return Ok(Self(Some(integer as f64)));
        }

        Ok(Self(f64::decode(row, index).ok()))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::{StoredKey, StoredPosition, sort_by_position};

    fn rows() -> Vec<(StoredKey, Option<StoredPosition>)> {
        vec![
            (StoredKey(Value::from(1)), Some(StoredPosition(Some(2.0)))),
            (StoredKey(Value::from(2)), None),
            (StoredKey(Value::from(3)), Some(StoredPosition(Some(1.0)))),
            (StoredKey(Value::from(4)), Some(StoredPosition(None))),
            (StoredKey(Value::from(5)), Some(StoredPosition(Some(1.0)))),
        ]
    }

    fn keys(rows: &[(StoredKey, Option<StoredPosition>)]) -> Vec<String> {
        rows.iter().map(|(key, _)| key.text()).collect()
    }

    #[test]
    fn it_puts_rows_without_a_position_first_and_keeps_ties_in_their_order() {
        let mut rows = rows();

        sort_by_position(&mut rows, false);

        assert_eq!(keys(&rows), ["2", "4", "3", "5", "1"]);
    }

    #[test]
    fn it_puts_rows_without_a_position_last_like_postgres() {
        let mut rows = rows();

        sort_by_position(&mut rows, true);

        assert_eq!(keys(&rows), ["3", "5", "1", "2", "4"]);
    }
}
