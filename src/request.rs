use serde_json::{Map, Value};
use spatie_query_builder::QueryBuilderRequest;

use crate::Result;

#[derive(Debug, Clone, Default)]
pub struct TableRequest {
    url: String,
    query: Map<String, Value>,
}

impl TableRequest {
    pub fn new(url: impl Into<String>, query_string: &str) -> Result<Self> {
        Ok(Self {
            url: url.into(),
            query: QueryBuilderRequest::from_query(query_string)?
                .data()
                .clone(),
        })
    }

    pub fn from_url(full_url: &str) -> Result<Self> {
        let (url, query_string) = full_url.split_once('?').unwrap_or((full_url, ""));

        Self::new(url, query_string)
    }

    pub fn from_request(request: &laravel::http::Request) -> Result<Self> {
        Self::new(request.url(), request.uri().query().unwrap_or_default())
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub(crate) fn value(&self, key: &str) -> Option<&Value> {
        self.query.get(key)
    }

    pub(crate) fn text(&self, key: &str) -> Option<&str> {
        self.value(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
    }

    pub(crate) fn object(&self, key: &str) -> Option<&Map<String, Value>> {
        self.value(key).and_then(Value::as_object)
    }

    pub(crate) fn texts(&self, key: &str) -> Vec<String> {
        match self.value(key) {
            Some(Value::Array(values)) => values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            Some(Value::Object(values)) => values
                .values()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        }
    }

    pub(crate) fn query_pairs_without(&self, excluded_key: &str) -> Vec<(String, String)> {
        let mut pairs = Vec::new();

        for (key, value) in &self.query {
            if key != excluded_key {
                flatten(key, value, &mut pairs);
            }
        }

        pairs
    }
}

fn flatten(key: &str, value: &Value, pairs: &mut Vec<(String, String)>) {
    match value {
        Value::Object(values) => {
            for (child, value) in values {
                flatten(&format!("{key}[{child}]"), value, pairs);
            }
        }
        Value::Array(values) => {
            for (index, value) in values.iter().enumerate() {
                flatten(&format!("{key}[{index}]"), value, pairs);
            }
        }
        Value::String(text) => pairs.push((key.to_owned(), text.clone())),
        Value::Null => pairs.push((key.to_owned(), String::new())),
        other => pairs.push((key.to_owned(), other.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::TableRequest;

    #[test]
    fn it_reads_nested_filters_and_lists() {
        let request = TableRequest::from_url(
            "http://localhost/products?f[global]=desk%20lamp&cols[]=name&cols[]=price&page=2",
        )
        .unwrap();

        assert_eq!(request.url(), "http://localhost/products");
        assert_eq!(
            request.object("f").unwrap()["global"].as_str(),
            Some("desk lamp")
        );
        assert_eq!(request.texts("cols"), ["name", "price"]);
        assert_eq!(request.text("page"), Some("2"));
    }

    #[test]
    fn it_flattens_the_query_like_php_http_build_query() {
        let request =
            TableRequest::from_url("http://localhost/?f[a]=1&cols[]=x&cols[]=y&page=3").unwrap();

        assert_eq!(
            request.query_pairs_without("page"),
            [
                ("f[a]".to_owned(), "1".to_owned()),
                ("cols[0]".to_owned(), "x".to_owned()),
                ("cols[1]".to_owned(), "y".to_owned()),
            ]
        );
    }
}
