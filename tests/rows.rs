mod common;

use common::tables::{RECORDED_CALLS, contacts, contacts_table};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use tranquil_tools_table_builder::{Error, Table, TableRequest, Total};

async fn signed_url(app: &Application, pointer: &str) -> String {
    let props: Value = app.get("/contact-rows").await.assert_ok().json();

    props
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("no {pointer} in {props}"))
        .strip_prefix("http://localhost")
        .unwrap()
        .to_owned()
}

async fn definition_error(table: Table<Value>) -> String {
    match table.render(&TableRequest::default()).await {
        Err(Error::Definition(message)) => message,
        other => panic!("expected a definition error, got {other:?}"),
    }
}

#[laravel::test(app = common::app)]
async fn the_export_writes_the_searched_rows_in_their_own_order(app: Application) {
    let url = signed_url(&app, "/export/url").await;

    let response = app
        .get(format!(
            "{url}&contacts_filter[global]=example&contacts_filter[phone]=06&contacts_sort=-calls&contacts_filter[team]=support"
        ))
        .await;

    response.assert_ok();
    assert_eq!(
        response.text(),
        "\u{feff}Name,E-mail,Phone,Calls,Rate\n\"Jane Doe\",jane@example.com,0612345678,12,4.5\n\"Jan de Vries\",jan@example.com,0687654321,3,3.25\n\"Sanne <Visser>\",SANNE@EXAMPLE.COM,0653219876,9,2.75\n"
    );
}

#[laravel::test(app = common::app)]
async fn a_bulk_action_on_rows_runs_none_of_its_callbacks_as_in_php(app: Application) {
    let url = signed_url(&app, "/bulkActions/0/url").await;

    app.post(&url)
        .json(json!({ "ids": [1, 2] }))
        .await
        .assert_ok()
        .assert_exact_json(json!({ "performed": true }));

    assert!(RECORDED_CALLS.lock().unwrap().is_empty());
}

#[laravel::test(app = common::app)]
async fn rows_cannot_be_reordered_as_in_php(app: Application) {
    let url = signed_url(&app, "/reorder/url").await;

    app.post(&url)
        .json(json!({ "id": 1, "to": 2 }))
        .await
        .assert_status(500);
}

#[laravel::test(app = common::app)]
async fn a_paginated_table_of_rows_is_a_definition_error(_app: Application) {
    let message = definition_error(contacts_table().paginate(2)).await;

    assert!(message.contains("cannot be paginated"), "{message}");
}

#[laravel::test(app = common::app)]
async fn a_total_on_the_query_is_a_definition_error_for_rows(_app: Application) {
    let table = Table::for_rows(contacts()).total(Total::using("calls", |query| async move {
        query.count().await
    }));

    let message = definition_error(table).await;

    assert!(message.contains("Total::using_rows"), "{message}");
}
