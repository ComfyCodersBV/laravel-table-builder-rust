use std::sync::Arc;

use laravel::db::{Builder, col};
use laravel::str::Str;
use serde_json::{Map, Value, json};
use spatie_query_builder::AllowedFilter;

type Callback = Arc<dyn Fn(Builder, &str) -> Builder + Send + Sync>;

#[derive(Clone)]
enum Kind {
    Select(Vec<(String, String)>, Option<Callback>),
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
        K: Into<String>,
        L: Into<String>,
    {
        Self::new(key, Kind::Select(collect(options), None), true)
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
        K: Into<String>,
        L: Into<String>,
    {
        Self::new(
            key,
            Kind::Select(collect(options), Some(Arc::new(callback))),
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
        let Kind::Select(options, _) = &self.kind else {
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

    pub(crate) fn allowed(&self) -> AllowedFilter {
        match &self.kind {
            Kind::Select(_, None) => AllowedFilter::exact(&self.key),
            Kind::Select(_, Some(callback)) => {
                let callback = Arc::clone(callback);

                AllowedFilter::callback(&self.key, move |query, value| {
                    Ok(callback(query, &scalar(value)))
                })
            }
            Kind::Text => {
                let key = self.key.clone();

                AllowedFilter::callback(&self.key, move |query, value| {
                    Ok(query.filter(col(&key).like(format!("%{}%", scalar(value)))))
                })
            }
        }
    }
}

pub(crate) fn php_object(map: Map<String, Value>) -> Value {
    if map.is_empty() {
        return Value::Array(Vec::new());
    }

    Value::Object(map)
}

pub(crate) fn scalar(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(true) => "true".to_owned(),
        Value::Bool(false) => "false".to_owned(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn collect<K: Into<String>, L: Into<String>>(
    options: impl IntoIterator<Item = (K, L)>,
) -> Vec<(String, String)> {
    options
        .into_iter()
        .map(|(value, label)| (value.into(), label.into()))
        .collect()
}
