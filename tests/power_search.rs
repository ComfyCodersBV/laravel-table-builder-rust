mod common;

use common::Product;
use laravel::db::{self, col};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tranquil_tools_table_builder::{Column, Error, Filter, Table, TableRequest};

const CATEGORIES: [(&str, &str); 3] = [
    ("office", "Office"),
    ("kitchen", "Kitchen"),
    ("garden", "Garden"),
];

const SUPPLIERS: [(&str, &str); 5] = [
    ("Northwind", "Northwind"),
    ("Contoso", "Contoso"),
    ("Globex", "Globex"),
    ("Initech", "Initech"),
    ("Umbrella", "Umbrella"),
];

const EVERY_ID: [i64; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];

fn request(search: &str) -> TableRequest {
    TableRequest::new(
        "http://localhost/products",
        &format!(
            "products_filter[global]={}",
            form_urlencoded::byte_serialize(search.as_bytes()).collect::<String>()
        ),
    )
}

fn power_products() -> Table<Product> {
    Table::for_model(Product::query())
        .relation("supplier", Product::supplier)
        .name("products")
        .column(Column::new("name"))
        .default_sort("id")
        .with_global_search(["name"])
        .global_search_syntax(true)
        .filter(
            Filter::select("category", CATEGORIES)
                .multiple(true)
                .search_key("group"),
        )
        .filter(
            Filter::select("supplier.name", SUPPLIERS)
                .label("Supplier")
                .search_key("supplier"),
        )
        .filter(
            Filter::select("active", [(1, "Active"), (0, "Inactive")])
                .label("Status")
                .search_key("status"),
        )
        .filter(Filter::text("sku").label("SKU"))
        .filter(Filter::number("price").label("Price"))
        .filter(
            Filter::date("starts_at")
                .label("Starts")
                .search_key("starts"),
        )
        .filter(
            Filter::toggle(
                "stock_level",
                [
                    ("all", "All"),
                    ("in_stock", "In stock"),
                    ("sold_out", "Sold out"),
                ],
                |query, value| match value {
                    "in_stock" => query.filter(col("stock").gt(0)),
                    "sold_out" => query.filter(col("stock").eq(0)),
                    _ => query,
                },
            )
            .label("Stock")
            .search_key("stock"),
        )
        .filter(Filter::callback("cheap", [("yes", "Yes")], |query, _| {
            query.filter(col("price").lt(20))
        }))
}

