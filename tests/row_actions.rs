mod common;

use common::Product;
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tranquil_tools_table_builder::{Column, Error, Method, RowAction, Table, TableRequest};

fn request(query: &str) -> TableRequest {
    TableRequest::new("http://localhost/products", query)
}

fn products() -> Table<Product> {
    Table::for_query(db::table("products"))
        .name("products")
        .with_global_search(["name"])
        .column(Column::new("name"))
}

#[laravel::test(app = common::app)]
async fn a_table_without_row_actions_sends_an_empty_list(_app: Application) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["rowActions"], json!([]));
}

#[laravel::test(app = common::app)]
async fn a_row_without_visible_actions_gets_an_empty_list(_app: Application) {
    let props = products()
        .row_action(
            RowAction::new("Edit")
                .url("/edit")
                .visible_when(|product: &Product| product.id == 1),
        )
        .default_sort("id")
        .render(&request("products_filter[global]=chair"))
        .await
        .unwrap();

    assert_eq!(props["rowActions"][0][0]["key"], "edit");

    let rows = props["data"].as_array().unwrap().len();
    let props = products()
        .row_action(RowAction::new("Edit").url("/edit").visible(false))
        .render(&request("products_filter[global]=chair"))
        .await
        .unwrap();

    assert_eq!(props["rowActions"], json!(vec![json!([]); rows]));
}

#[laravel::test(app = common::app)]
async fn an_action_with_the_key_of_an_earlier_one_replaces_it_in_its_place(_app: Application) {
    let props = products()
        .row_action(RowAction::new("Edit").url("/first"))
        .row_action(RowAction::new("Show").url("/show"))
        .row_action(RowAction::new("Change").key("edit").url("/second"))
        .row_action(RowAction::new("Copy").key("").url("/copy"))
        .render(&request("products_filter[global]=chair"))
        .await
        .unwrap();

    let actions: Vec<(&str, &str)> = props["rowActions"][0]
        .as_array()
        .unwrap()
        .iter()
        .map(|action| {
            (
                action["key"].as_str().unwrap(),
                action["url"].as_str().unwrap(),
            )
        })
        .collect();

    assert_eq!(
        actions,
        [("edit", "/second"), ("show", "/show"), ("copy", "/copy")]
    );
}

#[laravel::test(app = common::app)]
async fn an_action_carries_the_raw_row_key_of_its_row(_app: Application) {
    let props = products()
        .row_key("name")
        .row_action(RowAction::new("Edit").url("/edit"))
        .render(&request("products_filter[global]=jerry"))
        .await
        .unwrap();

    assert_eq!(
        props["rowActions"][0][0]["rowKey"],
        r#"Tom & Jerry "mug" <set>"#
    );
}

#[laravel::test(app = common::app)]
async fn a_row_without_a_key_sends_its_actions_without_a_row_key(_app: Application) {
    let props = products()
        .row_key("missing")
        .row_action(RowAction::new("Edit").url("/edit"))
        .render(&request("products_filter[global]=chair"))
        .await
        .unwrap();

    assert_eq!(props["rowActions"][0][0].get("rowKey"), None);
}

#[laravel::test(app = common::app)]
async fn an_action_without_a_url_is_a_definition_error(_app: Application) {
    let result = products()
        .row_action(RowAction::new("Edit"))
        .render(&request(""))
        .await;

    assert!(matches!(result, Err(Error::Definition(_))), "{result:?}");
}

#[laravel::test(app = common::app)]
async fn a_download_with_another_method_than_get_is_a_definition_error(_app: Application) {
    let result = products()
        .row_action(
            RowAction::new("Export")
                .url("/export")
                .method(Method::Post)
                .download(),
        )
        .render(&request(""))
        .await;

    assert!(matches!(result, Err(Error::Definition(_))), "{result:?}");
}

#[laravel::test(app = common::app)]
async fn an_empty_url_leaves_the_action_out(_app: Application) {
    let props = products()
        .row_action(RowAction::new("Edit").url_for(|_: &Product| String::new()))
        .render(&request("products_filter[global]=chair"))
        .await
        .unwrap();

    assert_eq!(props["rowActions"][0], Value::Array(Vec::new()));
}

#[laravel::test(app = common::app)]
async fn only_an_action_that_opens_in_a_new_tab_carries_new_tab(_app: Application) {
    let props = products()
        .row_action(RowAction::new("Edit").url("/edit"))
        .row_action(
            RowAction::new("Preview")
                .url_for(|product: &Product| format!("/products/{}/preview", product.id))
                .new_tab(),
        )
        .render(&request("products_filter[global]=chair"))
        .await
        .unwrap();

    let edit = &props["rowActions"][0][0];
    let preview = &props["rowActions"][0][1];

    assert_eq!(edit.get("newTab"), None);
    assert_eq!(preview["newTab"], true);
    assert_eq!(preview["method"], "get");
    assert!(
        preview["url"].as_str().unwrap().ends_with("/preview"),
        "{preview}"
    );
}

#[laravel::test(app = common::app)]
async fn a_new_tab_with_another_method_than_get_is_a_definition_error(_app: Application) {
    let result = products()
        .row_action(
            RowAction::new("Preview")
                .url("/preview")
                .method(Method::Post)
                .new_tab(),
        )
        .render(&request(""))
        .await;

    assert!(
        matches!(&result, Err(Error::Definition(problem)) if problem.contains("can only open in a new tab with the get method")),
        "{result:?}"
    );
}

#[laravel::test(app = common::app)]
async fn a_download_that_opens_in_a_new_tab_is_a_definition_error(_app: Application) {
    let result = products()
        .row_action(RowAction::new("PDF").url("/pdf").download().new_tab())
        .render(&request(""))
        .await;

    assert!(
        matches!(&result, Err(Error::Definition(problem)) if problem.contains("cannot both download and open in a new tab")),
        "{result:?}"
    );
}

#[laravel::test(app = common::app)]
async fn an_empty_download_name_on_a_new_tab_action_is_no_download(_app: Application) {
    let props = products()
        .row_action(
            RowAction::new("Preview")
                .url("/preview")
                .download_as("")
                .new_tab(),
        )
        .render(&request("products_filter[global]=chair"))
        .await
        .unwrap();

    let preview = &props["rowActions"][0][0];

    assert_eq!(preview.get("download"), None);
    assert_eq!(preview["newTab"], true);
}
