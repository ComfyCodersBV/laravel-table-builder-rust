mod common;

use common::tables::{PURGE_PERMISSION, RECORDED_CALLS};
use common::{Product, products_table};
use laravel::db::{self, col};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};
use tranquil_tools_table_builder::{BulkAction, Error, TableRequest, bulk_action};

const ALL_ROWS: &str = "*";
const KEPT_BY_THE_DEFAULT_FILTER: &str = "Chef's knife";

async fn bulk_url(app: &Application, page: &str, index: usize) -> String {
    let props: Value = app.get(page).await.assert_ok().json();
    let url = props["bulkActions"][index]["url"]
        .as_str()
        .unwrap_or_else(|| panic!("no bulk action {index} on {page}: {props}"));

    url.strip_prefix("http://localhost").unwrap().to_owned()
}

async fn names() -> Vec<String> {
    db::table("products")
        .order_by(col("id").asc())
        .get::<Product>()
        .await
        .unwrap()
        .into_iter()
        .map(|product| product.name)
        .collect()
}

async fn count() -> u64 {
    db::table("products").count().await.unwrap()
}

async fn names_in(category: &str) -> Vec<String> {
    db::table("products")
        .filter(col("category").eq(category))
        .order_by(col("id").asc())
        .get::<Product>()
        .await
        .unwrap()
        .into_iter()
        .map(|product| product.name)
        .collect()
}

