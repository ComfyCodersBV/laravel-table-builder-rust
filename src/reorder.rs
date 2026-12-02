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

impl Decode for StoredPosition {
    const NULLABLE: bool = true;

    fn decode(row: &AnyRow, index: usize) -> laravel::Result<Self> {
        if let Ok(integer) = i64::decode(row, index) {
            return Ok(Self(Some(integer as f64)));
        }

        Ok(Self(f64::decode(row, index).ok()))
    }
}
