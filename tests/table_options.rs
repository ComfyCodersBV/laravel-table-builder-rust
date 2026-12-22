mod common;

use common::Product;
use laravel::db;
use laravel::testing::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};
use tranquil_tools_table_builder::{
    Breakpoint, Column, Density, EmptyState, Error, Layout, Method, RowClass, RowLink,
    SearchPlacement, Table, TableRequest,
};

fn request(query: &str) -> TableRequest {
    TableRequest::new("http://localhost/products", query)
}

fn products() -> Table<Product> {
    Table::for_query(db::table("products"))
        .name("products")
        .column(Column::new("name"))
        .default_sort("id")
}

fn layout_props(props: &Value) -> Value {
    json!([
        props["layout"],
        props["defaultLayout"],
        props["layoutToggle"],
        props["gridBelow"],
    ])
}

#[laravel::test(app = common::app)]
async fn a_table_renders_as_a_list_without_a_layout_toggle_by_default(_app: Application) {
    let props = products()
        .render(&request("products_layout=grid"))
        .await
        .unwrap();

    assert_eq!(layout_props(&props), json!(["table", "table", false, null]));
    assert_eq!(props["queryKeys"]["layout"], "products_layout");
}

#[laravel::test(app = common::app)]
async fn the_layout_query_key_is_ignored_without_the_toggle(_app: Application) {
    let props = products()
        .grid()
        .render(&request("products_layout=table"))
        .await
        .unwrap();

    assert_eq!(layout_props(&props), json!(["grid", "grid", false, null]));
}

#[laravel::test(app = common::app)]
async fn the_toggle_reads_the_layout_from_the_query_and_falls_back_to_the_configured_one(
    _app: Application,
) {
    let table = || products().layout(Layout::Grid).layout_toggle(true);

    for (query, expected) in [
        ("products_layout=table", "table"),
        ("products_layout=grid", "grid"),
        ("products_layout=cards", "grid"),
        ("products_layout=Table", "grid"),
        ("products_layout=", "grid"),
        ("products_layout[]=table", "grid"),
        ("layout=table", "grid"),
    ] {
        let props = table().render(&request(query)).await.unwrap();

        assert_eq!(props["layout"], expected, "{query}");
        assert_eq!(props["defaultLayout"], "grid", "{query}");
        assert_eq!(props["layoutToggle"], true, "{query}");
    }
}

#[laravel::test(app = common::app)]
async fn the_layout_query_key_follows_the_query_prefix(_app: Application) {
    let props = products()
        .query_prefix("shop")
        .layout_toggle(true)
        .render(&request("shop_layout=grid"))
        .await
        .unwrap();

    assert_eq!(props["layout"], "grid");
    assert_eq!(props["queryKeys"]["layout"], "shop_layout");
}

#[laravel::test(app = common::app)]
async fn grid_below_sends_its_breakpoint_until_it_is_turned_off(_app: Application) {
    let props = products()
        .grid_below(Breakpoint::Md)
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["gridBelow"], "md");

    let props = products()
        .grid_below(Breakpoint::Md)
        .grid_below(None)
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["gridBelow"], Value::Null);
}

fn app_with_defaults() -> Application {
    common::app_with(|provider| {
        provider
            .default_density(Density::Compact)
            .default_search_placement(SearchPlacement::Above)
    })
}

#[laravel::test(app = common::app)]
async fn a_table_is_normal_unless_it_sets_a_density(_app: Application) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["density"], "normal");

    let props = products()
        .density(Density::Compact)
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["density"], "compact");
}

#[laravel::test(app = app_with_defaults)]
async fn the_provider_sets_the_density_of_every_table_unless_a_table_sets_its_own(
    _app: Application,
) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["density"], "compact");

    let props = products()
        .density(Density::Normal)
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["density"], "normal");
}

#[laravel::test(app = common::app)]
async fn the_search_is_inline_unless_the_table_places_it_above(_app: Application) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["searchPlacement"], "inline");

    let props = products()
        .search_placement(SearchPlacement::Above)
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["searchPlacement"], "above");
}

#[laravel::test(app = app_with_defaults)]
async fn the_provider_places_the_search_of_every_table_unless_a_table_places_its_own(
    _app: Application,
) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["searchPlacement"], "above");

    let props = products()
        .search_placement(SearchPlacement::Inline)
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["searchPlacement"], "inline");
}

