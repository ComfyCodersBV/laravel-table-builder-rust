use std::cmp::Ordering;

use serde_json::{Map, Value};

const MAXIMUM_NESTING: usize = 32;
const MAXIMUM_INPUT_VARIABLES: usize = 1000;
const LARAVEL_INVISIBLE_CHARACTERS: &[char] = &[
    '\u{0009}',
    '\u{0020}',
    '\u{00A0}',
    '\u{00AD}',
    '\u{034F}',
    '\u{061C}',
    '\u{115F}',
    '\u{1160}',
    '\u{17B4}',
    '\u{17B5}',
    '\u{180E}',
    '\u{2000}',
    '\u{2001}',
    '\u{2002}',
    '\u{2003}',
    '\u{2004}',
    '\u{2005}',
    '\u{2006}',
    '\u{2007}',
    '\u{2008}',
    '\u{2009}',
    '\u{200A}',
    '\u{200B}',
    '\u{200C}',
    '\u{200D}',
    '\u{200E}',
    '\u{200F}',
    '\u{202F}',
    '\u{205F}',
    '\u{2060}',
    '\u{2061}',
    '\u{2062}',
    '\u{2063}',
    '\u{2064}',
    '\u{2065}',
    '\u{206A}',
    '\u{206B}',
    '\u{206C}',
    '\u{206D}',
    '\u{206E}',
    '\u{206F}',
    '\u{3000}',
    '\u{2800}',
    '\u{3164}',
    '\u{FEFF}',
    '\u{FFA0}',
    '\u{1D159}',
    '\u{1D173}',
    '\u{1D174}',
    '\u{1D175}',
    '\u{1D176}',
    '\u{1D177}',
    '\u{1D178}',
    '\u{1D179}',
    '\u{1D17A}',
    '\u{E0020}',
];

#[derive(Debug, Clone, Default)]
pub struct TableRequest {
    url: String,
    query: Map<String, Value>,
}

impl TableRequest {
    pub fn new(url: impl Into<String>, query_string: &str) -> Self {
        Self {
            url: url.into(),
            query: parse_query(query_string),
        }
    }

    pub fn from_url(full_url: &str) -> Self {
        let (url, query_string) = full_url.split_once('?').unwrap_or((full_url, ""));

        Self::new(url, query_string)
    }

