mod common;

use std::sync::{Arc, Mutex};

use common::tables::FORBIDDEN_COLUMN_HEADER;
use laravel::db::{self, col};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tranquil_tools_table_builder::update_cells;

const APPLE: i64 = 1;
const STANDING_DESK: i64 = 2;
const DESK_LAMP: i64 = 3;
const INACTIVE: i64 = 4;
const GARDEN_HOSE: i64 = 9;

async fn batch_url(app: &Application, page: &str) -> String {
    let props: Value = app.get(page).await.assert_ok().json();

    local(props["inlineEdit"]["batchUrl"].as_str().unwrap())
}

fn local(url: &str) -> String {
    url.strip_prefix("http://localhost").unwrap().to_owned()
}

fn signed(table: &str) -> String {
    use base64::Engine;

    local(
        &laravel::url::signed_route(
            update_cells,
            [(
                "table".to_owned(),
                base64::engine::general_purpose::STANDARD.encode(table),
            )],
        )
        .unwrap(),
    )
}

async fn stored<V: laravel::db::Decode + Send + 'static>(id: i64, column: &str) -> V {
    db::table("products")
        .filter(col("id").eq(id))
        .value::<V>(column)
        .await
        .unwrap()
        .unwrap()
}

fn app_with_small_batches() -> Application {
    common::app_with(|provider| provider.inline_edit_batch_limit(2))
}

fn change(id: impl Into<Value>, column: &str, value: impl Into<Value>) -> Value {
    json!({
        "id": id.into(),
        "column": column,
        "value": value.into(),
    })
}

#[laravel::test(app = common::app)]
async fn every_cell_of_the_batch_is_saved_and_answers_its_value_and_display(app: Application) {
    let url = batch_url(&app, "/edit-products").await;

    app.post(&url)
        .json(json!({
            "changes": [
                change(APPLE, "name", "Pear"),
                change(STANDING_DESK, "category", "kitchen"),
                change(DESK_LAMP, "stock", "12"),
            ],
        }))
        .await
        .assert_ok()
        .assert_exact_json(json!({
            "updated": true,
            "cells": [
                { "id": APPLE, "column": "name", "value": "Pear", "display": "PEAR", "editable": true },
                { "id": STANDING_DESK, "column": "category", "value": "kitchen", "display": "kitchen", "editable": true },
                { "id": DESK_LAMP, "column": "stock", "value": 12, "display": 12, "editable": true },
            ],
        }));

    assert_eq!(stored::<String>(APPLE, "name").await, "Pear");
    assert_eq!(stored::<String>(STANDING_DESK, "category").await, "kitchen");
    assert_eq!(stored::<i64>(DESK_LAMP, "stock").await, 12);
}

#[laravel::test(app = common::app)]
async fn one_invalid_cell_saves_nothing_and_answers_422_per_index(app: Application) {
    let url = batch_url(&app, "/edit-products").await;

    let response = app
        .post(&url)
        .json(json!({
            "changes": [
                change(APPLE, "name", "Pear"),
                change(STANDING_DESK, "stock", 5000),
            ],
        }))
        .await;

    response
        .assert_status(422)
        .assert_invalid(&["changes.1.value"]);

    let errors: Value = response.json();
    assert!(errors["errors"].get("changes.0.value").is_none());
    assert_eq!(stored::<String>(APPLE, "name").await, "Office chair");
}

#[laravel::test(app = common::app)]
async fn a_refused_row_and_a_row_outside_the_query_are_marked_per_index(app: Application) {
    let url = batch_url(&app, "/edit-products").await;

    let response = app
        .post(&url)
        .json(json!({
            "changes": [
                change(GARDEN_HOSE, "stock", 3),
                change(INACTIVE, "name", "Pear"),
                change("abc", "name", "Pear"),
                change(APPLE, "name", "Pear"),
            ],
        }))
        .await;

    response.assert_status(422);

    let errors: Value = response.json();
    assert_eq!(
        errors["errors"]["changes.0.value"],
        json!(["You may not change this value."])
    );
    assert_eq!(
        errors["errors"]["changes.1.value"],
        json!(["This row no longer exists or is out of reach."])
    );
    assert_eq!(
        errors["errors"]["changes.2.value"],
        json!(["This row no longer exists or is out of reach."])
    );
    assert_eq!(stored::<String>(APPLE, "name").await, "Office chair");
}

#[laravel::test(app = common::app)]
async fn a_failing_save_rolls_back_the_cells_saved_before_it(app: Application) {
    let url = batch_url(&app, "/edit-products").await;

    app.post(&url)
        .json(json!({
            "changes": [
                change(APPLE, "name", "Pear"),
                change(STANDING_DESK, "price", 13),
            ],
        }))
        .await
        .assert_status(500);

    assert_eq!(stored::<String>(APPLE, "name").await, "Office chair");
}

#[laravel::test(app = common::app)]
async fn a_column_the_table_does_not_authorize_answers_403(app: Application) {
    let url = batch_url(&app, "/edit-products").await;

    app.post(&url)
        .header(FORBIDDEN_COLUMN_HEADER, "name")
        .json(json!({
            "changes": [
                change(APPLE, "category", "kitchen"),
                change(STANDING_DESK, "name", "Pear"),
            ],
        }))
        .await
        .assert_status(403);

    assert_eq!(stored::<String>(APPLE, "category").await, "office");
}