#[laravel::test(app = common::app)]
async fn a_table_sends_its_poll_interval_only_when_it_polls(_app: Application) {
    let props = products().render(&request("")).await.unwrap();

    assert!(props.get("poll").is_none());

    let props = products().poll(30).render(&request("")).await.unwrap();
    let keys: Vec<&String> = props.as_object().unwrap().keys().collect();

    assert_eq!(props["poll"], 30);
    assert_eq!(keys.last().unwrap().as_str(), "poll");
}

#[laravel::test(app = common::app)]
async fn a_poll_interval_below_one_second_is_a_definition_error(_app: Application) {
    let error = products().poll(0).render(&request("")).await.unwrap_err();

    assert!(
        matches!(&error, Error::Definition(message) if message == "the poll interval must be at least one second"),
        "{error:?}"
    );
}

#[laravel::test(app = common::app)]
async fn the_empty_state_sends_every_text_and_null_for_the_ones_not_set(_app: Application) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(
        props["emptyState"],
        json!({"title": null, "description": null, "filteredTitle": null, "filteredDescription": null})
    );

    let props = products()
        .empty_state(
            EmptyState::new()
                .title("No products")
                .description("Add one"),
        )
        .empty_state(EmptyState::new().filtered_title("Nothing matches"))
        .render(&request("products_filter[global]=nothing"))
        .await
        .unwrap();

    assert_eq!(
        props["emptyState"],
        json!({"title": null, "description": null, "filteredTitle": "Nothing matches", "filteredDescription": null})
    );
}

#[laravel::test(app = common::app)]
async fn row_classes_are_sent_only_for_rows_that_get_one(_app: Application) {
    let props = products()
        .row_class(|product: &Product| {
            RowClass::list(["", "row"])
                .when("muted", product.active == 0)
                .when("sold-out", product.stock == 0)
        })
        .render(&request(""))
        .await
        .unwrap();

    for (row, item) in props["data"].as_array().unwrap().iter().enumerate() {
        let mut expected = vec!["row"];

        if item["active"] == 0 {
            expected.push("muted");
        }

        if item["stock"] == 0 {
            expected.push("sold-out");
        }

        assert_eq!(item["__class"], json!(expected), "row {row}");
    }

    let props = products()
        .row_class(|product: &Product| (product.stock == 0).then_some("sold-out"))
        .render(&request(""))
        .await
        .unwrap();

    for item in props["data"].as_array().unwrap() {
        let keys: Vec<&String> = item.as_object().unwrap().keys().collect();

        match item["stock"].as_i64() {
            Some(0) => {
                assert_eq!(item["__class"], "sold-out");
                assert_eq!(keys.last().unwrap().as_str(), "__class");
            }
            _ => assert!(item.get("__class").is_none()),
        }
    }
}

#[derive(db::FromRow, Serialize)]
struct RowWithClass {
    id: i64,
    __class: String,
}

#[laravel::test(app = common::app)]
async fn a_row_class_cannot_overwrite_a_class_column_of_the_row(_app: Application) {
    let error =
        Table::<RowWithClass>::for_query(db::table("products").select(["id", "name as __class"]))
            .row_class(|_: &RowWithClass| "row")
            .render(&request(""))
            .await
            .unwrap_err();

    assert!(
        matches!(&error, Error::Definition(message) if message.starts_with("a row already has a [__class] value")),
        "{error:?}"
    );
}

#[laravel::test(app = common::app)]
async fn selection_presets_mark_only_the_rows_they_match(_app: Application) {
    let props = products()
        .selection_preset("Select inactive", |product: &Product| product.active == 0)
        .selection_preset_with_icon("Select sold out", "list-checks", |product: &Product| {
            product.stock == 0
        })
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(
        props["selectionPresets"],
        json!([
            {"key": "0", "label": "Select inactive", "icon": null},
            {"key": "1", "label": "Select sold out", "icon": "list-checks"},
        ])
    );

    for (row, item) in props["data"].as_array().unwrap().iter().enumerate() {
        let mut expected = Vec::new();

        if item["active"] == 0 {
            expected.push("0");
        }

        if item["stock"] == 0 {
            expected.push("1");
        }

        if expected.is_empty() {
            assert!(item.get("__selectionPresets").is_none(), "row {row}");

            continue;
        }

        assert_eq!(item["__selectionPresets"], json!(expected), "row {row}");
    }
}

