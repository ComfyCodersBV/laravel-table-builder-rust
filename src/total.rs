use std::cmp::Ordering;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use laravel::db::{AnyRow, Builder, Decode, col};
use laravel::numeric::Decimal;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, DateTime, Time};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::html::escape;
use crate::{Error, Result};

const LARGEST_EXACT_INTEGER: f64 = 9_007_199_254_740_992.0;

type QueryFuture = Pin<Box<dyn Future<Output = laravel::Result<Value>> + Send>>;
type QueryCallback = Arc<dyn Fn(Builder) -> QueryFuture + Send + Sync>;
type RowsCallback<T> = Arc<dyn Fn(&[T]) -> Value + Send + Sync>;
type Formatter = Arc<dyn Fn(&Value) -> Value + Send + Sync>;
type HtmlFormatter = Arc<dyn Fn(&Value) -> String + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Aggregate {
    Sum,
    Count,
    Average,
    Min,
    Max,
}

impl Aggregate {
    const fn name(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Count => "count",
            Self::Average => "average",
            Self::Min => "min",
            Self::Max => "max",
        }
    }
}

enum Using<T> {
    Aggregate(Aggregate),
    Query(QueryCallback),
    Rows(RowsCallback<T>),
}

enum Format {
    Escaped(Formatter),
    Html(HtmlFormatter),
}

#[must_use]
pub struct Total<T> {
    pub(crate) key: String,
    column: Option<String>,
    using: Using<T>,
    page_only: bool,
    format: Option<Format>,
}

impl<T> Total<T> {
    fn new(key: impl Into<String>, using: Using<T>) -> Self {
        Self {
            key: key.into(),
            column: None,
            using,
            page_only: false,
            format: None,
        }
    }

    pub fn sum(key: impl Into<String>) -> Self {
        Self::new(key, Using::Aggregate(Aggregate::Sum))
    }

    pub fn count(key: impl Into<String>) -> Self {
        Self::new(key, Using::Aggregate(Aggregate::Count))
    }

    pub fn average(key: impl Into<String>) -> Self {
        Self::new(key, Using::Aggregate(Aggregate::Average))
    }

    pub fn min(key: impl Into<String>) -> Self {
        Self::new(key, Using::Aggregate(Aggregate::Min))
    }

    pub fn max(key: impl Into<String>) -> Self {
        Self::new(key, Using::Aggregate(Aggregate::Max))
    }

    pub fn using<Callback, Computation, Computed>(
        key: impl Into<String>,
        callback: Callback,
    ) -> Self
    where
        Callback: Fn(Builder) -> Computation + Send + Sync + 'static,
        Computation: Future<Output = laravel::Result<Computed>> + Send + 'static,
        Computed: Into<Value>,
    {
        let callback: QueryCallback = Arc::new(move |query| {
            let computation = callback(query);

            Box::pin(async move { computation.await.map(Into::into) })
        });

        Self::new(key, Using::Query(callback))
    }

    pub fn using_rows<Computed: Into<Value>>(
        key: impl Into<String>,
        callback: impl Fn(&[T]) -> Computed + Send + Sync + 'static,
    ) -> Self {
        Self::new(
            key,
            Using::Rows(Arc::new(move |rows: &[T]| callback(rows).into())),
        )
    }

    pub fn column(mut self, column: impl Into<String>) -> Self {
        self.column = Some(column.into());
        self
    }

    pub fn page_only(mut self) -> Self {
        self.page_only = true;
        self
    }

    pub fn format(mut self, format: impl Fn(&Value) -> Value + Send + Sync + 'static) -> Self {
        self.format = Some(Format::Escaped(Arc::new(format)));
        self
    }

    pub fn format_html(
        mut self,
        format: impl Fn(&Value) -> String + Send + Sync + 'static,
    ) -> Self {
        self.format = Some(Format::Html(Arc::new(format)));
        self
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if self.page_only && matches!(self.using, Using::Query(_)) {
            return Err(Error::Definition(format!(
                "total `{}` totals the page, so it needs `Total::using_rows` instead of `Total::using`",
                self.key
            )));
        }

        Ok(())
    }