fn ids_of(props: &Value) -> Vec<i64> {
    props["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_i64().unwrap())
        .collect()
}

async fn ids(table: Table<Product>, search: &str) -> Vec<i64> {
    ids_of(&table.render(&request(search)).await.unwrap())
}

async fn notices(table: Table<Product>, search: &str) -> Value {
    table.render(&request(search)).await.unwrap()["searchSyntax"]["notices"].clone()
}

fn every_id_except(excluded: &[i64]) -> Vec<i64> {
    EVERY_ID
        .into_iter()
        .filter(|id| !excluded.contains(id))
        .collect()
}

#[laravel::test(app = common::app)]
async fn the_whole_term_is_searched_as_text_without_the_syntax(_app: Application) {
    let props = power_products()
        .global_search_syntax(false)
        .render(&request("group:garden"))
        .await
        .unwrap();

    assert!(ids_of(&props).is_empty());
    assert_eq!(props["searchSyntax"], Value::Null);
}

#[laravel::test(app = common::app)]
async fn a_select_token_matches_an_option_key_or_label_ignoring_case(_app: Application) {
    assert_eq!(
        ids(power_products(), "group:garden").await,
        [9, 10, 12, 13, 15, 16]
    );
    assert_eq!(ids(power_products(), "GROUP:Kitchen").await, [5, 6, 7, 8]);
    assert_eq!(ids(power_products(), "status:inactive").await, [4, 8]);
    assert_eq!(ids(power_products(), "supplier:globex").await, [3, 7, 15]);
}

#[laravel::test(app = common::app)]
async fn a_list_matches_either_value_and_tokens_combine_with_and(_app: Application) {
    assert_eq!(
        ids(power_products(), "group:kitchen,garden").await,
        [5, 6, 7, 8, 9, 10, 12, 13, 15, 16]
    );
    assert!(
        ids(power_products(), "group:garden group:kitchen")
            .await
            .is_empty()
    );
    assert_eq!(
        ids(power_products(), "-group:office,kitchen").await,
        [9, 10, 12, 13, 15, 16]
    );
}

#[laravel::test(app = common::app)]
async fn a_negated_token_keeps_the_rows_without_a_value(_app: Application) {
    assert_eq!(
        ids(power_products(), "-supplier:northwind").await,
        every_id_except(&[1, 5, 12])
    );
    assert_eq!(
        ids(power_products(), "-starts:2026-10-18").await,
        every_id_except(&[1, 2, 13])
    );
    assert_eq!(
        ids(power_products(), "-price:<=15").await,
        every_id_except(&[7, 13, 14, 16])
    );

    let vendor = power_products().filter(
        Filter::select("supplier_id", [(1, "Northwind"), (2, "Contoso")]).search_key("vendor"),
    );

    assert_eq!(
        ids(vendor, "-vendor:northwind").await,
        every_id_except(&[1, 5, 12])
    );
}

#[laravel::test(app = common::app)]
async fn a_text_token_matches_like_the_text_filter(_app: Application) {
    assert_eq!(ids(power_products(), "sku:lp").await, [3, 12]);
    assert_eq!(ids(power_products(), "sku:lp,ch").await, [1, 3, 12]);
    assert_eq!(
        ids(power_products(), "-sku:lp").await,
        every_id_except(&[3, 12])
    );
}

#[laravel::test(app = common::app)]
async fn a_number_token_reads_operators_ranges_and_lists(_app: Application) {
    assert_eq!(ids(power_products(), "price:>699").await, [10]);
    assert_eq!(ids(power_products(), "price:>=699").await, [2, 10]);
    assert_eq!(ids(power_products(), "price:<5").await, [13]);
    assert_eq!(ids(power_products(), "price:10..15").await, [7, 16]);
    assert_eq!(ids(power_products(), "price:45,39").await, [6, 12]);
    assert_eq!(ids(power_products(), "price:=4.5").await, [13]);
}

#[laravel::test(app = common::app)]
async fn a_date_token_reads_dates_operators_and_ranges(app: Application) {
    app.travel_to(
        "2026-10-19T12:00:00Z"
            .parse::<laravel::time::Timestamp>()
            .unwrap(),
    );

    assert_eq!(ids(power_products(), "starts:yesterday").await, [1, 2, 13]);
    assert_eq!(ids(power_products(), "starts:today").await, [15]);
    assert_eq!(
        ids(power_products(), "starts:>=2026-10-25").await,
        [3, 4, 8, 12]
    );
    assert_eq!(ids(power_products(), "starts:<2026-09-01").await, [14]);
    assert_eq!(
        ids(power_products(), "starts:2026-10-10..2026-10-11").await,
        [9, 10, 11]
    );
}

#[laravel::test(app = common::app)]
async fn a_date_token_reads_today_in_the_timezone_of_the_filter(app: Application) {
    app.travel_to(
        "2026-10-18T23:30:00Z"
            .parse::<laravel::time::Timestamp>()
            .unwrap(),
    );

    let local = power_products().filter(
        Filter::date("starts_at")
            .timezone("Europe/Amsterdam")
            .search_key("local"),
    );

    assert_eq!(ids(local, "local:today").await, [2, 13, 15]);
}

#[laravel::test(app = common::app)]
async fn a_toggle_token_goes_through_the_callback_and_is_negated_around_it(_app: Application) {
    assert_eq!(ids(power_products(), "stock:sold_out").await, [6]);
    assert_eq!(
        ids(power_products(), "stock:\"In stock\"").await,
        every_id_except(&[6])
    );
    assert_eq!(
        ids(power_products(), "-stock:sold_out").await,
        every_id_except(&[6])
    );
    assert_eq!(ids(power_products(), "-stock:all").await, EVERY_ID);
    assert_eq!(ids(power_products(), "stock:all,sold_out").await, [6]);
}

#[laravel::test(app = common::app)]
async fn a_callback_token_goes_through_the_callback_and_is_negated_around_it(_app: Application) {
    assert_eq!(
        ids(power_products(), "cheap:yes").await,
        [7, 11, 13, 14, 16]
    );
    assert_eq!(
        ids(power_products(), "-cheap:yes").await,
        every_id_except(&[7, 11, 13, 14, 16])
    );
}

#[laravel::test(app = common::app)]
async fn tokens_and_free_text_apply_next_to_the_filters_of_the_dropdown(_app: Application) {
    let props = power_products()
        .render(&TableRequest::new(
            "http://localhost/products",
            "products_filter[global]=group:garden%20lamp&products_filter[price]=..100",
        ))
        .await
        .unwrap();

    assert_eq!(ids_of(&props), [12]);
}

#[laravel::test(app = common::app)]
async fn only_the_free_text_is_normalized(_app: Application) {
    let table = Table::for_model(Product::query())
        .name("products")
        .column(Column::new("name"))
        .default_sort("id")
        .with_normalized_global_search(["name"], |term: &str| term.replace(':', ""))
        .global_search_syntax(true)
        .filter(Filter::text("sku"));

    assert_eq!(ids(table, "sku:lp desk").await, [3]);
}

#[laravel::test(app = common::app)]
async fn an_invalid_token_is_ignored_with_a_notice_and_the_rest_applies(_app: Application) {
    let cases = [
        (
            "grup:garden price:>699",
            vec![10],
            "Unknown filter \"grup\". Did you mean \"group\"?",
        ),
        (
            "group:gardne price:>699",
            vec![10],
            "Unknown value \"gardne\" for Category. Did you mean \"garden\"?",
        ),
        (
            "group:wood,garden price:>699",
            vec![10],
            "Unknown value \"wood\" for Category.",
        ),
        (
            "price:lots group:kitchen",
            vec![5, 6, 7, 8],
            "\"lots\" is not a number for Price.",
        ),
        (
            "starts:soon group:kitchen",
            vec![5, 6, 7, 8],
            "\"soon\" is not a date for Starts.",
        ),
    ];

    for (search, expected, message) in cases {
        let props = power_products().render(&request(search)).await.unwrap();
        let token = search.split(' ').next().unwrap();

        assert_eq!(ids_of(&props), expected, "{search}");
        assert_eq!(
            props["searchSyntax"]["notices"],
            json!([{ "token": token, "message": message }]),
            "{search}"
        );
    }
}

#[laravel::test(app = common::app)]
async fn a_token_without_a_value_is_ignored_without_a_notice(_app: Application) {
    let props = power_products().render(&request("group:")).await.unwrap();

    assert_eq!(ids_of(&props), EVERY_ID);
    assert_eq!(props["searchSyntax"]["notices"], json!([]));
}

#[laravel::test(app = common::app)]
async fn a_filter_is_only_known_under_its_search_key(_app: Application) {
    assert_eq!(ids(power_products(), "category:office").await, EVERY_ID);
    assert_eq!(
        notices(power_products(), "category:office").await,
        json!([{ "token": "category:office", "message": "Unknown filter \"category\"." }])
    );
}

#[laravel::test(app = common::app)]
async fn without_a_search_key_a_filter_is_left_out_of_the_syntax(_app: Application) {
    let table =
        || power_products().filter(Filter::number("price").label("Price").without_search_key());

    assert_eq!(ids(table(), "price:10").await, EVERY_ID);
    assert_eq!(
        notices(table(), "price:10").await.as_array().unwrap().len(),
        1
    );
}

#[laravel::test(app = common::app)]
async fn a_search_key_the_syntax_cannot_read_is_a_definition_error(_app: Application) {
    let error = power_products()
        .filter(Filter::text("sku").search_key("stock keeping"))
        .render(&request(""))
        .await
        .unwrap_err();

    assert!(matches!(
        &error,
        Error::Definition(message) if message == "the search key [stock keeping] of the [sku] filter may only hold letters, digits, underscores and dots, and must start with a letter or an underscore"
    ));
}

#[laravel::test(app = common::app)]
async fn tokens_apply_on_a_plain_query(_app: Application) {
    let table = Table::for_query(db::table("products"))
        .name("products")
        .column(Column::new("name"))
        .default_sort("id")
        .with_global_search(["name"])
        .global_search_syntax(true)
        .filter(
            Filter::select("supplier_id", [(1, "Northwind"), (2, "Contoso")]).search_key("vendor"),
        )
        .filter(Filter::number("price"));

    assert_eq!(
        ids(table, "-vendor:northwind price:>100").await,
        [2, 4, 10, 15]
    );
}

#[laravel::test(app = common::app)]
async fn a_table_of_rows_only_searches_the_free_text(_app: Application) {
    let props = Table::for_rows(vec![
        json!({ "id": 1, "name": "Chair", "status": "open" }),
        json!({ "id": 2, "name": "Table", "status": "closed" }),
    ])
    .name("products")
    .column(Column::new("name"))
    .with_global_search(["name"])
    .global_search_syntax(true)
    .filter(Filter::select(
        "status",
        [("open", "Open"), ("closed", "Closed")],
    ))
    .render(&request("status:closed chair"))
    .await
    .unwrap();

    assert_eq!(ids_of(&props), [1]);
}

#[laravel::test(app = common::app)]
async fn the_props_send_the_searchable_keys_and_the_notices(_app: Application) {
    let props = power_products().render(&request("cheap:no")).await.unwrap();

    let keys: Vec<(String, String)> = props["searchSyntax"]["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|key| {
            (
                key["key"].as_str().unwrap().to_owned(),
                key["type"].as_str().unwrap().to_owned(),
            )
        })
        .collect();

    assert_eq!(props["schemaVersion"], "1.20");
    assert_eq!(
        keys,
        [
            ("group", "select"),
            ("supplier", "select"),
            ("status", "select"),
            ("sku", "text"),
            ("price", "number"),
            ("starts", "date"),
            ("stock", "toggle"),
            ("cheap", "select"),
        ]
        .map(|(key, syntax_type)| (key.to_owned(), syntax_type.to_owned()))
    );
    assert_eq!(
        serde_json::to_string(&props["searchSyntax"]["keys"][7]).unwrap(),
        serde_json::to_string(&json!({
            "key": "cheap",
            "label": "Cheap",
            "type": "select",
            "options": [{ "value": "yes", "label": "Yes" }],
        }))
        .unwrap()
    );
    assert_eq!(
        props["searchSyntax"]["notices"],
        json!([{ "token": "cheap:no", "message": "Unknown value \"no\" for Cheap." }])
    );

    let names: Vec<&str> = props
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let placement = names.iter().position(|name| *name == "searchPlacement");

    assert_eq!(
        placement.map(|index| names[index + 1]),
        Some("searchSyntax")
    );
}