#[laravel::test(app = common::app)]
async fn a_table_without_selection_presets_sends_an_empty_list(_app: Application) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["selectionPresets"], json!([]));
    assert!(
        props["data"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item.get("__selectionPresets").is_none())
    );
}

#[allow(non_snake_case)]
#[derive(db::FromRow, Serialize)]
struct RowWithSelectionPresets {
    id: i64,
    __selectionPresets: String,
}

#[laravel::test(app = common::app)]
async fn a_selection_preset_cannot_overwrite_a_presets_column_of_the_row(_app: Application) {
    let error = Table::<RowWithSelectionPresets>::for_query(
        db::table("products").select(["id", "name as __selectionPresets"]),
    )
    .selection_preset("Select all", |_: &RowWithSelectionPresets| true)
    .render(&request(""))
    .await
    .unwrap_err();

    assert!(
        matches!(&error, Error::Definition(message) if message.starts_with("a row already has a [__selectionPresets] value")),
        "{error:?}"
    );
}

#[laravel::test(app = common::app)]
async fn column_links_hold_per_row_only_the_columns_that_link_on_that_row(_app: Application) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["columnLinks"], json!([]));

    let props = products()
        .column(Column::new("name").url(|product: &Product| {
            (product.active == 1).then(|| format!("/products/{}", product.id))
        }))
        .column(
            Column::new("category").url(|product: &Product| match product.category.as_str() {
                "garden" => None,
                "kitchen" => Some(String::new()),
                _ => Some(format!("/categories/{}", product.category)),
            }),
        )
        .column(Column::new("sku").url(|_: &Product| "0".to_owned()))
        .render(&request(""))
        .await
        .unwrap();

    let data = props["data"].as_array().unwrap();
    let links = props["columnLinks"].as_array().unwrap();

    assert_eq!(links.len(), data.len());

    for (item, links) in data.iter().zip(links) {
        let mut expected = serde_json::Map::new();

        if item["active"] == 1 {
            expected.insert(
                "name".to_owned(),
                json!(format!("/products/{}", item["id"])),
            );
        }

        if item["category"] == "office" {
            expected.insert("category".to_owned(), json!("/categories/office"));
        }

        let expected = if expected.is_empty() {
            json!([])
        } else {
            Value::Object(expected)
        };

        assert_eq!(links, &expected, "{}", item["name"]);
    }
}

fn row_link_props(props: &Value) -> Value {
    json!([
        props["rowLinkType"],
        props["rowLinkTarget"],
        props["rowLinkMethod"],
    ])
}

#[laravel::test(app = common::app)]
async fn row_links_send_a_url_per_row_with_their_type_target_and_method(_app: Application) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["rowLinks"], json!([]));
    assert_eq!(row_link_props(&props), json!(["", "_self", "get"]));

    let props = products()
        .row_link(
            RowLink::new(|product: &Product| {
                (product.active == 1).then(|| format!("/products/{}/switch", product.id))
            })
            .method(Method::Post),
        )
        .render(&request(""))
        .await
        .unwrap();

    let expected: Vec<Value> = props["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| match item["active"].as_i64() {
            Some(1) => json!(format!("/products/{}/switch", item["id"])),
            _ => Value::Null,
        })
        .collect();

    assert_eq!(props["rowLinks"], json!(expected));
    assert_eq!(row_link_props(&props), json!(["link", "_self", "post"]));

    for (row_link, expected) in [
        (
            RowLink::new(|_: &Product| "/a".to_owned()).modal().href(),
            json!(["modal", "_self", "get"]),
        ),
        (
            RowLink::new(|_: &Product| "/a".to_owned()).href().new_tab(),
            json!(["href", "_blank", "get"]),
        ),
        (
            RowLink::new(|_: &Product| "/a".to_owned()).new_tab(),
            json!(["link", "_blank", "get"]),
        ),
    ] {
        let props = products()
            .row_link(row_link)
            .render(&request(""))
            .await
            .unwrap();

        assert_eq!(row_link_props(&props), expected);
    }
}