fn signed(pairs: &[(&str, &str)]) -> String {
    laravel::url::signed_route(
        bulk_action,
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
async fn it_performs_the_action_for_the_posted_ids(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;

    app.post(&url)
        .json(json!({ "ids": [1, 2] }))
        .await
        .assert_ok()
        .assert_exact_json(json!({ "performed": true }));

    assert_eq!(count().await, 14);
    assert!(!names().await.contains(&"Office chair".to_owned()));
}

#[laravel::test(app = common::app)]
async fn a_form_post_redirects_back_to_the_page(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;

    app.post(&url)
        .from("/products")
        .form([("ids[]", "1")])
        .await
        .assert_redirect_to("/products");

    assert_eq!(count().await, 15);
}

#[laravel::test(app = common::app)]
async fn an_inertia_request_is_redirected_back_to_the_page(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;

    app.post(&url)
        .from("/products")
        .header("accept", "text/html, application/xhtml+xml")
        .header("x-requested-with", "XMLHttpRequest")
        .header("x-inertia", "true")
        .json(json!({ "ids": [1] }))
        .header("accept", "text/html, application/xhtml+xml")
        .await
        .assert_redirect();

    assert_eq!(count().await, 15);
}

#[laravel::test(app = common::app)]
async fn all_rows_follow_the_filters_of_the_signed_page(app: Application) {
    let url = bulk_url(&app, "/products?products_filter[category]=office", 0).await;

    app.post(&url)
        .json(json!({ "ids": [ALL_ROWS] }))
        .await
        .assert_ok();

    assert!(names_in("office").await.is_empty());
    assert_eq!(names_in("kitchen").await.len(), 4);
    assert_eq!(names_in("garden").await.len(), 6);
}

#[laravel::test(app = common::app)]
async fn all_rows_follow_the_search_of_the_signed_page(app: Application) {
    let url = bulk_url(&app, "/products?products_filter[global]=desk", 0).await;

    app.post(&url)
        .json(json!({ "ids": [ALL_ROWS] }))
        .await
        .assert_ok();

    assert!(
        !names()
            .await
            .iter()
            .any(|name| name.contains("Desk") || name.contains("desk"))
    );
    assert_eq!(count().await, 13);
}

#[laravel::test(app = common::app)]
async fn the_posted_state_replaces_the_filters_of_the_signed_page(app: Application) {
    let url = bulk_url(&app, "/products?products_filter[category]=office", 0).await;

    app.post(&url)
        .json(json!({ "ids": [ALL_ROWS], "state": "products_filter%5Bcategory%5D=kitchen" }))
        .await
        .assert_ok();

    assert_eq!(names_in("kitchen").await, [KEPT_BY_THE_DEFAULT_FILTER]);
    assert_eq!(names_in("office").await.len(), 6);
}

#[laravel::test(app = common::app)]
async fn an_empty_posted_state_clears_the_filters(app: Application) {
    let url = bulk_url(&app, "/products?products_filter[category]=office", 0).await;

    app.post(&url)
        .json(json!({ "ids": [ALL_ROWS], "state": "" }))
        .await
        .assert_ok();

    assert_eq!(names().await, [KEPT_BY_THE_DEFAULT_FILTER]);
}

#[laravel::test(app = common::app)]
async fn only_the_sort_and_filters_are_taken_from_the_posted_state(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;

    app.post(&url)
        .json(json!({
            "ids": [ALL_ROWS],
            "state": format!(
                "products_filter%5Bcategory%5D=kitchen&table={}&action={}",
                base64("GuardedProductsTable"),
                base64("1"),
            ),
        }))
        .await
        .assert_ok();

    assert_eq!(names_in("kitchen").await, [KEPT_BY_THE_DEFAULT_FILTER]);
    assert_eq!(count().await, 13);
}

#[laravel::test(app = common::app)]
async fn a_star_in_a_map_of_ids_is_not_every_row(app: Application) {
    let url = bulk_url(&app, "/sku-products", 0).await;

    app.post(&url)
        .json(json!({ "ids": { "a": ALL_ROWS } }))
        .await
        .assert_ok();

    app.post(&url)
        .from("/sku-products")
        .form([("ids[a]", ALL_ROWS)])
        .await
        .assert_redirect();

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn the_body_cannot_replace_the_signed_table_action_or_filters(app: Application) {
    let url = bulk_url(&app, "/products?products_filter[category]=office", 0).await;

    app.post(&url)
        .json(json!({
            "ids": [ALL_ROWS],
            "table": base64("SkuProductsTable"),
            "action": base64("1"),
            "products_filter": { "category": "kitchen" },
        }))
        .await
        .assert_ok();

    assert!(names_in("office").await.is_empty());
    assert_eq!(names_in("kitchen").await.len(), 4);
}

#[laravel::test(app = common::app)]
async fn the_posted_state_is_ignored_for_explicit_ids(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;

    app.post(&url)
        .json(json!({ "ids": [1], "state": "products_filter%5Bcategory%5D=kitchen" }))
        .await
        .assert_ok();

    assert_eq!(count().await, 15);
    assert_eq!(names_in("kitchen").await.len(), 4);
}

#[laravel::test(app = common::app)]
async fn explicit_ids_are_not_narrowed_by_the_filters_of_the_page_as_in_php(app: Application) {
    let url = bulk_url(&app, "/products?products_filter[category]=office", 0).await;

    app.post(&url).json(json!({ "ids": [5] })).await.assert_ok();

    assert!(!names().await.contains(&"Chef's knife".to_owned()));
}

#[laravel::test(app = common::app)]
async fn ids_outside_the_query_of_the_signed_table_are_left_alone(app: Application) {
    let url = bulk_url(&app, "/category-products/office", 0).await;

    app.post(&url)
        .json(json!({ "ids": [1, 5, 9] }))
        .await
        .assert_ok();

    assert_eq!(count().await, 15);
    assert_eq!(names_in("kitchen").await.len(), 4);
    assert_eq!(names_in("garden").await.len(), 6);

    app.post(&url)
        .json(json!({ "ids": [ALL_ROWS] }))
        .await
        .assert_ok();

    assert!(names_in("office").await.is_empty());
    assert_eq!(count().await, 10);
}

#[laravel::test(app = common::app)]
async fn swapped_signed_parameters_are_rejected(app: Application) {
    let url = bulk_url(&app, "/category-products/office", 0).await;
    let office = base64(r#"{"category":"office"}"#);
    let kitchen = base64(r#"{"category":"kitchen"}"#);

    assert!(url.contains(&form_urlencoded::byte_serialize(office.as_bytes()).collect::<String>()));

    let swapped = url.replace(
        &form_urlencoded::byte_serialize(office.as_bytes()).collect::<String>(),
        &form_urlencoded::byte_serialize(kitchen.as_bytes()).collect::<String>(),
    );

    app.post(&swapped)
        .json(json!({ "ids": [ALL_ROWS] }))
        .await
        .assert_forbidden();

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn a_tampered_signature_is_rejected(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;

    app.post(format!("{url}0"))
        .json(json!({ "ids": [1] }))
        .await
        .assert_forbidden();

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn a_query_changed_after_signing_is_rejected(app: Application) {
    let url = bulk_url(&app, "/products?products_filter[category]=office", 0).await;

    app.post(format!("{url}&extra=1"))
        .json(json!({ "ids": [1] }))
        .await
        .assert_forbidden();

    let widened = url.replace("products_filter%5Bcategory%5D=office&", "");

    assert_ne!(widened, url);

    app.post(&widened)
        .json(json!({ "ids": [ALL_ROWS] }))
        .await
        .assert_forbidden();

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn an_unsigned_request_is_rejected(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;
    let (unsigned, _) = url.split_once("&signature=").unwrap();

    app.post(unsigned)
        .json(json!({ "ids": [1] }))
        .await
        .assert_forbidden();

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn another_table_smuggled_into_a_signed_url_is_rejected(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;
    let encoded =
        |name: &str| form_urlencoded::byte_serialize(base64(name).as_bytes()).collect::<String>();

    let smuggled = url.replace(&encoded("ProductsTable"), &encoded("SkuProductsTable"));

    assert_ne!(smuggled, url);

    app.post(&smuggled)
        .json(json!({ "ids": [ALL_ROWS] }))
        .await
        .assert_forbidden();

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn the_endpoint_checks_the_signature_without_the_middleware(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;
    let moved = url.replace("/table/bulk-action", "/unguarded/bulk-action");
    let (unsigned, _) = moved.split_once("&signature=").unwrap();

    for url in [moved.as_str(), unsigned] {
        app.post(url)
            .json(json!({ "ids": [ALL_ROWS] }))
            .await
            .assert_forbidden();
    }

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn an_expired_signature_is_rejected(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;

    assert!(url.contains("expires="));

    app.travel(721.minutes());

    app.post(&url)
        .json(json!({ "ids": [1] }))
        .await
        .assert_forbidden();

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn a_signature_still_works_before_it_expires(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;

    app.travel(719.minutes());

    app.post(&url).json(json!({ "ids": [1] })).await.assert_ok();

    assert_eq!(count().await, 15);
}

#[laravel::test(app = common::app)]
async fn a_cross_site_request_without_a_csrf_token_is_rejected(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;

    app.post(&url)
        .header("sec-fetch-site", "cross-site")
        .json(json!({ "ids": [1] }))
        .await
        .assert_status(419);

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn only_an_action_marked_as_button_asks_for_a_button(app: Application) {
    let props: Value = app.get("/products").await.assert_ok().json();
    let buttons: Vec<(&Value, &Value)> = props["bulkActions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|action| (&action["label"], &action["button"]))
        .collect();

    assert_eq!(
        buttons,
        vec![
            (&json!("Delete selected"), &json!(false)),
            (&json!("Move to category"), &json!(false)),
            (&json!("Deactivate"), &json!(true)),
        ]
    );
}

#[laravel::test(app = common::app)]
async fn only_an_action_with_an_icon_sends_one(app: Application) {
    let props: Value = app.get("/products").await.assert_ok().json();
    let icons: Vec<&Value> = props["bulkActions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|action| &action["icon"])
        .collect();

    assert_eq!(icons, vec![&Value::Null, &Value::Null, &json!("archive")]);
}

#[laravel::test(app = common::app)]
async fn an_unauthorized_action_is_left_out_of_the_props(app: Application) {
    let props: Value = app.get("/guarded-products").await.assert_ok().json();
    let actions = props["bulkActions"].as_array().unwrap();

    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0]["label"], "Touch");
    assert_eq!(actions[0]["key"], "1");

    let props: Value = app
        .get("/guarded-products")
        .header("x-permission", PURGE_PERMISSION)
        .await
        .assert_ok()
        .json();

    assert_eq!(props["bulkActions"][0]["label"], "Purge");
    assert_eq!(props["bulkActions"][0]["key"], "0");
}

#[laravel::test(app = common::app)]
async fn an_unauthorized_action_is_refused_by_the_endpoint(app: Application) {
    let props: Value = app
        .get("/guarded-products")
        .header("x-permission", PURGE_PERMISSION)
        .await
        .json();
    let url = props["bulkActions"][0]["url"]
        .as_str()
        .unwrap()
        .strip_prefix("http://localhost")
        .unwrap()
        .to_owned();

    app.post(&url)
        .json(json!({ "ids": [ALL_ROWS] }))
        .await
        .assert_forbidden();

    assert_eq!(count().await, 16);

    app.post(&url)
        .header("x-permission", PURGE_PERMISSION)
        .json(json!({ "ids": [1] }))
        .await
        .assert_ok();

    assert_eq!(count().await, 15);
}

#[laravel::test(app = common::app)]
async fn an_action_the_table_does_not_have_is_not_found(app: Application) {
    let url = signed(&[
        ("action", &base64("9")),
        ("slug", "missing"),
        ("table", &base64("ProductsTable")),
    ]);

    app.post(&url)
        .json(json!({ "ids": [1] }))
        .await
        .assert_not_found();

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn a_table_that_is_not_registered_is_not_found(app: Application) {
    let url = signed(&[
        ("action", &base64("0")),
        ("table", &base64("UnregisteredProductsTable")),
    ]);

    app.post(&url)
        .json(json!({ "ids": [1] }))
        .await
        .assert_not_found();

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn parameters_that_cannot_be_decoded_are_not_found(app: Application) {
    let url = signed(&[
        ("action", &base64("0")),
        ("table", &base64("CategoryProductsTable")),
        ("params", "not-base64-json!"),
    ]);

    app.post(&url)
        .json(json!({ "ids": [ALL_ROWS] }))
        .await
        .assert_not_found();

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn missing_ids_are_a_validation_error(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;

    app.post(&url)
        .json(json!({ "ids": [] }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["ids"]);

    app.post(&url)
        .json(json!({ "ids": "1" }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["ids"]);

    app.post(&url)
        .json(json!({ "ids": [[1]] }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["ids"]);

    app.post(&url)
        .json(json!({ "ids": [1], "state": 5 }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["state"]);

    app.post(&url)
        .from("/products")
        .form([("name", "x")])
        .await
        .assert_redirect_back_with_errors(&["ids"]);

    assert_eq!(count().await, 16);
}

#[laravel::test(app = common::app)]
async fn more_than_1000_ids_are_a_validation_error(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;
    let ids: Vec<u64> = (1..=1001).collect();

    app.post(&url)
        .json(json!({ "ids": ids }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["ids"]);

    assert_eq!(count().await, 16);

    let ids: Vec<u64> = (1..=1000).collect();

    app.post(&url).json(json!({ "ids": ids })).await.assert_ok();

    assert_eq!(count().await, 0);
}

#[laravel::test(app = common::app)]
async fn ids_that_do_not_fit_an_integer_row_key_are_a_validation_error(app: Application) {
    let url = bulk_url(&app, "/products", 0).await;

    for ids in [json!(["abc"]), json!([1, "2x"]), json!([1.5])] {
        app.post(&url)
            .json(json!({ "ids": ids }))
            .await
            .assert_unprocessable()
            .assert_invalid(&["ids"]);
    }

    assert_eq!(count().await, 16);

    app.post(&url)
        .from("/products")
        .form([("ids[]", "1"), ("ids[]", "2")])
        .await
        .assert_redirect_to("/products");

    assert_eq!(count().await, 14);
}

#[laravel::test(app = common::app)]
async fn numeric_ids_match_a_text_row_key_as_text(app: Application) {
    let url = bulk_url(&app, "/sku-products", 0).await;

    app.post(&url)
        .json(json!({ "ids": [123, "DK-200"] }))
        .await
        .assert_ok();

    assert_eq!(count().await, 15);
}

#[laravel::test(app = common::app)]
async fn a_choice_moves_the_rows(app: Application) {
    let url = bulk_url(&app, "/products", 1).await;

    app.post(&url)
        .json(json!({ "ids": [1, 2], "choice": "garden" }))
        .await
        .assert_ok();

    assert_eq!(names_in("garden").await.len(), 8);
}

#[laravel::test(app = common::app)]
async fn a_missing_or_unknown_choice_is_a_validation_error(app: Application) {
    let url = bulk_url(&app, "/products", 1).await;

    for choice in [json!(null), json!("attic"), json!(["garden"]), json!("")] {
        app.post(&url)
            .json(json!({ "ids": [1], "choice": choice }))
            .await
            .assert_unprocessable()
            .assert_invalid(&["choice"]);
    }

    app.post(&url)
        .json(json!({ "ids": [1] }))
        .await
        .assert_unprocessable()
        .assert_invalid(&["choice"]);

    assert_eq!(names_in("garden").await.len(), 6);
}

#[laravel::test(app = common::app)]
async fn the_callbacks_get_the_ids_and_the_choice_in_order(app: Application) {
    let url = bulk_url(&app, "/guarded-products", 0).await;

    app.post(&url)
        .json(json!({ "ids": [2, 1], "choice": 2 }))
        .await
        .assert_ok();

    let calls = RECORDED_CALLS.lock().unwrap().clone();

    assert_eq!(
        calls,
        [
            json!(["before", [2, 1], "2"]),
            json!(["each", 1, "2"]),
            json!(["each", 2, "2"]),
            json!(["after", [2, 1], "2"]),
        ]
    );
}

#[laravel::test(app = common::app)]
async fn text_row_keys_select_and_page_through_the_rows(app: Application) {
    let url = bulk_url(&app, "/sku-products", 0).await;

    app.post(&url)
        .json(json!({ "ids": ["DK-200", "CH-100"] }))
        .await
        .assert_ok();

    assert_eq!(count().await, 14);
    assert!(!names().await.contains(&"Standing desk".to_owned()));

    app.post(&url)
        .json(json!({ "ids": [ALL_ROWS] }))
        .await
        .assert_ok();

    assert_eq!(count().await, 0);
}

#[laravel::test(app = common::app)]
async fn all_rows_are_paged_through_once_each(app: Application) {
    let rows: Vec<_> = (100..1_150_i64)
        .map(|id| {
            db::values! {
                id: id,
                name: format!("Extra {id}"),
                sku: format!("EX-{id}"),
                category: "office",
                price: 1.0,
                stock: 1,
                active: 1,
            }
        })
        .collect();

    db::table("products").insert(rows).await.unwrap();

    let url = bulk_url(&app, "/category-products/office", 0).await;

    app.post(&url)
        .json(json!({ "ids": [ALL_ROWS] }))
        .await
        .assert_ok();

    assert!(names_in("office").await.is_empty());
    assert_eq!(count().await, 10);
}

#[laravel::test(app = common::app)]
async fn a_table_with_bulk_actions_must_render_through_its_definition(_app: Application) {
    let result = products_table()
        .bulk_action(BulkAction::new("Delete"))
        .render(&TableRequest::new("http://localhost/products", ""))
        .await;

    assert!(matches!(result, Err(Error::Definition(_))), "{result:?}");
}

#[laravel::test(app = common::app)]
async fn a_definition_that_is_not_registered_cannot_render_bulk_actions(app: Application) {
    let props: Value = app.get("/unregistered-products").await.json();

    assert!(
        props["error"]
            .as_str()
            .is_some_and(|error| error.contains("not registered")),
        "{props}"
    );
}
