mod common;

use common::products_table;
use common::tables::REORDER_PERMISSION;
use laravel::db::{self, col};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};
use tranquil_tools_table_builder::{Reorder, TableRequest, reorder};

const OFFICE_IDS: [i64; 6] = [1, 2, 3, 4, 11, 14];

async fn reorder_url(app: &Application, page: &str) -> String {
    let props: Value = app.get(page).await.assert_ok().json();

    local_url(&props["reorder"]["url"])
}

fn local_url(url: &Value) -> String {
    url.as_str()
        .unwrap_or_else(|| panic!("no reorder url in {url}"))
        .strip_prefix("http://localhost")
        .unwrap()
        .to_owned()
}

async fn order_of(category: &str) -> Vec<i64> {
    db::table("products")
        .filter(col("category").eq(category))
        .order_by(col("sort_order").asc())
        .order_by(col("id").asc())
        .pluck::<i64>("id")
        .await
        .unwrap()
}

async fn positions_of(ids: &[i64]) -> Vec<i64> {
    let mut positions = Vec::new();

    for id in ids {
        positions.push(
            db::table("products")
                .filter(col("id").eq(*id))
                .value::<i64>("sort_order")
                .await
                .unwrap()
                .unwrap(),
        );
    }

    positions
}

fn signed(pairs: &[(&str, &str)]) -> String {
    laravel::url::signed_route(
        reorder,
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect::<Vec<_>>(),
    )
    .unwrap()
    .strip_prefix("http://localhost")
    .unwrap()
    .to_owned()
}

fn base64(text: &str) -> String {
    use base64::Engine;

    base64::engine::general_purpose::STANDARD.encode(text)
}

#[laravel::test(app = common::app)]
async fn the_props_send_the_column_the_row_key_and_a_signed_url(app: Application) {
    let props: Value = app.get("/office-reorder").await.assert_ok().json();
    let url = props["reorder"]["url"].as_str().unwrap();

    assert_eq!(props["reorder"]["column"], "sort_order");
    assert_eq!(props["reorder"]["key"], "id");
    assert!(url.starts_with("http://localhost/table/reorder?"), "{url}");
    assert!(
        url.contains("expires=") && url.contains("signature="),
        "{url}"
    );

    let props: Value = app.get("/sku-products").await.assert_ok().json();

    assert_eq!(props["reorder"]["key"], "sku");
}

#[laravel::test(app = common::app)]
async fn a_table_rendered_without_its_definition_sends_its_own_url_or_none(_app: Application) {
    let request = TableRequest::new("http://localhost/products", "");

    let props = products_table()
        .reorderable(Reorder::new().column("position"))
        .render(&request)
        .await
        .unwrap();

    assert_eq!(
        props["reorder"],
        json!({ "column": "position", "key": "id", "url": null })
    );

    let props = products_table()
        .reorderable(Reorder::new().url("/products/reorder"))
        .render(&request)
        .await
        .unwrap();

    assert_eq!(props["reorder"]["url"], "/products/reorder");

    let props = products_table().render(&request).await.unwrap();

    assert_eq!(props["reorder"], Value::Null);
}

#[laravel::test(app = common::app)]
async fn a_row_moves_down_to_the_position_of_the_target_row(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;

    app.post(&url)
        .json(json!({ "id": 1, "to": 3 }))
        .await
        .assert_ok()
        .assert_exact_json(json!({ "reordered": true }));

    assert_eq!(order_of("office").await, [2, 3, 1, 4, 11, 14]);
    assert_eq!(
        positions_of(&[2, 3, 1, 4, 11, 14]).await,
        [1, 2, 3, 4, 5, 6]
    );
}

#[laravel::test(app = common::app)]
async fn a_row_moves_up_to_the_position_of_the_target_row(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;

    app.post(&url)
        .json(json!({ "id": "14", "to": "2" }))
        .await
        .assert_ok();

    assert_eq!(order_of("office").await, [1, 14, 2, 3, 4, 11]);
}

#[laravel::test(app = common::app)]
async fn rows_of_other_tables_keep_their_position(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;

    app.post(&url)
        .json(json!({ "id": 14, "to": 1 }))
        .await
        .assert_ok();

    assert_eq!(positions_of(&[5, 9, 16]).await, [5, 9, 16]);
}