#[laravel::test(app = common::app)]
async fn only_a_get_row_link_can_be_a_modal_an_href_or_open_in_a_new_tab(_app: Application) {
    let link = || RowLink::new(|_: &Product| "/a".to_owned()).method(Method::Delete);

    for row_link in [link().modal(), link().href(), link().new_tab()] {
        let error = products()
            .row_link(row_link)
            .render(&request(""))
            .await
            .unwrap_err();

        assert!(
            matches!(&error, Error::Definition(message) if message == "a row link can only be a modal, a plain href or open in a new tab with the get method"),
            "{error:?}"
        );
    }

    assert!(
        products()
            .row_link(link())
            .render(&request(""))
            .await
            .is_ok()
    );
}

#[laravel::test(app = common::app)]
async fn the_column_toggle_shows_only_when_enabled_and_a_column_can_be_hidden(_app: Application) {
    let fixed = || {
        Table::<Product>::for_query(db::table("products"))
            .column(Column::new("name").can_be_hidden(false))
    };

    for (table, expected) in [
        (products(), true),
        (products().without_column_toggle(), false),
        (products().column_toggle(false).column_toggle(true), true),
        (fixed(), false),
        (fixed().column_toggle(true), false),
    ] {
        let props = table.render(&request("")).await.unwrap();

        assert_eq!(props["columnToggle"], expected);
    }
}

fn app_with_per_page_options() -> Application {
    common::app_with(|provider| provider.per_page_options([5, 10, 25, 50]))
}

#[laravel::test(app = common::app)]
async fn a_table_offers_ten_to_a_hundred_per_page_unless_anything_sets_options(_app: Application) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["perPageOptions"], json!([10, 25, 50, 100]));
}

#[laravel::test(app = app_with_per_page_options)]
async fn the_provider_sets_the_per_page_options_of_every_table_unless_a_table_sets_its_own(
    _app: Application,
) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["perPageOptions"], json!([5, 10, 25, 50]));

    let props = products()
        .per_page_options([20, 40])
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["perPageOptions"], json!([20, 40]));
}

#[laravel::test(app = app_with_per_page_options)]
async fn a_paginated_table_adds_its_page_size_to_the_provider_options_and_accepts_them(
    _app: Application,
) {
    let props = products().paginate(15).render(&request("")).await.unwrap();

    assert_eq!(props["perPageOptions"], json!([5, 10, 15, 25, 50]));
    assert_eq!(props["pagination"]["per_page"], 15);

    let props = products()
        .paginate(15)
        .render(&request("products_perPage=5"))
        .await
        .unwrap();

    assert_eq!(props["pagination"]["per_page"], 5);

    let props = products()
        .paginate(15)
        .render(&request("products_perPage=7"))
        .await
        .unwrap();

    assert_eq!(props["pagination"]["per_page"], 15);
}

#[laravel::test(app = app_with_per_page_options)]
async fn a_table_of_rows_sends_the_provider_options(_app: Application) {
    let props = Table::<Value>::for_rows(vec![json!({ "id": 1, "name": "Lamp" })])
        .name("products")
        .column(Column::new("name"))
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["perPageOptions"], json!([5, 10, 25, 50]));
}

fn global_search_label(props: &Value) -> &Value {
    &props["searchInputs"]["global"]["label"]
}

#[laravel::test(app = common::app)]
async fn the_global_search_is_labelled_search_unless_the_table_sets_a_label(_app: Application) {
    let props = products()
        .with_global_search(["name"])
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(global_search_label(&props), "Search...");

    let props = products()
        .with_normalized_global_search(["name"], |term: &str| term.to_owned())
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(global_search_label(&props), "Search...");
}

#[laravel::test(app = common::app)]
async fn a_global_search_label_applies_whatever_the_order_of_the_calls(_app: Application) {
    let before = products()
        .global_search_label("Find products")
        .with_global_search(["name"])
        .render(&request(""))
        .await
        .unwrap();
    let after = products()
        .with_normalized_global_search(["name"], |term: &str| term.to_owned())
        .global_search_label("Find products")
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(global_search_label(&before), "Find products");
    assert_eq!(global_search_label(&after), "Find products");
}

#[laravel::test(app = common::app)]
async fn an_empty_or_zero_global_search_label_falls_back_to_the_default(_app: Application) {
    for label in ["", "0"] {
        let props = products()
            .with_global_search(["name"])
            .global_search_label(label)
            .render(&request(""))
            .await
            .unwrap();

        assert_eq!(global_search_label(&props), "Search...");
    }
}