    fn column_name(&self) -> &str {
        self.column.as_deref().unwrap_or(&self.key)
    }

    fn reads_serialized_rows(&self) -> bool {
        self.page_only && matches!(self.using, Using::Aggregate(_))
    }

    async fn compute(&self, query: &Builder, rows: &[T], serialized: &[Value]) -> Result<Value> {
        match &self.using {
            Using::Rows(callback) => Ok(callback(rows)),
            Using::Query(callback) => Ok(callback(query.clone()).await?),
            Using::Aggregate(aggregate) if self.page_only => {
                self.compute_on_rows(*aggregate, serialized)
            }
            Using::Aggregate(aggregate) => self.compute_on_query(*aggregate, query).await,
        }
    }

    async fn compute_on_query(&self, aggregate: Aggregate, query: &Builder) -> Result<Value> {
        let column = self.column_name();

        Ok(match aggregate {
            Aggregate::Count => Value::from(query.count().await?),
            Aggregate::Sum => match self.readable(aggregate, query.sum(column).await?)? {
                Some(sum) if !sum.is_zero() => sum.into_value(),
                _ => Value::from(0),
            },
            Aggregate::Average => {
                let sum = self.readable(aggregate, query.sum(column).await?)?;
                let count = query
                    .clone()
                    .filter(col(column).is_not_null())
                    .count()
                    .await?;

                match sum {
                    Some(sum) if count > 0 => php_number(sum.as_float() / count as f64),
                    _ => Value::Null,
                }
            }
            Aggregate::Min => self
                .readable(aggregate, query.min(column).await?)?
                .map_or(Value::Null, Aggregated::into_value),
            Aggregate::Max => self
                .readable(aggregate, query.max(column).await?)?
                .map_or(Value::Null, Aggregated::into_value),
        })
    }

    fn readable(
        &self,
        aggregate: Aggregate,
        value: Option<Aggregated>,
    ) -> Result<Option<Aggregated>> {
        match value {
            Some(Aggregated::Unreadable(reason)) => Err(Error::Definition(format!(
                "total `{}` cannot read the {} of column `{}`: {reason}",
                self.key,
                aggregate.name(),
                self.column_name()
            ))),
            other => Ok(other),
        }
    }

    fn compute_on_rows(&self, aggregate: Aggregate, rows: &[Value]) -> Result<Value> {
        let values: Vec<Value> = rows
            .iter()
            .map(|row| data_get(row, self.column_name()))
            .filter(|value| !value.is_null())
            .collect();

        match aggregate {
            Aggregate::Count => Ok(Value::from(rows.len())),
            Aggregate::Sum => self.add_up(&values).map(|sum| sum.into_value()),
            Aggregate::Average if values.is_empty() => Ok(Value::Null),
            Aggregate::Average => Ok(self.add_up(&values)?.divide(values.len()).into_value()),
            Aggregate::Min => Ok(extreme(values, Ordering::Less)),
            Aggregate::Max => Ok(extreme(values, Ordering::Greater)),
        }
    }

    fn add_up(&self, values: &[Value]) -> Result<Number> {
        values.iter().try_fold(Number::Integer(0), |sum, value| {
            Number::from_value(value)
                .map(|number| sum.add(number))
                .ok_or_else(|| {
                    Error::Definition(format!("total `{}` cannot add the value {value}", self.key))
                })
        })
    }

    fn present(&self, value: Value) -> Value {
        let value = match &self.format {
            None => value,
            Some(Format::Escaped(format)) => format(&value),
            Some(Format::Html(format)) => return Value::String(format(&value)),
        };

        match value {
            Value::String(text) => Value::String(escape(&text)),
            other => php_json(other),
        }
    }
}