fn hooked_products() -> Table<Product> {
    power_products()
        .filter(
            Filter::callback("product", Vec::<(&str, &str)>::new(), |query, value| {
                query.filter(col("name").eq(value))
            })
            .validate_using(|value| {
                let is_number = value.strip_prefix('#').is_some_and(|digits| {
                    !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
                });

                if is_number {
                    return Ok(());
                }

                Err(Some("Use a # and a number.".to_owned()))
            })
            .apply_using(|query, value, negated| {
                let id: i64 = value.trim_start_matches('#').parse().unwrap_or_default();

                if negated {
                    return query.filter(col("products.id").ne(id));
                }

                query.filter(col("products.id").eq(id))
            }),
        )
        .filter(
            Filter::callback("code", Vec::<(&str, &str)>::new(), |query, value| {
                query.filter(col("sku").eq(value))
            })
            .validate_using(|value| {
                if value.contains('-') {
                    return Ok(());
                }

                Err(None)
            }),
        )
}

#[laravel::test(app = common::app)]
async fn a_callback_token_is_validated_and_applied_with_the_hooks_of_the_filter(_app: Application) {
    assert_eq!(ids(hooked_products(), "product:#1").await, [1]);
    assert_eq!(ids(hooked_products(), "product:#1,#2").await, [1, 2]);
    assert_eq!(
        ids(hooked_products(), "-product:#1,#2").await,
        every_id_except(&[1, 2])
    );
    assert_eq!(ids(hooked_products(), "code:CB-400").await, [4]);
}

#[laravel::test(app = common::app)]
async fn a_callback_token_its_validator_refuses_is_ignored_with_a_notice(_app: Application) {
    for (search, message) in [
        ("product:chair", "Use a # and a number."),
        ("code:CB400", "\"CB400\" is not a valid value for Code."),
    ] {
        let props = hooked_products().render(&request(search)).await.unwrap();

        assert_eq!(ids_of(&props), EVERY_ID, "{search}");
        assert_eq!(
            props["searchSyntax"]["notices"],
            json!([{ "token": search, "message": message }])
        );
    }
}

#[laravel::test(app = common::app)]
async fn a_callback_filter_without_options_is_searched_as_text(_app: Application) {
    let props = hooked_products().render(&request("")).await.unwrap();
    let keys = props["searchSyntax"]["keys"].as_array().unwrap();

    assert_eq!(
        keys[keys.len() - 2..],
        [
            json!({ "key": "product", "label": "Product", "type": "text", "options": [] }),
            json!({ "key": "code", "label": "Code", "type": "text", "options": [] }),
        ]
    );
}