#[laravel::test(app = common::app)]
async fn a_global_search_label_adds_no_search_to_a_table_without_one(_app: Application) {
    let props = products()
        .global_search_label("Find products")
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["searchInputs"], json!([]));
}

fn app_hiding_single_page_pagination() -> Application {
    common::app_with(|provider| provider.hide_pagination_on_single_page(true))
}

#[laravel::test(app = common::app)]
async fn a_single_page_keeps_its_pagination_by_default(_app: Application) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["hidesPaginationOnSinglePage"], false);
}

#[laravel::test(app = app_hiding_single_page_pagination)]
async fn the_provider_hides_the_pagination_on_a_single_page(_app: Application) {
    let props = products().render(&request("")).await.unwrap();

    assert_eq!(props["hidesPaginationOnSinglePage"], true);
}

fn app_with_default_per_page() -> Application {
    common::app_with(|provider| provider.default_per_page(7).per_page_options([5, 10, 25]))
}

#[laravel::test(app = common::app)]
async fn paginate_with_default_pages_by_twenty_five_unless_the_provider_sets_another(
    _app: Application,
) {
    let props = products()
        .paginate_with_default()
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["pagination"]["per_page"], 25);
}

#[laravel::test(app = app_with_default_per_page)]
async fn the_provider_sets_the_default_page_size_and_adds_it_to_the_options(_app: Application) {
    let props = products()
        .paginate_with_default()
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["pagination"]["per_page"], 7);
    assert_eq!(props["perPageOptions"], json!([5, 7, 10, 25]));

    let props = products()
        .paginate_with_default()
        .render(&request("products_perPage=10"))
        .await
        .unwrap();

    assert_eq!(props["pagination"]["per_page"], 10);

    let props = products()
        .paginate_with_default()
        .render(&request("products_perPage=9"))
        .await
        .unwrap();

    assert_eq!(props["pagination"]["per_page"], 7);
}

#[laravel::test(app = app_with_default_per_page)]
async fn a_table_that_sets_its_page_size_ignores_the_provider_default(_app: Application) {
    let props = products().paginate(5).render(&request("")).await.unwrap();

    assert_eq!(props["pagination"]["per_page"], 5);
    assert_eq!(props["perPageOptions"], json!([5, 10, 25]));
}

#[laravel::test(app = app_with_default_per_page)]
async fn paginate_zero_pages_by_the_default_page_size(_app: Application) {
    let props = products().paginate(0).render(&request("")).await.unwrap();

    assert_eq!(props["pagination"]["per_page"], 7);
    assert_eq!(props["perPageOptions"], json!([5, 7, 10, 25]));
}

#[laravel::test(app = common::app)]
async fn the_spreadsheet_layout_is_sent_and_offered_by_the_toggle(_app: Application) {
    let props = products()
        .spreadsheet()
        .layout_toggle(false)
        .sticky_first_column(true)
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["layout"], "spreadsheet");
    assert_eq!(props["layouts"], json!([]));
    assert_eq!(props["stickyFirstColumn"], true);

    let toggled = products()
        .layout_toggle_between([Layout::Table, Layout::Spreadsheet, Layout::Table])
        .render(&request("products_layout=spreadsheet"))
        .await
        .unwrap();

    assert_eq!(toggled["layout"], "spreadsheet");
    assert_eq!(toggled["layouts"], json!(["table", "spreadsheet"]));

    let grid_refused = products()
        .layout_toggle_between([Layout::Table, Layout::Spreadsheet])
        .render(&request("products_layout=grid"))
        .await
        .unwrap();

    assert_eq!(grid_refused["layout"], "table");

    let default_first = products()
        .grid()
        .layout_toggle_between([Layout::Table, Layout::Spreadsheet])
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(
        default_first["layouts"],
        json!(["grid", "table", "spreadsheet"])
    );
}

#[laravel::test(app = common::app)]
async fn a_layout_toggle_with_fewer_than_two_layouts_is_a_definition_error(_app: Application) {
    let result = products()
        .layout_toggle_between([Layout::Spreadsheet, Layout::Spreadsheet])
        .render(&request(""))
        .await;

    assert!(matches!(result, Err(Error::Definition(_))));
}