#[laravel::test(app = common::app)]
async fn tied_positions_are_numbered_in_the_order_of_the_default_sort(app: Application) {
    db::table("products")
        .update(db::values! { sort_order: 0 })
        .await
        .unwrap();

    let by_name_desc = db::table("products")
        .order_by(col("name").desc())
        .pluck::<i64>("id")
        .await
        .unwrap();

    let props: Value = app
        .get("/guarded-reorder")
        .header("x-permission", REORDER_PERMISSION)
        .await
        .assert_ok()
        .json();

    app.post(local_url(&props["reorder"]["url"]))
        .header("x-permission", REORDER_PERMISSION)
        .json(json!({ "id": by_name_desc[0], "to": by_name_desc[2] }))
        .await
        .assert_ok();

    let mut expected = by_name_desc.clone();
    let moved = expected.remove(0);
    expected.insert(2, moved);

    let actual = db::table("products")
        .order_by(col("sort_order").asc())
        .pluck::<i64>("id")
        .await
        .unwrap();

    assert_eq!(actual, expected);
}

#[laravel::test(app = common::app)]
async fn tied_positions_follow_the_order_of_the_query_before_the_default_sort(app: Application) {
    db::table("products")
        .filter(col("category").eq("office"))
        .update(db::values! { sort_order: 0 })
        .await
        .unwrap();

    let url = reorder_url(&app, "/named-office-reorder").await;

    app.post(&url)
        .json(json!({ "id": 14, "to": 11 }))
        .await
        .assert_ok();

    assert_eq!(order_of("office").await, [3, 11, 14, 4, 1, 2]);
    assert_eq!(
        positions_of(&[3, 11, 14, 4, 1, 2]).await,
        [1, 2, 3, 4, 5, 6]
    );
}

#[laravel::test(app = common::app)]
async fn text_row_keys_are_moved_by_their_key(app: Application) {
    let url = reorder_url(&app, "/sku-products").await;

    app.post(&url)
        .json(json!({ "id": "LP-300", "to": "CH-100" }))
        .await
        .assert_ok();

    assert_eq!(positions_of(&[3, 1, 2]).await, [1, 2, 3]);
}

#[laravel::test(app = common::app)]
async fn a_form_post_redirects_back_to_the_page(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;

    app.post(&url)
        .from("/office-reorder")
        .form([("id", "3"), ("to", "1")])
        .await
        .assert_redirect_to("/office-reorder");

    assert_eq!(order_of("office").await, [3, 1, 2, 4, 11, 14]);
}

#[laravel::test(app = common::app)]
async fn a_row_outside_the_query_of_the_table_is_a_validation_error(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;

    for body in [json!({ "id": 5, "to": 1 }), json!({ "id": 1, "to": 5 })] {
        app.post(&url)
            .json(body)
            .await
            .assert_unprocessable()
            .assert_invalid(&["id"]);
    }

    assert_eq!(order_of("office").await, OFFICE_IDS);
    assert_eq!(positions_of(&[5]).await, [5]);
}

