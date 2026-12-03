mod common;

use std::sync::{Arc, Mutex};

use common::tables::RECORDED_CALLS;
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const EVERY_ROW: &str = "products_perPage=25&products_filter[released]=";

async fn rows(app: &Application, query: &str) -> Vec<Value> {
    let props: Value = app
        .get(format!("/products?{EVERY_ROW}&{query}"))
        .await
        .assert_ok()
        .json();

    props["data"].as_array().unwrap().clone()
}

fn suppliers(rows: &[Value]) -> Vec<&str> {
    rows.iter()
        .filter_map(|row| {
            row["supplier_id"]
                .as_i64()
                .and(row["supplier"]["name"].as_str())
        })
        .collect()
}

#[laravel::test(app = common::app)]
async fn it_sorts_on_a_relation_column(app: Application) {
    let ascending = rows(&app, "products_sort=supplier.name").await;
    let descending = rows(&app, "products_sort=-supplier.name").await;

    let mut sorted = suppliers(&ascending);
    sorted.sort_unstable();

    let ties_by_key = ascending.windows(2).all(|pair| {
        pair[0]["supplier"] != pair[1]["supplier"]
            || pair[0]["id"].as_i64() < pair[1]["id"].as_i64()
    });

    assert!(ties_by_key, "rows of one supplier are not in key order");
    assert_eq!(ascending.len(), 16);
    assert_eq!(suppliers(&ascending), sorted);
    assert_eq!(
        suppliers(&descending),
        sorted.iter().rev().copied().collect::<Vec<_>>()
    );
}

#[laravel::test(app = common::app)]
async fn it_searches_a_relation_column(app: Application) {
    let found = rows(&app, "products_filter[global]=NORTHWIND").await;

    assert_eq!(suppliers(&found), ["Northwind", "Northwind", "Northwind"]);
}

#[laravel::test(app = common::app)]
async fn it_filters_on_a_relation_column(app: Application) {
    let found = rows(&app, "products_filter[supplier.name]=Globex").await;

    assert_eq!(suppliers(&found), ["Globex", "Globex", "Globex"]);
}

#[laravel::test(app = common::app)]
async fn it_loads_a_relation_with_one_query_for_the_page(app: Application) {
    let queries = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&queries);

    db::listen(move |query| recorded.lock().unwrap().push(query.sql.to_string()));

    let found = rows(&app, "products_sort=-supplier.name").await;

    let supplier_queries = queries
        .lock()
        .unwrap()
        .iter()
        .filter(|sql| sql.contains("suppliers") && !sql.contains("products"))
        .count();

    assert_eq!(found.len(), 16);
    assert_eq!(supplier_queries, 1);
}

#[laravel::test(app = common::app)]
async fn a_bulk_action_gets_rows_with_their_relation(app: Application) {
    let props: Value = app.get("/supplier-products").await.assert_ok().json();
    let url = props["bulkActions"][0]["url"].as_str().unwrap();

    app.post(url.strip_prefix("http://localhost").unwrap())
        .json(json!({ "ids": [1, 14] }))
        .await
        .assert_ok();

    assert_eq!(
        *RECORDED_CALLS.lock().unwrap(),
        [json!("Northwind"), json!("none")]
    );
}

#[laravel::test(app = common::app)]
async fn a_relation_column_needs_its_relation(app: Application) {
    app.get("/products-without-their-relation")
        .await
        .assert_ok()
        .assert_exact_json(json!({
            "error": "invalid table definition: the column [supplier.name] needs the relation [supplier], add it with Table::relation",
        }));
}

#[laravel::test(app = common::app)]
async fn the_export_writes_the_related_values_in_key_order(app: Application) {
    let props: Value = app.get("/supplier-products").await.assert_ok().json();
    let url = props["export"]["url"].as_str().unwrap();

    let csv = app
        .get(format!(
            "{}&supplier_products_sort=-supplier.name",
            url.strip_prefix("http://localhost").unwrap()
        ))
        .await
        .assert_ok()
        .text();

    let rows: Vec<&str> = csv.lines().skip(1).collect();
    let lines: Vec<&str> = rows
        .iter()
        .copied()
        .filter(|line| !line.ends_with(','))
        .collect();

    assert_eq!(
        &lines[..3],
        [
            "\"Lawn mower\",Umbrella",
            "\"Desk organiser\",Umbrella",
            "\"Office chair\",Northwind"
        ]
    );
    assert_eq!(rows.len(), 16);
}