pub(crate) async fn resolve<T: Serialize>(
    totals: &[Total<T>],
    label: Option<&str>,
    query: &Builder,
    rows: &[T],
) -> Result<Value> {
    if totals.is_empty() {
        return Ok(Value::Null);
    }

    let query = query.clone().unordered();

    let serialized = if totals.iter().any(Total::reads_serialized_rows) {
        rows.iter()
            .map(serde_json::to_value)
            .collect::<serde_json::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };

    let mut values = Map::new();

    for total in totals {
        let value = total.compute(&query, rows, &serialized).await?;

        values.insert(total.key.clone(), total.present(value));
    }

    Ok(json!({
        "label": label,
        "values": values,
    }))
}

enum Aggregated {
    Integer(i64),
    Float(f64),
    Decimal(Decimal),
    Text(String),
    Unreadable(String),
}

impl Aggregated {
    fn is_zero(&self) -> bool {
        match self {
            Self::Integer(value) => *value == 0,
            Self::Float(value) => *value == 0.0,
            Self::Decimal(_) => false,
            Self::Text(text) => text.is_empty() || text == "0",
            Self::Unreadable(_) => false,
        }
    }

    fn as_float(&self) -> f64 {
        match self {
            Self::Integer(value) => *value as f64,
            Self::Float(value) => *value,
            Self::Decimal(value) => value.to_string().parse().unwrap_or(0.0),
            Self::Text(text) => text.trim().parse().unwrap_or(0.0),
            Self::Unreadable(_) => 0.0,
        }
    }

    fn into_value(self) -> Value {
        match self {
            Self::Integer(value) => Value::from(value),
            Self::Float(value) => php_number(value),
            Self::Decimal(value) => Value::String(value.to_string()),
            Self::Text(text) => Value::String(text),
            Self::Unreadable(_) => Value::Null,
        }
    }
}

