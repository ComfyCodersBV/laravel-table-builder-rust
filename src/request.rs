use serde_json::{Map, Value};

const MAXIMUM_NESTING: usize = 32;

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

fn parse_query(query_string: &str) -> Map<String, Value> {
    let mut query = Map::new();

    for (key, value) in form_urlencoded::parse(query_string.trim_start_matches('?').as_bytes()) {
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
        target.insert(key, Value::String(value));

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
    fn it_keeps_sparse_numeric_keys_as_an_object() {
        let request = TableRequest::from_url("http://localhost/?cols[5]=x&cols[]=y");

        assert_eq!(request.texts("cols"), ["x", "y"]);
        assert!(request.value("cols").unwrap().is_object());
    }
}
