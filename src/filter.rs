use std::borrow::Cow;
use std::sync::Arc;

use laravel::db::{self, Builder, Condition, col};
use laravel::str::Str;
use serde_json::{Map, Value, json};

type Callback = Arc<dyn Fn(Builder, &str) -> Builder + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValueType {
    Text,
    Integer,
    Boolean,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionValue {
    text: String,
    value_type: ValueType,
}

impl From<&str> for OptionValue {
    fn from(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            value_type: ValueType::Text,
        }
    }
}

impl From<String> for OptionValue {
    fn from(text: String) -> Self {
        Self {
            text,
            value_type: ValueType::Text,
        }
    }
}

impl From<Cow<'_, str>> for OptionValue {
    fn from(text: Cow<'_, str>) -> Self {
        Self::from(text.into_owned())
    }
}

impl From<char> for OptionValue {
    fn from(character: char) -> Self {
        Self::from(character.to_string())
    }
}

impl From<&String> for OptionValue {
    fn from(text: &String) -> Self {
        Self::from(text.as_str())
    }
}

impl From<bool> for OptionValue {
    fn from(value: bool) -> Self {
        Self {
            text: if value { "1" } else { "0" }.to_owned(),
            value_type: ValueType::Boolean,
        }
    }
}

macro_rules! integer_option_values {
    ($($integer:ty),*) => {
        $(
            impl From<$integer> for OptionValue {
                fn from(value: $integer) -> Self {
                    Self {
                        text: value.to_string(),
                        value_type: ValueType::Integer,
                    }
                }
            }
        )*
    };
}

integer_option_values!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

#[derive(Clone)]
enum Kind {
    Select(Vec<(String, String)>, ValueType, Option<Callback>),
    Text,
}

#[derive(Clone)]
#[must_use]
pub struct Filter {
    pub(crate) key: String,
    label: String,
    kind: Kind,
    default_value: Option<String>,
    no_filter_option: bool,
    no_filter_option_label: String,
}

impl Filter {
    fn new(key: impl Into<String>, kind: Kind, no_filter_option: bool) -> Self {
        let key = key.into();

        Self {
            label: key.headline(),
            key,
            kind,
            default_value: None,
            no_filter_option,
            no_filter_option_label: "-".to_owned(),
        }
    }

    pub fn select<K, L>(key: impl Into<String>, options: impl IntoIterator<Item = (K, L)>) -> Self
    where
        K: Into<OptionValue>,
        L: Into<String>,
    {
        let (options, value_type) = collect(options);

        Self::new(key, Kind::Select(options, value_type, None), true)
    }

    pub fn text(key: impl Into<String>) -> Self {
        Self::new(key, Kind::Text, false)
    }

    pub fn callback<K, L>(
        key: impl Into<String>,
        options: impl IntoIterator<Item = (K, L)>,
        callback: impl Fn(Builder, &str) -> Builder + Send + Sync + 'static,
    ) -> Self
    where
        K: Into<OptionValue>,
        L: Into<String>,
    {
        let (options, value_type) = collect(options);

        Self::new(
            key,
            Kind::Select(options, value_type, Some(Arc::new(callback))),
            true,
        )
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub fn default_value(mut self, value: impl Into<String>) -> Self {
        self.default_value = Some(value.into());
        self
    }

    pub fn without_no_filter_option(mut self) -> Self {
        self.no_filter_option = false;
        self
    }

    pub fn no_filter_option_label(mut self, label: impl Into<String>) -> Self {
        self.no_filter_option_label = label.into();
        self
    }

    pub(crate) fn value(&self, requested: Option<&Map<String, Value>>) -> Option<String> {
        match requested.and_then(|filters| filters.get(&self.key)) {
            Some(Value::String(value)) if value.is_empty() => None,
            Some(Value::String(value)) => Some(value.clone()),
            Some(Value::Array(_) | Value::Object(_)) | None => self.default_value.clone(),
            Some(Value::Null) => None,
            Some(other) => Some(other.to_string()),
        }
    }

    fn options(&self) -> Vec<(String, String)> {
        let Kind::Select(options, ..) = &self.kind else {
            return Vec::new();
        };

        let mut all = Vec::with_capacity(options.len() + 1);

        if self.no_filter_option {
            all.push((String::new(), self.no_filter_option_label.clone()));
        }

        all.extend(
            options
                .iter()
                .filter(|(value, _)| !(self.no_filter_option && value.is_empty()))
                .cloned(),
        );

        all
    }

    pub(crate) fn props(&self, value: Option<&str>) -> Value {
        let options = self.options();

        let option_map: Map<String, Value> = options
            .iter()
            .map(|(value, label)| (value.clone(), Value::from(label.as_str())))
            .collect();

        let option_list: Vec<Value> = options
            .iter()
            .map(|(value, label)| json!({ "value": value, "label": label }))
            .collect();

        json!({
            "key": self.key,
            "label": self.label,
            "options": php_object(option_map),
            "optionList": option_list,
            "value": value,
            "type": match self.kind {
                Kind::Select(..) => "select",
                Kind::Text => "text",
            },
        })
    }

    fn equals(&self, value_type: ValueType, value: &str) -> Condition {
        let column = col(&self.key);

        let condition = match value_type {
            ValueType::Text => Some(column.eq(value)),
            ValueType::Integer => value
                .trim()
                .parse::<i64>()
                .ok()
                .map(|number| column.eq(number)),
            ValueType::Boolean => parse_boolean(value).map(|flag| column.eq(flag)),
        };

        condition.unwrap_or_else(|| db::any(Vec::<Condition>::new()))
    }

    pub(crate) fn apply(&self, query: Builder, value: &str) -> Builder {
        match &self.kind {
            Kind::Select(_, value_type, None) => query.filter(self.equals(*value_type, value)),
            Kind::Select(_, _, Some(callback)) => callback(query, value),
            Kind::Text => query.filter(col(&self.key).contains(value)),
        }
    }
}

fn parse_boolean(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    }
}