    pub fn from_request(request: &laravel::http::Request) -> Self {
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

    pub(crate) fn with_posted_state(&self, state: &str, keys: &[String]) -> Self {
        let posted = parse_query(state);

        let mut query: Map<String, Value> = self
            .query
            .iter()
            .filter(|(key, _)| !keys.contains(key))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();

        for key in keys {
            if let Some(value) = posted.get(key) {
                query.insert(key.clone(), value.clone());
            }
        }

        Self {
            url: self.url.clone(),
            query,
        }
    }

    pub(crate) fn signed_query_pairs(
        &self,
        excluded_keys: &[&str],
        extra: Vec<(String, String)>,
    ) -> Vec<(String, String)> {
        let mut entries: Vec<(String, Value)> = self
            .query
            .iter()
            .filter(|(key, _)| !excluded_keys.contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();

        for (key, value) in extra {
            entries.retain(|(existing, _)| *existing != key);
            entries.push((key, Value::String(value)));
        }

        entries.sort_by(|(first, _), (second, _)| php_key_order(first, second));

        let mut pairs = Vec::new();

        for (key, value) in &entries {
            flatten(key, value, &mut pairs);
        }

        pairs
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

fn php_key_order(first: &str, second: &str) -> Ordering {
    match (php_integer_key(first), php_integer_key(second)) {
        (Some(first), Some(second)) => first.cmp(&second),
        _ => first.cmp(second),
    }
}

fn php_integer_key(key: &str) -> Option<i64> {
    let integer = key.parse::<i64>().ok()?;

    (integer.to_string() == key).then_some(integer)
}

fn parse_query(query_string: &str) -> Map<String, Value> {
    let mut query = Map::new();

    for (key, value) in form_urlencoded::parse(query_string.trim_start_matches('?').as_bytes())
        .take(MAXIMUM_INPUT_VARIABLES)
    {
        let Some(path) = key_path(&key) else {
            continue;
        };

        insert(&mut query, &path, value.into_owned());
    }

    query
        .into_iter()
        .map(|(key, value)| (key, into_lists(value)))
        .collect()
}

fn key_path(key: &str) -> Option<Vec<String>> {
    let (base, mut rest) = match key.find('[') {
        Some(index) if key[index..].contains(']') => (&key[..index], &key[index..]),
        _ => (key, ""),
    };

    let base: String = base
        .chars()
        .map(|character| match character {
            ' ' | '.' | '[' => '_',
            other => other,
        })
        .collect();

    if base.is_empty() {
        return None;
    }

    let mut path = vec![base];

    while let Some(segment) = rest.strip_prefix('[') {
        let Some(end) = segment.find(']') else {
            break;
        };

        path.push(segment[..end].to_owned());
        rest = &segment[end + 1..];

        if path.len() > MAXIMUM_NESTING {
            return None;
        }
    }

    Some(path)
}

fn insert(target: &mut Map<String, Value>, path: &[String], value: String) {
    let Some((segment, rest)) = path.split_first() else {
        return;
    };

    let key = if segment.is_empty() {
        next_index(target).to_string()
    } else {
        segment.clone()
    };

    if rest.is_empty() {
        target.insert(key, through_global_middleware(&value));

        return;
    }

    let child = target
        .entry(key)
        .and_modify(|existing| {
            if !existing.is_object() {
                *existing = Value::Object(Map::new());
            }
        })
        .or_insert_with(|| Value::Object(Map::new()));

    if let Value::Object(child) = child {
        insert(child, rest, value);
    }
}

fn through_global_middleware(value: &str) -> Value {
    let trimmed = value.trim_matches(|character: char| {
        character.is_whitespace()
            || character == '\0'
            || LARAVEL_INVISIBLE_CHARACTERS.contains(&character)
    });

    if trimmed.is_empty() {
        return Value::Null;
    }

    Value::String(trimmed.to_owned())
}

fn next_index(map: &Map<String, Value>) -> u64 {
    map.keys()
        .filter_map(|key| key.parse::<u64>().ok())
        .max()
        .map_or(0, |index| index + 1)
}

fn into_lists(value: Value) -> Value {
    let Value::Object(map) = value else {
        return value;
    };

    let is_list = map
        .keys()
        .enumerate()
        .all(|(index, key)| key == &index.to_string());

    if is_list {
        return Value::Array(map.into_values().map(into_lists).collect());
    }

    Value::Object(
        map.into_iter()
            .map(|(key, value)| (key, into_lists(value)))
            .collect(),
    )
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
        Value::Null => {}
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
        );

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
        let request = TableRequest::from_url("http://localhost/?f[a]=1&cols[]=x&cols[]=y&page=3");

        assert_eq!(
            request.query_pairs_without("page"),
            [
                ("f[a]".to_owned(), "1".to_owned()),
                ("cols[0]".to_owned(), "x".to_owned()),
                ("cols[1]".to_owned(), "y".to_owned()),
            ]
        );
    }

    #[test]
    fn it_never_fails_on_malformed_or_deeply_nested_keys() {
        let nested = format!("a{}=1", "[x]".repeat(40));
        let request = TableRequest::from_url(&format!(
            "http://localhost/?sort[=name&page[2=3&{nested}&f[q]=1&f[q][x]=2"
        ));

        assert_eq!(request.text("sort_"), Some("name"));
        assert_eq!(request.text("page_2"), Some("3"));
        assert!(request.value("a").is_none());
        assert_eq!(request.object("f").unwrap()["q"]["x"].as_str(), Some("2"));
    }

    #[test]
    fn it_signs_the_query_sorted_like_php_ksort_without_unsigned_keys() {
        let request = TableRequest::from_url(
            "http://localhost/?zeta=1&signature=x&f[b]=2&f[a]=1&10=a&9=b&action=old",
        );

        assert_eq!(
            request.signed_query_pairs(
                &["signature", "action"],
                vec![("action".to_owned(), "MA==".to_owned())],
            ),
            [
                ("9".to_owned(), "b".to_owned()),
                ("10".to_owned(), "a".to_owned()),
                ("action".to_owned(), "MA==".to_owned()),
                ("f[b]".to_owned(), "2".to_owned()),
                ("f[a]".to_owned(), "1".to_owned()),
                ("zeta".to_owned(), "1".to_owned()),
            ]
        );
    }

    #[test]
    fn a_posted_state_replaces_only_the_given_keys() {
        let request = TableRequest::from_url("http://localhost/?f[a]=1&sort=name&page=2");
        let state = request.with_posted_state(
            "?f[b]=2&page=9&table=x",
            &["f".to_owned(), "sort".to_owned()],
        );

        assert!(state.value("sort").is_none());
        assert_eq!(state.text("page"), Some("2"));
        assert_eq!(state.object("f").unwrap()["b"], "2");
        assert!(state.object("f").unwrap().get("a").is_none());
        assert!(state.value("table").is_none());
    }

    #[test]
    fn it_reads_at_most_1000_variables_like_php_max_input_vars() {
        let query = vec!["f[]=x"; 5000].join("&");
        let request = TableRequest::new("http://localhost/", &query);

        assert_eq!(request.texts("f").len(), 1000);
    }

    #[test]
    fn it_keeps_sparse_numeric_keys_as_an_object() {
        let request = TableRequest::from_url("http://localhost/?cols[5]=x&cols[]=y");

        assert_eq!(request.texts("cols"), ["x", "y"]);
        assert!(request.value("cols").unwrap().is_object());
    }

    #[test]
    fn it_trims_values_and_drops_empty_ones_like_the_laravel_middleware() {
        let request = TableRequest::from_url(
            "http://localhost/products?search=%20%20desk%E2%80%8B%20&f[name]=%20%20&f[team]=&page=2",
        );

        assert_eq!(request.text("search"), Some("desk"));
        assert!(request.object("f").unwrap()["name"].is_null());
        assert!(request.object("f").unwrap()["team"].is_null());
        assert_eq!(
            request.query_pairs_without("page"),
            [("search".to_owned(), "desk".to_owned())]
        );
    }
}