#[laravel::test(app = common::app)]
async fn a_table_that_does_not_override_authorize_edit_answers_403(app: Application) {
    app.post(signed("UnguardedEditTable"))
        .json(json!({ "changes": [change(APPLE, "name", "Pear")] }))
        .await
        .assert_status(403);
}

#[laravel::test(app = common::app)]
async fn a_column_that_is_not_editable_answers_404(app: Application) {
    let url = batch_url(&app, "/edit-products").await;

    app.post(&url)
        .json(json!({
            "changes": [
                change(APPLE, "name", "Pear"),
                change(STANDING_DESK, "sku", "X"),
            ],
        }))
        .await
        .assert_status(404);

    assert_eq!(stored::<String>(APPLE, "name").await, "Office chair");
}

#[laravel::test(app = app_with_small_batches)]
async fn a_batch_above_the_configured_limit_is_refused(app: Application) {
    let url = batch_url(&app, "/edit-products").await;
    let props: Value = app.get("/edit-products").await.json();

    assert_eq!(props["inlineEdit"]["batchLimit"], 2);

    app.post(&url)
        .json(json!({
            "changes": [
                change(APPLE, "name", "A"),
                change(APPLE, "name", "B"),
                change(APPLE, "name", "C"),
            ],
        }))
        .await
        .assert_status(422)
        .assert_invalid(&["changes"]);

    assert_eq!(stored::<String>(APPLE, "name").await, "Office chair");
}

#[laravel::test(app = common::app)]
async fn an_empty_malformed_or_unsigned_batch_is_refused(app: Application) {
    let url = batch_url(&app, "/edit-products").await;

    for (changes, error) in [
        (json!([]), "changes"),
        (
            json!([{ "id": [1], "column": "name", "value": "Pear" }]),
            "changes.0.id",
        ),
        (
            json!([{ "id": 1, "column": 5, "value": "Pear" }]),
            "changes.0.column",
        ),
        (json!([{ "id": 1, "column": "name" }]), "changes.0.value"),
        (json!(["name"]), "changes.0"),
    ] {
        app.post(&url)
            .json(json!({ "changes": changes }))
            .await
            .assert_status(422)
            .assert_invalid(&[error]);
    }

    app.post("/table/update-cells")
        .json(json!({ "changes": [change(APPLE, "name", "Pear")] }))
        .await
        .assert_status(403);
}

#[laravel::test(app = common::app)]
async fn the_inline_edit_props_send_the_signed_batch_url_and_limit(app: Application) {
    let props: Value = app.get("/edit-products").await.assert_ok().json();

    assert!(
        props["inlineEdit"]["batchUrl"]
            .as_str()
            .unwrap()
            .starts_with("http://localhost/table/update-cells?")
    );
    assert_eq!(props["inlineEdit"]["batchLimit"], 500);
    assert_eq!(props["columns"][0]["editable"]["nullable"], false);
    assert_eq!(props["columns"][4]["editable"]["nullable"], false);
    assert_eq!(props["columns"][3]["editable"]["nullable"], true);
}

#[laravel::test(app = common::app)]
async fn a_table_of_rows_refuses_a_batch(app: Application) {
    app.post(signed("EditableContactsTable"))
        .json(json!({ "changes": [change(1, "name", "Piet")] }))
        .await
        .assert_status(500);
}

#[laravel::test(app = common::app)]
async fn a_batch_reads_its_rows_with_the_same_queries_for_any_number_of_cells(app: Application) {
    let url = batch_url(&app, "/edit-products").await;
    let queries = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&queries);

    db::listen(move |query| {
        if query.sql.trim_start().to_lowercase().starts_with("select") {
            recorded.lock().unwrap().push(query.sql.to_string());
        }
    });

    for column in ["stock", "price"] {
        app.post(&url)
            .json(json!({ "changes": [change(APPLE, column, 1)] }))
            .await
            .assert_ok();

        let one = queries.lock().unwrap().len();
        queries.lock().unwrap().clear();

        app.post(&url)
            .json(json!({
                "changes": [
                    change(APPLE, column, 2),
                    change(STANDING_DESK, column, 3),
                    change(DESK_LAMP, column, 4),
                ],
            }))
            .await
            .assert_ok();

        assert_eq!(queries.lock().unwrap().len(), one, "{column}");
        queries.lock().unwrap().clear();
    }

    app.post(&url)
        .json(json!({ "changes": [change(APPLE, "stock", 5)] }))
        .await
        .assert_ok();

    let one = queries.lock().unwrap().len();
    queries.lock().unwrap().clear();

    app.post(&url)
        .json(json!({
            "changes": [
                change(APPLE, "stock", 6),
                change(APPLE, "name", "Pear"),
                change(APPLE, "category", "kitchen"),
            ],
        }))
        .await
        .assert_ok();

    assert_eq!(
        queries.lock().unwrap().len(),
        one,
        "one row, several columns"
    );
}
