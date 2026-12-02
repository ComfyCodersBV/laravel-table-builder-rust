use serde_json::{Map, Value};

pub(crate) fn get<'item>(item: &'item Value, key: &str) -> Option<&'item Value> {
    key.split('.')
        .try_fold(item, |target, segment| match target {
            Value::Object(object) => object.get(segment),
            Value::Array(items) => segment
                .parse::<usize>()
                .ok()
                .and_then(|index| items.get(index)),
            _ => None,
        })
}

pub(crate) fn set(item: &mut Value, key: &str, value: Value) {
    let segments: Vec<&str> = key.split('.').collect();

    set_segments(item, &segments, value);
}

pub(crate) fn export_value(item: &Value, key: &str) -> Value {
    if let Some((relation, column)) = key.rsplit_once('.')
        && let Some(Value::Array(related)) = get(item, relation)
    {
        let values: Vec<String> = related
            .iter()
            .map(|model| plain_string(model.get(column).unwrap_or(&Value::Null)))
            .collect();

        return Value::String(values.join("\n"));
    }

    get(item, key).cloned().unwrap_or(Value::Null)
}

fn set_segments(target: &mut Value, segments: &[&str], value: Value) {
    let Some((segment, rest)) = segments.split_first() else {
        return;
    };

    if let Value::Array(items) = target {
        if let Some(element) = segment
            .parse::<usize>()
            .ok()
            .and_then(|index| items.get_mut(index))
        {
            if rest.is_empty() {
                *element = value;
            } else {
                set_segments(element, rest, value);
            }

            return;
        }

        *target = Value::Object(indexed(std::mem::take(items)));
    }

    if !target.is_object() {
        *target = Value::Object(Map::new());
    }

    let Value::Object(object) = target else {
        return;
    };

    if rest.is_empty() {
        object.insert((*segment).to_owned(), value);
        return;
    }

    let child = object
        .entry((*segment).to_owned())
        .or_insert_with(|| Value::Object(Map::new()));

    set_segments(child, rest, value);
}

fn indexed(items: Vec<Value>) -> Map<String, Value> {
    items
        .into_iter()
        .enumerate()
        .map(|(index, item)| (index.to_string(), item))
        .collect()
}

fn plain_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(true) => "1".to_owned(),
        Value::Bool(false) => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{export_value, get, set};

    #[test]
    fn it_reads_a_nested_value_like_data_get() {
        let item = json!({ "supplier": { "name": "Contoso" }, "tags": [{ "name": "new" }] });

        assert_eq!(get(&item, "supplier.name"), Some(&json!("Contoso")));
        assert_eq!(get(&item, "tags.0.name"), Some(&json!("new")));
        assert_eq!(get(&item, "tags.name"), None);
        assert_eq!(get(&json!({ "supplier": null }), "supplier.name"), None);
    }

    #[test]
    fn it_replaces_a_missing_or_null_parent_with_an_object_like_data_set() {
        let mut item = json!({ "supplier": null });

        set(&mut item, "supplier.name", json!("None"));
        set(&mut item, "maker.country.code", json!("NL"));

        assert_eq!(
            item,
            json!({ "supplier": { "name": "None" }, "maker": { "country": { "code": "NL" } } })
        );
    }

    #[test]
    fn it_turns_a_list_into_an_object_when_the_key_is_not_an_index_like_data_set() {
        let mut item = json!({ "tags": [{ "name": "new" }] });

        set(&mut item, "tags.name", json!("x"));

        assert_eq!(
            item,
            json!({ "tags": { "0": { "name": "new" }, "name": "x" } })
        );
    }

    #[test]
    fn it_joins_the_values_of_a_many_relation_for_the_export() {
        let item = json!({ "tags": [{ "name": "new" }, { "name": null }, { "name": 3 }] });

        assert_eq!(export_value(&item, "tags.name"), json!("new\n\n3"));
    }
}
