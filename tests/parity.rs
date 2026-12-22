mod common;

use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};

const PHP_PROPS: &str = include_str!("fixtures/php-props.json");
const SCENARIOS: &str = include_str!("fixtures/scenarios.json");
const PHP_PROPS_FILE_VARIABLE: &str = "PHP_PROPS_FILE";
const PHP_EXPORT: &str = include_str!("fixtures/php-export.csv");
const PHP_EXPORT_FILE_VARIABLE: &str = "PHP_EXPORT_FILE";
const EXPORT_QUERY: &str = "products_filter[active]=1&products_sort=-price";
const FROZEN_NOW: &str = "2026-10-18T23:30:00Z";
const OPTIONS_SCENARIO_PREFIX: &str = "options_";
const CONTACTS_SCENARIO_PREFIX: &str = "contacts_";
const NORMALIZED_SCENARIO_PREFIX: &str = "normalized_";
const MULTIPLE_SCENARIO_PREFIX: &str = "multiple_";
const TOGGLE_SCENARIO_PREFIX: &str = "toggle_";
const EDITABLE_SCENARIO_PREFIX: &str = "editable_";
const POWER_SCENARIO_PREFIX: &str = "power_";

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
    fixture_files(
        "tests/fixtures/php-props.json",
        PHP_PROPS,
        PHP_PROPS_FILE_VARIABLE,
    )
    .into_iter()
    .map(|(path, contents)| (path, serde_json::from_str::<Value>(&contents).unwrap()))
    .collect()
}

fn fixture_files(committed: &str, contents: &str, variable: &str) -> Vec<(String, String)> {
    let mut fixtures = vec![(committed.to_owned(), contents.to_owned())];

    if let Some(path) = std::env::var_os(variable).filter(|path| !path.is_empty()) {
        let contents = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{variable} {} unreadable: {error}", path.display()));

        fixtures.push((path.to_string_lossy().into_owned(), contents));
    }

    fixtures
}

fn freeze_the_clock_like_the_php_fixture(app: &Application) {
    app.travel_to(FROZEN_NOW.parse::<laravel::time::Timestamp>().unwrap());
}

fn scenario_path(scenario: &str) -> &'static str {
    if scenario.starts_with(OPTIONS_SCENARIO_PREFIX) {
        return "/products-with-options";
    }

    if scenario.starts_with(CONTACTS_SCENARIO_PREFIX) {
        return "/contacts";
    }

    if scenario.starts_with(NORMALIZED_SCENARIO_PREFIX) {
        return "/normalized-products";
    }

    if scenario.starts_with(MULTIPLE_SCENARIO_PREFIX) {
        return "/multiple-products";
    }

    if scenario.starts_with(EDITABLE_SCENARIO_PREFIX) {
        return "/editable-products";
    }

    if scenario.starts_with(TOGGLE_SCENARIO_PREFIX) {
        return "/toggle-products";
    }

    if scenario.starts_with(POWER_SCENARIO_PREFIX) {
        return "/power-products";
    }

    "/products"
}

async fn rust_props(app: &Application, scenario: &str, query: &str) -> Value {
    let path = scenario_path(scenario);
    let uri = if query.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{query}")
    };

    let response = app.get(&uri).await;

    response.assert_ok();
    response.json()
}

fn top_level_key(key: &str) -> &str {
    key.split_once('[').map_or(key, |(top, _)| top)
}

async fn signature_state(app: &Application, url: &str) -> String {
    let path = url.strip_prefix("http://localhost").unwrap_or(url);
    let body: Value = app.get(path).await.json();

    body["signature"]
        .as_str()
        .unwrap_or("unreadable")
        .to_owned()
}

fn without_signature(url: &str) -> Value {
    let (base, query) = url.split_once('?').unwrap_or((url, ""));

    let mut pairs: Vec<(String, String)> = form_urlencoded::parse(query.as_bytes())
        .filter(|(key, _)| key != "signature")
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();

    pairs.sort_by(|(first, _), (second, _)| top_level_key(first).cmp(top_level_key(second)));

    json!({
        "url": base,
        "signature": "checked",
        "query": pairs.iter().map(|(key, value)| json!([key, value])).collect::<Vec<_>>(),
    })
}

