mod common;

use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};

const PHP_PROPS: &str = include_str!("fixtures/php-props.json");
const SCENARIOS: &str = include_str!("fixtures/scenarios.json");
const PHP_PROPS_FILE_VARIABLE: &str = "PHP_PROPS_FILE";
const FROZEN_NOW: &str = "2026-10-18T23:30:00Z";

fn scenarios() -> Map<String, Value> {
    let scenarios = serde_json::from_str::<Value>(SCENARIOS)
        .unwrap()
        .as_object()
        .unwrap()
        .clone();

    assert!(!scenarios.is_empty(), "the scenario fixture is empty");

    scenarios
}

fn php_fixtures() -> Vec<(String, Value)> {
    let mut fixtures = vec![(
        "tests/fixtures/php-props.json".to_owned(),
        serde_json::from_str::<Value>(PHP_PROPS).unwrap(),
    )];

    if let Some(path) = std::env::var_os(PHP_PROPS_FILE_VARIABLE).filter(|path| !path.is_empty()) {
        let contents = std::fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!(
                "{PHP_PROPS_FILE_VARIABLE} {} unreadable: {error}",
                path.display()
            )
        });

        fixtures.push((
            path.to_string_lossy().into_owned(),
            serde_json::from_str::<Value>(&contents).unwrap(),
        ));
    }

    fixtures
}

fn freeze_the_clock_like_the_php_fixture(app: &Application) {
    app.travel_to(FROZEN_NOW.parse::<laravel::time::Timestamp>().unwrap());
}

async fn rust_props(app: &Application, query: &str) -> Value {
    let uri = if query.is_empty() {
        "/products".to_owned()
    } else {
        format!("/products?{query}")
    };

    let response = app.get(&uri).await;

    response.assert_ok();
    response.json()
}

fn normalize_urls(value: &Value) -> Value {
    match value {
        Value::String(text) if text.starts_with("http://") => {
            let (path, query) = text.split_once('?').unwrap_or((text, ""));
            let pairs: Vec<Value> = form_urlencoded::parse(query.as_bytes())
                .map(|(key, value)| json!([key, value]))
                .collect();

            json!({ "url": path, "query": pairs })
        }
        Value::Array(items) => Value::Array(items.iter().map(normalize_urls).collect()),
        Value::Object(object) => Value::Object(
            object
                .iter()
                .map(|(key, value)| (key.clone(), normalize_urls(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn differences(path: &str, expected: &Value, actual: &Value, found: &mut Vec<String>) {
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) => {
            for key in expected
                .keys()
                .chain(actual.keys().filter(|key| !expected.contains_key(*key)))
            {
                differences(
                    &format!("{path}.{key}"),
                    expected.get(key).unwrap_or(&Value::Null),
                    actual.get(key).unwrap_or(&Value::Null),
                    found,
                );
            }

            let expected_keys: Vec<&String> = expected.keys().collect();
            let actual_keys: Vec<&String> = actual.keys().collect();

            if expected_keys != actual_keys {
                found.push(format!(
                    "{path}: key order {expected_keys:?} != {actual_keys:?}"
                ));
            }
        }
        (Value::Array(expected), Value::Array(actual)) if expected.len() == actual.len() => {
            for (index, (expected, actual)) in expected.iter().zip(actual).enumerate() {
                differences(&format!("{path}[{index}]"), expected, actual, found);
            }
        }
        (expected, actual) if expected != actual => {
            found.push(format!("{path}: php {expected} != rust {actual}"));
        }
        _ => {}
    }
}

#[laravel::test(app = common::app)]
async fn every_scenario_matches_the_php_props_once_urls_are_decoded(app: Application) {
    freeze_the_clock_like_the_php_fixture(&app);

    let mut report = Vec::new();

    for (fixture, props) in php_fixtures() {
        for (scenario, query) in scenarios() {
            let expected = normalize_urls(&props[&scenario]);
            let actual = normalize_urls(&rust_props(&app, query.as_str().unwrap()).await);

            let mut found = Vec::new();
            differences(
                &format!("{fixture}: {scenario}"),
                &expected,
                &actual,
                &mut found,
            );
            report.extend(found);
        }
    }

    assert!(report.is_empty(), "props differ:\n{}", report.join("\n"));
}

#[laravel::test(app = common::app)]
async fn raw_props_match_php_including_urls(app: Application) {
    freeze_the_clock_like_the_php_fixture(&app);

    let mut report = Vec::new();

    for (fixture, props) in php_fixtures() {
        for (scenario, query) in scenarios() {
            let expected = &props[&scenario];
            let actual = rust_props(&app, query.as_str().unwrap()).await;

            let mut found = Vec::new();
            differences(
                &format!("{fixture}: {scenario}"),
                expected,
                &actual,
                &mut found,
            );
            report.extend(found);
        }
    }

    assert!(
        report.is_empty(),
        "raw props differ:\n{}",
        report.join("\n")
    );
}