#[laravel::test(app = common::app)]
async fn an_unknown_row_is_a_validation_error(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;

    app.post(&url)
        .json(json!({ "id": 99, "to": 1 }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["id"]);

    app.post(&url)
        .json(json!({ "id": "01", "to": 2 }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["id"]);

    assert_eq!(order_of("office").await, OFFICE_IDS);
}

#[laravel::test(app = common::app)]
async fn a_row_moved_onto_itself_changes_nothing_as_in_php(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;

    app.post(&url)
        .json(json!({ "id": 99, "to": "99" }))
        .await
        .assert_ok();

    assert_eq!(positions_of(&OFFICE_IDS).await, OFFICE_IDS);
}

#[laravel::test(app = common::app)]
async fn missing_or_invalid_keys_are_a_validation_error(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;

    for body in [
        json!({}),
        json!({ "id": null, "to": " " }),
        json!({ "id": 1.5, "to": true }),
        json!({ "id": [1], "to": { "row": 2 } }),
    ] {
        app.post(&url)
            .json(body)
            .await
            .assert_unprocessable()
            .assert_invalid(&["id", "to"]);
    }

    app.post(&url)
        .from("/office-reorder")
        .form([("name", "x")])
        .await
        .assert_redirect_back_with_errors(&["id", "to"]);

    assert_eq!(order_of("office").await, OFFICE_IDS);
}

#[laravel::test(app = common::app)]
async fn an_unsigned_or_tampered_url_is_rejected(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;
    let (unsigned, _) = url.split_once("&signature=").unwrap();

    for url in [
        unsigned.to_owned(),
        format!("{url}0"),
        format!("{url}&extra=1"),
    ] {
        app.post(&url)
            .json(json!({ "id": 1, "to": 3 }))
            .await
            .assert_forbidden();
    }

    assert_eq!(order_of("office").await, OFFICE_IDS);
}

#[laravel::test(app = common::app)]
async fn another_table_smuggled_into_a_signed_url_is_rejected(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;
    let encoded =
        |name: &str| form_urlencoded::byte_serialize(base64(name).as_bytes()).collect::<String>();

    let smuggled = url.replace(&encoded("OfficeReorderTable"), &encoded("SkuProductsTable"));

    assert_ne!(smuggled, url);

    app.post(&smuggled)
        .json(json!({ "id": "LP-300", "to": "CH-100" }))
        .await
        .assert_forbidden();

    assert_eq!(positions_of(&[3, 1]).await, [3, 1]);
}

#[laravel::test(app = common::app)]
async fn the_endpoint_checks_the_signature_without_the_middleware(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;
    let moved = url.replace("/table/reorder", "/unguarded/reorder");
    let (unsigned, _) = moved.split_once("&signature=").unwrap();

    for url in [moved.as_str(), unsigned] {
        app.post(url)
            .json(json!({ "id": 1, "to": 3 }))
            .await
            .assert_forbidden();
    }

    assert_eq!(order_of("office").await, OFFICE_IDS);
}

#[laravel::test(app = common::app)]
async fn an_expired_signature_is_rejected(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;

    app.travel(721.minutes());

    app.post(&url)
        .json(json!({ "id": 1, "to": 3 }))
        .await
        .assert_forbidden();

    assert_eq!(order_of("office").await, OFFICE_IDS);
}

#[laravel::test(app = common::app)]
async fn a_cross_site_request_without_a_csrf_token_is_rejected(app: Application) {
    let url = reorder_url(&app, "/office-reorder").await;

    app.post(&url)
        .header("sec-fetch-site", "cross-site")
        .json(json!({ "id": 1, "to": 3 }))
        .await
        .assert_status(419);

    assert_eq!(order_of("office").await, OFFICE_IDS);
}

#[laravel::test(app = common::app)]
async fn an_unauthorized_reorder_is_left_out_of_the_props_and_refused(app: Application) {
    let props: Value = app.get("/guarded-reorder").await.assert_ok().json();

    assert_eq!(props["reorder"], Value::Null);

    let props: Value = app
        .get("/guarded-reorder")
        .header("x-permission", REORDER_PERMISSION)
        .await
        .assert_ok()
        .json();
    let url = local_url(&props["reorder"]["url"]);

    app.post(&url)
        .json(json!({ "id": 2, "to": 1 }))
        .await
        .assert_forbidden();

    assert_eq!(positions_of(&[1, 2]).await, [1, 2]);

    app.post(&url)
        .header("x-permission", REORDER_PERMISSION)
        .json(json!({ "id": 2, "to": 1 }))
        .await
        .assert_ok();

    assert_eq!(positions_of(&[2, 1]).await, [1, 2]);
}

#[laravel::test(app = common::app)]
async fn a_table_without_reordering_or_registration_is_not_found(app: Application) {
    for table in ["GuardedProductsTable", "UnregisteredProductsTable"] {
        app.post(signed(&[("table", &base64(table))]))
            .json(json!({ "id": 2, "to": 1 }))
            .await
            .assert_not_found();
    }

    assert_eq!(positions_of(&[1, 2]).await, [1, 2]);
}