pub(crate) fn php_object(map: Map<String, Value>) -> Value {
    let is_list = map
        .keys()
        .enumerate()
        .all(|(index, key)| key == &index.to_string());

    if is_list {
        return Value::Array(map.into_values().collect());
    }

    Value::Object(map)
}

fn collect<K: Into<OptionValue>, L: Into<String>>(
    options: impl IntoIterator<Item = (K, L)>,
) -> (Vec<(String, String)>, ValueType) {
    let options: Vec<(OptionValue, String)> = options
        .into_iter()
        .map(|(value, label)| (value.into(), label.into()))
        .collect();

    let value_types = || options.iter().map(|(value, _)| value.value_type);

    let value_type =
        if options.is_empty() || value_types().any(|value_type| value_type == ValueType::Text) {
            ValueType::Text
        } else if value_types().all(|value_type| value_type == ValueType::Boolean) {
            ValueType::Boolean
        } else {
            ValueType::Integer
        };

    let options = options
        .into_iter()
        .map(|(value, label)| (value.text, label))
        .collect();

    (options, value_type)
}

#[cfg(test)]
mod tests {
    use laravel::config::database::{ConnectionConfig, Database};
    use laravel::db::{DatabaseManager, Value as DatabaseValue};

    use super::{Filter, ValueType, parse_boolean, php_object};
    use serde_json::{Map, Value, json};

    fn value_type(filter: &Filter) -> ValueType {
        let super::Kind::Select(_, value_type, _) = &filter.kind else {
            panic!("not a select filter");
        };

        *value_type
    }

    #[test]
    fn it_infers_the_bound_type_from_the_option_keys() {
        assert_eq!(
            value_type(&Filter::select("category", [("office", "Office")])),
            ValueType::Text
        );
        assert_eq!(
            value_type(&Filter::select("active", [(1, "Yes"), (0, "No")])),
            ValueType::Integer
        );
        assert_eq!(
            value_type(&Filter::select("active", [(true, "Yes"), (false, "No")])),
            ValueType::Boolean
        );
    }

    #[test]
    fn it_binds_an_integer_filter_value_as_an_integer() {
        let connection = DatabaseManager::new(&Database::default(), std::env::temp_dir())
            .connect(ConnectionConfig::new("sqlite::memory:"))
            .unwrap();

        let filter = Filter::select("active", [(1, "Active"), (0, "Inactive")]);
        let sql = filter
            .apply(connection.table("products"), "0")
            .to_sql()
            .unwrap();

        assert_eq!(sql.bindings(), [DatabaseValue::BigInteger(Some(0))]);
    }

    #[test]
    fn it_matches_no_rows_for_a_value_of_the_wrong_type() {
        let connection = DatabaseManager::new(&Database::default(), std::env::temp_dir())
            .connect(ConnectionConfig::new("sqlite::memory:"))
            .unwrap();

        let filter = Filter::select("active", [(true, "Active"), (false, "Inactive")]);
        let sql = filter
            .apply(connection.table("products"), " 1")
            .to_sql()
            .unwrap();

        assert!(sql.bindings().is_empty());
    }

    #[test]
    fn it_reads_boolean_values_like_postgres_does() {
        assert_eq!(parse_boolean("1"), Some(true));
        assert_eq!(parse_boolean("FALSE"), Some(false));
        assert_eq!(parse_boolean("yes"), None);
    }

    #[test]
    fn it_encodes_sequential_integer_keys_as_a_list_like_php() {
        let mut map = Map::new();
        map.insert("0".to_owned(), json!("No"));
        map.insert("1".to_owned(), json!("Yes"));

        assert_eq!(php_object(map), json!(["No", "Yes"]));
        assert_eq!(php_object(Map::new()), Value::Array(Vec::new()));
    }
}
