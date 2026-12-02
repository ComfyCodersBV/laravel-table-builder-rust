mod common;

use common::{Product, products_table};
use laravel::db::{self, Builder, Driver, col};
use laravel::testing::prelude::*;
use serde::Serialize;
use serde_json::{Value, json};
use tranquil_tools_table_builder::{Column, Error, Table, TableRequest, Total};

#[derive(db::FromRow, Serialize)]
struct RowId {
    id: i64,
}

fn request(query: &str) -> TableRequest {
    TableRequest::new("http://localhost/products", query)
}

#[laravel::test(app = common::app)]
async fn a_table_without_totals_sends_null(_app: Application) {
    let props = Table::<Product>::for_query(db::table("products"))
        .column(Column::new("name"))
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["totals"], Value::Null);
}

#[laravel::test(app = common::app)]
async fn a_total_with_the_same_key_replaces_the_first_in_its_place(_app: Application) {
    let props = Table::<Product>::for_query(db::table("products"))
        .total(Total::sum("price"))
        .total(Total::sum("stock"))
        .total(Total::count("price"))
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(
        props["totals"],
        json!({ "label": null, "values": { "price": 16, "stock": 216 } })
    );

    let keys: Vec<&String> = props["totals"]["values"]
        .as_object()
        .unwrap()
        .keys()
        .collect();

    assert_eq!(keys, ["price", "stock"]);
}

#[laravel::test(app = common::app)]
async fn a_callback_total_gets_the_filtered_query_without_its_order(_app: Application) {
    let props = products_table()
        .total(Total::using("sql", |query: Builder| async move {
            Ok(query.to_sql()?.text().to_lowercase())
        }))
        .render(&request(
            "products_filter[category]=office&products_sort=-price",
        ))
        .await
        .unwrap();

    let sql = props["totals"]["values"]["sql"].as_str().unwrap();

    assert!(sql.contains("category"), "{sql}");
    assert!(!sql.contains("order by"), "{sql}");
}

#[laravel::test(app = common::app)]
async fn a_page_only_query_callback_is_a_definition_error(_app: Application) {
    let result = Table::<Product>::for_query(db::table("products"))
        .total(
            Total::using("price", |query: Builder| async move { query.count().await }).page_only(),
        )
        .render(&request(""))
        .await;

    assert!(matches!(result, Err(Error::Definition(_))), "{result:?}");
}

#[laravel::test(app = common::app)]
async fn a_min_of_text_keeps_numeric_looking_text(_app: Application) {
    db::table("products")
        .filter(col("id").eq(1))
        .update(db::values! { sku: "007" })
        .await
        .unwrap();

    let props = Table::<Product>::for_query(db::table("products"))
        .total(Total::min("sku"))
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(props["totals"]["values"]["sku"], json!("007"));
}

#[laravel::test(app = common::app)]
async fn a_min_or_max_of_an_unreadable_column_names_the_total_on_sqlite(_app: Application) {
    if std::env::var("TEST_DATABASE_URL").is_ok_and(|url| !url.is_empty()) {
        return;
    }

    db::table("products")
        .filter(col("id").eq(1))
        .update(db::values! { sku: vec![0_u8, 159] })
        .await
        .unwrap();

    let result = Table::<RowId>::for_query(db::table("products").select(["id"]))
        .total(Total::max("highest_sku").column("sku"))
        .render(&request(""))
        .await;

    let Err(Error::Definition(problem)) = result else {
        panic!("expected a definition error, got {result:?}");
    };

    assert!(
        problem.starts_with("total `highest_sku` cannot read the max of column `sku`: "),
        "{problem}"
    );
}

async fn create_moments_table() {
    let create = match db::default_connection().unwrap().driver() {
        Driver::Postgres => db::query!(
            "CREATE TABLE moments (id INTEGER PRIMARY KEY, opens_at TIME(6), happened_at TIMESTAMPTZ(6))"
        ),
        Driver::MySql | Driver::MariaDb => db::query!(
            "CREATE TABLE moments (id INTEGER PRIMARY KEY, opens_at TIME(6), happened_at TIMESTAMP(6) NULL)"
        ),
        _ => db::query!(
            "CREATE TABLE moments (id INTEGER PRIMARY KEY, opens_at TIME, happened_at DATETIME)"
        ),
    };

    create.statement().await.unwrap();

    db::query!(
        "INSERT INTO moments (id, opens_at, happened_at) VALUES (1, '22:30:00.5', '2026-10-05 22:30:00.5'), (2, '08:15:00', '2026-10-05 08:15:00'), (3, NULL, NULL)"
    )
    .statement()
    .await
    .unwrap();
}

#[laravel::test(app = common::app)]
async fn min_and_max_read_times_and_moments_with_fractions(_app: Application) {
    create_moments_table().await;

    let props = Table::<RowId>::for_query(db::table("moments").select(["id"]))
        .total(Total::min("earliest_opening").column("opens_at"))
        .total(Total::max("latest_opening").column("opens_at"))
        .total(Total::min("first_moment").column("happened_at"))
        .total(Total::max("last_moment").column("happened_at"))
        .render(&request(""))
        .await
        .unwrap();

    assert_eq!(
        props["totals"]["values"],
        json!({
            "earliest_opening": "08:15:00",
            "latest_opening": "22:30:00.5",
            "first_moment": "2026-10-05 08:15:00",
            "last_moment": "2026-10-05 22:30:00.5",
        })
    );
}
