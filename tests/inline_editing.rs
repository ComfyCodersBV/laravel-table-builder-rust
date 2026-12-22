mod common;

use common::products_table;
use common::tables::{FORBIDDEN_COLUMN_HEADER, RECORDED_CALLS};
use laravel::db::{self, col};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tranquil_tools_table_builder::{Column, Editable, Error, TableRequest, update_cell};

const APPLE: i64 = 1;
const INACTIVE: i64 = 4;
const GARDEN_HOSE: i64 = 9;

async fn update_url(app: &Application, page: &str) -> String {
    let props: Value = app.get(page).await.assert_ok().json();

    local(props["inlineEdit"]["url"].as_str().unwrap())
}

fn local(url: &str) -> String {
    url.strip_prefix("http://localhost").unwrap().to_owned()
}

fn signed(table: &str) -> String {
    use base64::Engine;

    local(
        &laravel::url::signed_route(
            update_cell,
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

#[laravel::test(app = common::app)]
async fn every_row_sends_the_raw_value_of_the_cells_it_may_edit(app: Application) {
    let props: Value = app.get("/edit-products").await.assert_ok().json();

    assert!(
        props["inlineEdit"]["url"]
            .as_str()
            .unwrap()
            .starts_with("http://localhost/table/update-cell?")
    );
    assert_eq!(
        props["columns"][2]["editable"],
        json!({
            "type": "select",
            "options": [
                { "value": "office", "label": "Office" },
                { "value": "kitchen", "label": "Kitchen" },
                { "value": "garden", "label": "Garden" },
            ],
            "decimals": 0,
            "min": null,
            "max": null,
            "step": null,
            "placeholder": null,
            "nullable": true,
        })
    );
    assert_eq!(props["columns"][1]["editable"], Value::Null);

    let office_chair = props["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == APPLE)
        .unwrap();

    assert_eq!(office_chair["name"], "OFFICE CHAIR");
    assert_eq!(
        office_chair["__editable"],
        json!({
            "name": "Office chair",
            "category": "office",
            "stock": 4,
            "active": 1,
            "price": 249.0,
        })
    );

    let garden_hose = props["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == GARDEN_HOSE)
        .unwrap();

    assert!(garden_hose["__editable"].get("stock").is_none());
}

#[laravel::test(app = common::app)]
async fn columns_the_table_does_not_authorize_are_left_out(app: Application) {
    let props: Value = app
        .get("/edit-products")
        .header(FORBIDDEN_COLUMN_HEADER, "name")
        .await
        .assert_ok()
        .json();

    assert!(props["data"][0]["__editable"].get("name").is_none());
    assert!(props["data"][0]["__editable"].get("category").is_some());
}

#[laravel::test(app = common::app)]
async fn a_table_that_does_not_override_authorize_edit_offers_no_editing(app: Application) {
    let props: Value = app.get("/unguarded-edit").await.assert_ok().json();

    assert_eq!(props["inlineEdit"], Value::Null);
    assert!(props["data"][0].get("__editable").is_none());
    assert_eq!(props["columns"][0]["editable"]["type"], "text");

    app.post(signed("UnguardedEditTable"))
        .json(json!({ "id": APPLE, "column": "name", "value": "Pear" }))
        .await
        .assert_status(403);

    assert_eq!(stored::<String>(APPLE, "name").await, "Office chair");
}

#[laravel::test(app = common::app)]
async fn a_table_of_rows_offers_no_editing_and_refuses_an_update(app: Application) {
    let props: Value = app.get("/editable-contacts").await.assert_ok().json();

    assert_eq!(props["inlineEdit"], Value::Null);
    assert!(props["data"][0].get("__editable").is_none());

    app.post(signed("EditableContactsTable"))
        .json(json!({ "id": 1, "column": "name", "value": "Piet" }))
        .await
        .assert_status(500);
}

#[laravel::test(app = common::app)]
async fn an_editable_column_on_a_relation_needs_save_using(_app: Application) {
    let request = TableRequest::new("http://localhost/products", "");

    let error = products_table()
        .column(Column::new("supplier.name").editable(Editable::text()))
        .render(&request)
        .await
        .unwrap_err();

    assert!(matches!(error, Error::Definition(message) if message.contains("save_using")));
}

#[laravel::test(app = common::app)]
async fn a_text_cell_is_saved_and_answers_its_new_value_and_display(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    app.post(&url)
        .json(json!({ "id": APPLE, "column": "name", "value": "Pear" }))
        .await
        .assert_ok()
        .assert_exact_json(json!({
            "updated": true,
            "value": "Pear",
            "display": "PEAR",
            "editable": true,
        }));

    assert_eq!(stored::<String>(APPLE, "name").await, "Pear");
}

#[laravel::test(app = common::app)]
async fn a_text_value_that_breaks_the_rules_is_refused(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    for value in [json!(""), json!("Pineapple juice"), json!(5)] {
        app.post(&url)
            .json(json!({ "id": APPLE, "column": "name", "value": value }))
            .await
            .assert_status(422)
            .assert_invalid(&["value"]);
    }

    assert_eq!(stored::<String>(APPLE, "name").await, "Office chair");
}

#[laravel::test(app = common::app)]
async fn a_select_cell_stores_the_option_key_and_refuses_other_values(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    app.post(&url)
        .json(json!({ "id": APPLE, "column": "category", "value": "kitchen" }))
        .await
        .assert_ok();

    assert_eq!(stored::<String>(APPLE, "category").await, "kitchen");

    app.post(&url)
        .json(json!({ "id": APPLE, "column": "category", "value": "attic" }))
        .await
        .assert_status(422)
        .assert_invalid(&["value"]);
}

#[laravel::test(app = common::app)]
async fn a_number_outside_its_bounds_or_with_too_many_decimals_is_refused(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    for (column, value) in [
        ("stock", json!(-1)),
        ("stock", json!(1001)),
        ("stock", json!(1.5)),
        ("stock", json!("ten")),
        ("price", json!(1.234)),
    ] {
        app.post(&url)
            .json(json!({ "id": APPLE, "column": column, "value": value }))
            .await
            .assert_status(422)
            .assert_invalid(&["value"]);
    }

    assert_eq!(stored::<i64>(APPLE, "stock").await, 4);
    assert!(
        !RECORDED_CALLS
            .lock()
            .unwrap()
            .iter()
            .any(|call| call[0] == "save" && [json!(1.234), json!(1.23)].contains(&call[2]))
    );
}

#[laravel::test(app = common::app)]
async fn an_integer_within_its_bounds_is_saved(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    app.post(&url)
        .json(json!({ "id": APPLE, "column": "stock", "value": "1000" }))
        .await
        .assert_ok()
        .assert_json(json!({ "value": 1000 }));

    assert_eq!(stored::<i64>(APPLE, "stock").await, 1000);
}

#[laravel::test(app = common::app)]
async fn a_toggle_is_saved_as_a_boolean_and_refuses_anything_else(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    app.post(&url)
        .json(json!({ "id": APPLE, "column": "active", "value": "0" }))
        .await
        .assert_ok();

    assert_eq!(stored::<i64>(APPLE, "active").await, 0);

    app.post(&url)
        .json(json!({ "id": 2, "column": "active", "value": "yes" }))
        .await
        .assert_status(422)
        .assert_invalid(&["value"]);
}

#[laravel::test(app = common::app)]
async fn save_using_gets_the_row_and_the_rounded_value_instead_of_saving(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    app.post(&url)
        .json(json!({ "id": APPLE, "column": "price", "value": "12.5" }))
        .await
        .assert_ok();

    assert!(
        RECORDED_CALLS
            .lock()
            .unwrap()
            .contains(&json!(["save", APPLE, 12.5]))
    );
    assert!((stored::<f64>(APPLE, "price").await - 249.0).abs() < f64::EPSILON);
}

#[laravel::test(app = common::app)]
async fn a_column_the_table_does_not_authorize_answers_403(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    app.post(&url)
        .header(FORBIDDEN_COLUMN_HEADER, "name")
        .json(json!({ "id": APPLE, "column": "name", "value": "Pear" }))
        .await
        .assert_status(403);

    assert_eq!(stored::<String>(APPLE, "name").await, "Office chair");
}

#[laravel::test(app = common::app)]
async fn a_row_the_column_may_not_be_edited_on_answers_403(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    app.post(&url)
        .json(json!({ "id": GARDEN_HOSE, "column": "stock", "value": 3 }))
        .await
        .assert_status(403);

    assert_eq!(stored::<i64>(GARDEN_HOSE, "stock").await, 9);
}

#[laravel::test(app = common::app)]
async fn a_row_outside_the_query_or_an_unknown_key_answers_404(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    for id in [json!(INACTIVE), json!(999), json!("abc")] {
        app.post(&url)
            .json(json!({ "id": id, "column": "name", "value": "Pear" }))
            .await
            .assert_status(404);
    }

    assert_eq!(stored::<String>(INACTIVE, "name").await, "Filing cabinet");
}

#[laravel::test(app = common::app)]
async fn a_column_that_is_not_editable_answers_404(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    app.post(&url)
        .json(json!({ "id": APPLE, "column": "sku", "value": "X" }))
        .await
        .assert_status(404);
}

#[laravel::test(app = common::app)]
async fn an_unsigned_or_malformed_request_is_refused(app: Application) {
    app.post("/table/update-cell")
        .json(json!({ "id": APPLE, "column": "name", "value": "Pear" }))
        .await
        .assert_status(403);

    let url = update_url(&app, "/edit-products").await;

    app.post(&url)
        .json(json!({ "id": [1], "column": "" }))
        .await
        .assert_status(422)
        .assert_invalid(&["id", "column", "value"]);
}

#[laravel::test(app = common::app)]
async fn a_request_that_does_not_expect_json_is_redirected_back(app: Application) {
    let url = update_url(&app, "/edit-products").await;

    app.post(&url)
        .from("/edit-products")
        .form([("id", "1"), ("column", "name"), ("value", "Pear")])
        .await
        .assert_redirect_to("/edit-products");

    assert_eq!(stored::<String>(APPLE, "name").await, "Pear");
}