async fn normalize_export_url(
    app: &Application,
    side: &str,
    location: &str,
    props: &mut Value,
    report: &mut Vec<String>,
) {
    if props["export"].is_null() {
        return;
    }

    let Some(url) = props["export"]["url"].as_str().map(str::to_owned) else {
        report.push(format!("{location}.export.url: {side} sent no url"));
        return;
    };

    let status = app
        .get(url.strip_prefix("http://localhost").unwrap_or(&url))
        .await
        .status();

    if status != 200 {
        report.push(format!(
            "{location}.export.url: {side} url answers {status}: {url}"
        ));
    }

    props["export"]["url"] = without_signature(&url);
}

async fn normalize_signed_url(
    app: &Application,
    side: &str,
    location: &str,
    (props, feature, field): (&mut Value, &str, &str),
    report: &mut Vec<String>,
) {
    if props[feature].is_null() {
        return;
    }

    let Some(url) = props[feature][field].as_str().map(str::to_owned) else {
        report.push(format!("{location}.{feature}.{field}: {side} sent no url"));
        return;
    };

    let state = signature_state(app, &url).await;

    if state != "valid" {
        report.push(format!(
            "{location}.{feature}.{field}: {side} signature is {state}: {url}"
        ));
    }

    props[feature][field] = without_signature(&url);
}

async fn normalize_reorder_url(
    app: &Application,
    side: &str,
    location: &str,
    props: &mut Value,
    report: &mut Vec<String>,
) {
    normalize_signed_url(app, side, location, (props, "reorder", "url"), report).await;
}

async fn normalize_inline_edit_url(
    app: &Application,
    side: &str,
    location: &str,
    props: &mut Value,
    report: &mut Vec<String>,
) {
    normalize_signed_url(app, side, location, (props, "inlineEdit", "url"), report).await;
    normalize_signed_url(
        app,
        side,
        location,
        (props, "inlineEdit", "batchUrl"),
        report,
    )
    .await;
}

async fn normalize_signed_urls(
    app: &Application,
    side: &str,
    location: &str,
    props: &mut Value,
    report: &mut Vec<String>,
) {
    normalize_export_url(app, side, location, props, report).await;
    normalize_reorder_url(app, side, location, props, report).await;
    normalize_inline_edit_url(app, side, location, props, report).await;

    let Some(actions) = props["bulkActions"].as_array_mut() else {
        return;
    };

    for (index, action) in actions.iter_mut().enumerate() {
        let Some(url) = action["url"].as_str().map(str::to_owned) else {
            report.push(format!(
                "{location}.bulkActions[{index}].url: {side} sent no url"
            ));
            continue;
        };

        let state = signature_state(app, &url).await;

        if state != "valid" {
            report.push(format!(
                "{location}.bulkActions[{index}].url: {side} signature is {state}: {url}"
            ));
        }

        action["url"] = without_signature(&url);
    }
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
            let location = format!("{fixture}: {scenario}");

            let mut expected = props[&scenario].clone();
            let mut actual = rust_props(&app, &scenario, query.as_str().unwrap()).await;

            normalize_signed_urls(&app, "php", &location, &mut expected, &mut report).await;
            normalize_signed_urls(&app, "rust", &location, &mut actual, &mut report).await;

            let expected = normalize_urls(&expected);
            let actual = normalize_urls(&actual);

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
            let location = format!("{fixture}: {scenario}");

            let mut expected = props[&scenario].clone();
            let mut actual = rust_props(&app, &scenario, query.as_str().unwrap()).await;

            normalize_signed_urls(&app, "php", &location, &mut expected, &mut report).await;
            normalize_signed_urls(&app, "rust", &location, &mut actual, &mut report).await;

            let mut found = Vec::new();
            differences(&location, &expected, &actual, &mut found);
            report.extend(found);
        }
    }

    assert!(
        report.is_empty(),
        "raw props differ:\n{}",
        report.join("\n")
    );
}

#[laravel::test(app = common::app)]
async fn the_exported_csv_matches_the_php_export(app: Application) {
    freeze_the_clock_like_the_php_fixture(&app);

    let props = rust_props(&app, "default", "").await;
    let url = props["export"]["url"].as_str().unwrap();
    let path = url.strip_prefix("http://localhost").unwrap();

    let response = app.get(format!("{path}&{EXPORT_QUERY}")).await;
    response.assert_ok();

    let csv = response.text();

    for (fixture, expected) in fixture_files(
        "tests/fixtures/php-export.csv",
        PHP_EXPORT,
        PHP_EXPORT_FILE_VARIABLE,
    ) {
        assert_eq!(csv, expected, "the export differs from {fixture}");
    }
}