impl Decode for Aggregated {
    fn decode(row: &AnyRow, index: usize) -> laravel::Result<Self> {
        if let Ok(value) = i64::decode(row, index) {
            return Ok(Self::Integer(value));
        }

        if let Ok(value) = f64::decode(row, index) {
            return Ok(Self::Float(value));
        }

        if let Ok(value) = String::decode(row, index) {
            return Ok(Self::Text(value));
        }

        if let Ok(value) = Decimal::decode(row, index) {
            return Ok(Self::Decimal(value));
        }

        if let Ok(value) = Date::decode(row, index) {
            return Ok(Self::Text(value.strftime("%Y-%m-%d").to_string()));
        }

        if let Ok(value) = DateTime::decode(row, index) {
            return Ok(Self::Text(
                value.strftime("%Y-%m-%d %H:%M:%S%.f").to_string(),
            ));
        }

        if let Ok(value) = Time::decode(row, index) {
            return Ok(Self::Text(value.strftime("%H:%M:%S%.f").to_string()));
        }

        Ok(Timestamp::decode(row, index).map_or_else(
            |error| Self::Unreadable(error.to_string()),
            |value| Self::Text(value.strftime("%Y-%m-%d %H:%M:%S%.f").to_string()),
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Number {
    Integer(i64),
    Float(f64),
}

impl Number {
    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::Bool(flag) => Some(Self::Integer(i64::from(*flag))),
            Value::Number(number) => number
                .as_i64()
                .map(Self::Integer)
                .or_else(|| number.as_f64().map(Self::Float)),
            Value::String(text) => Self::parse(text),
            _ => None,
        }
    }

    fn parse(text: &str) -> Option<Self> {
        let text = text.trim();

        let is_numeric = !text.is_empty()
            && text.chars().any(|character| character.is_ascii_digit())
            && text
                .chars()
                .all(|character| character.is_ascii_digit() || "+-.eE".contains(character));

        if !is_numeric {
            return None;
        }

        text.parse::<i64>()
            .map(Self::Integer)
            .ok()
            .or_else(|| text.parse::<f64>().ok().map(Self::Float))
    }

    fn as_float(self) -> f64 {
        match self {
            Self::Integer(value) => value as f64,
            Self::Float(value) => value,
        }
    }

    fn add(self, other: Self) -> Self {
        match (self, other) {
            (Self::Integer(left), Self::Integer(right)) => left
                .checked_add(right)
                .map_or_else(|| Self::Float(left as f64 + right as f64), Self::Integer),
            (left, right) => Self::Float(left.as_float() + right.as_float()),
        }
    }

    fn divide(self, count: usize) -> Self {
        match (self, i64::try_from(count)) {
            (Self::Integer(sum), Ok(count)) if sum % count == 0 => Self::Integer(sum / count),
            (sum, _) => Self::Float(sum.as_float() / count as f64),
        }
    }

    fn into_value(self) -> Value {
        match self {
            Self::Integer(value) => Value::from(value),
            Self::Float(value) => php_number(value),
        }
    }
}

fn data_get(value: &Value, path: &str) -> Value {
    path.split('.')
        .try_fold(value, |current, segment| match current {
            Value::Object(object) => object.get(segment),
            Value::Array(items) => segment
                .parse::<usize>()
                .ok()
                .and_then(|index| items.get(index)),
            _ => None,
        })
        .cloned()
        .unwrap_or(Value::Null)
}

fn extreme(values: Vec<Value>, wanted: Ordering) -> Value {
    values.into_iter().fold(Value::Null, |result, value| {
        if result.is_null() || php_compare(&value, &result) == wanted {
            value
        } else {
            result
        }
    })
}

fn php_compare(left: &Value, right: &Value) -> Ordering {
    match (Number::from_value(left), Number::from_value(right)) {
        (Some(Number::Integer(left)), Some(Number::Integer(right))) => left.cmp(&right),
        (Some(left), Some(right)) => left
            .as_float()
            .partial_cmp(&right.as_float())
            .unwrap_or(Ordering::Equal),
        _ => text_of(left).cmp(&text_of(right)),
    }
}

fn text_of(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn php_number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < LARGEST_EXACT_INTEGER {
        return Value::from(value as i64);
    }

    Value::from(value)
}

fn php_json(value: Value) -> Value {
    match value {
        Value::Number(number) if number.is_f64() => number.as_f64().map_or(Value::Null, php_number),
        Value::Array(items) => Value::Array(items.into_iter().map(php_json).collect()),
        Value::Object(object) => Value::Object(
            object
                .into_iter()
                .map(|(key, value)| (key, php_json(value)))
                .collect(),
        ),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Number, data_get, php_number};

    #[test]
    fn it_encodes_whole_floats_like_php_json_encode() {
        assert_eq!(php_number(4.0), json!(4));
        assert_eq!(php_number(13.5), json!(13.5));
        assert!(php_number(1e20).is_f64());
    }

    #[test]
    fn it_reads_numbers_like_php_arithmetic() {
        assert_eq!(Number::parse(" 12.50 "), Some(Number::Float(12.5)));
        assert_eq!(Number::parse("5"), Some(Number::Integer(5)));
        assert_eq!(Number::parse("inf"), None);
        assert_eq!(Number::parse("abc"), None);
        assert_eq!(Number::from_value(&json!(true)), Some(Number::Integer(1)));
    }

    #[test]
    fn it_divides_integers_like_php() {
        assert_eq!(Number::Integer(20).divide(5), Number::Integer(4));
        assert_eq!(Number::Integer(23).divide(5), Number::Float(4.6));
        assert_eq!(Number::Float(5.0).divide(2), Number::Float(2.5));
    }

    #[test]
    fn it_reads_nested_values_like_data_get() {
        let row = json!({ "supplier": { "name": "Acme" }, "tags": ["a", "b"] });

        assert_eq!(data_get(&row, "supplier.name"), json!("Acme"));
        assert_eq!(data_get(&row, "tags.1"), json!("b"));
        assert_eq!(data_get(&row, "missing.name"), Value::Null);
    }
}
