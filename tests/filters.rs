mod common;

use std::sync::{Arc, Mutex};

use common::Product;
use laravel::db::{self, Builder, col};
use laravel::testing::prelude::*;
use serde_json::Value;
use tranquil_tools_table_builder::{Column, Error, Filter, Table, TableRequest};

type Received = Arc<Mutex<Vec<(String, Vec<String>)>>>;

const SKUS: [(&str, &str); 3] = [("CH-100", "A"), ("DK-200", "B"), ("LP-300", "C")];

fn request(query: &str) -> TableRequest {
    TableRequest::new("http://localhost/products", query)
}

fn products(filter: Filter) -> Table<Product> {
    Table::for_query(db::table("products"))
        .name("products")
        .column(Column::new("name"))
        .default_sort("id")
        .paginate(25)
        .filter(filter)
}

async fn names(filter: Filter, query: &str) -> Vec<String> {
    let props = products(filter).render(&request(query)).await.unwrap();

    props["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap().to_owned())
        .collect()
}

fn recording_callback(
    received: &Received,
) -> impl Fn(Builder, &str, &[String]) -> Builder + Send + Sync + use<> {
    let received = Arc::clone(received);

    move |query, value, values| {
        received
            .lock()
            .unwrap()
            .push((value.to_owned(), values.to_vec()));

        query.filter(col("sku").is_in(values.to_vec()))
    }
}

#[laravel::test(app = common::app)]
async fn a_multiple_select_filter_narrows_to_every_chosen_value(_app: Application) {
    let filter = Filter::select("sku", SKUS).multiple(true);

    assert_eq!(
        names(filter, "products_filter[sku]=CH-100,LP-300").await,
        ["Office chair", "Desk lamp"]
    );
}

#[laravel::test(app = common::app)]
async fn a_multiple_select_filter_ignores_values_that_are_not_among_its_options(_app: Application) {
    let filter = Filter::select("sku", SKUS).multiple(true);

    assert_eq!(
        names(filter, "products_filter[sku]=CH-100,ZZ-999,ch-100").await,
        ["Office chair"]
    );
}

#[laravel::test(app = common::app)]
async fn a_multiple_filter_trims_its_values_and_counts_each_once(_app: Application) {
    let select = Filter::select("sku", SKUS).multiple(true);

    assert_eq!(
        names(
            select,
            "products_filter[sku]=%20LP-300,%20CH-100,,LP-300%20,CH-100"
        )
        .await,
        ["Office chair", "Desk lamp"]
    );

    let received = Received::default();
    let callback = Filter::multiple_callback("skus", SKUS, recording_callback(&received));

    names(
        callback,
        "products_filter[skus]=%20LP-300,%20CH-100,,LP-300%20,CH-100",
    )
    .await;

    assert_eq!(
        received.lock().unwrap()[0].1,
        ["LP-300".to_owned(), "CH-100".to_owned()]
    );
}

#[laravel::test(app = common::app)]
async fn a_multiple_select_filter_without_a_known_value_applies_nothing(_app: Application) {
    let filter = Filter::select("sku", SKUS).multiple(true);

    assert_eq!(
        names(filter, "products_filter[sku]=ZZ-999,").await.len(),
        16
    );
}

#[laravel::test(app = common::app)]
async fn a_multiple_select_filter_applies_a_comma_separated_default_value(_app: Application) {
    let filter = Filter::select("sku", SKUS)
        .multiple(true)
        .default_value("DK-200,LP-300");

    assert_eq!(names(filter, "").await, ["Standing desk", "Desk lamp"]);
}

#[laravel::test(app = common::app)]
async fn a_multiple_select_filter_applies_the_value_zero(_app: Application) {
    let filter = Filter::select("active", [(1, "Active"), (0, "Inactive")]).multiple(true);

    assert_eq!(
        names(filter, "products_filter[active]=0").await,
        ["Filing cabinet", "Kettle"]
    );
}

#[laravel::test(app = common::app)]
async fn a_multiple_callback_filter_gets_the_raw_value_and_the_known_values(_app: Application) {
    let received = Received::default();
    let filter = Filter::multiple_callback("skus", SKUS, recording_callback(&received));

    assert_eq!(
        names(filter, "products_filter[skus]=CH-100,ZZ-999,DK-200").await,
        ["Office chair", "Standing desk"]
    );
    assert_eq!(
        *received.lock().unwrap(),
        [(
            "CH-100,ZZ-999,DK-200".to_owned(),
            vec!["CH-100".to_owned(), "DK-200".to_owned()]
        )]
    );
}

#[laravel::test(app = common::app)]
async fn a_multiple_callback_filter_is_not_called_without_a_known_value(_app: Application) {
    let received = Received::default();
    let filter = Filter::multiple_callback("skus", SKUS, recording_callback(&received));

    assert_eq!(
        names(filter, "products_filter[skus]=ZZ-999").await.len(),
        16
    );
    assert!(received.lock().unwrap().is_empty());
}

#[laravel::test(app = common::app)]
async fn a_single_value_callback_filter_is_still_called_with_an_unknown_value(_app: Application) {
    let received: Arc<Mutex<Vec<String>>> = Arc::default();
    let recorded = Arc::clone(&received);
    let filter = Filter::callback("cheap", [("yes", "Yes")], move |query, value| {
        recorded.lock().unwrap().push(value.to_owned());

        query
    });

    names(filter, "products_filter[cheap]=maybe").await;

    assert_eq!(*received.lock().unwrap(), ["maybe"]);
}

#[laravel::test(app = common::app)]
async fn a_multiple_filter_with_a_comma_in_an_option_is_a_definition_error(_app: Application) {
    let error =
        products(Filter::select("status", [("open,closed", "Open or closed")]).multiple(true))
            .render(&request(""))
            .await
            .unwrap_err();

    assert!(matches!(
        &error,
        Error::Definition(message) if message == "the option [open,closed] of the multiple [status] filter contains a comma, which separates its values"
    ));

    let props: Value = products(Filter::select(
        "status",
        [("open,closed", "Open or closed")],
    ))
    .render(&request(""))
    .await
    .unwrap();

    assert_eq!(props["data"].as_array().unwrap().len(), 16);
}

#[laravel::test(app = common::app)]
async fn a_preset_with_a_value_that_is_not_an_option_is_a_definition_error(_app: Application) {
    let filter = Filter::select("category", [("office", "Office"), ("kitchen", "Kitchen")])
        .multiple(true)
        .select_presets([("Indoor", ["office", "garden"])]);

    let error = products(filter).render(&request("")).await.unwrap_err();

    assert!(matches!(
        &error,
        Error::Definition(message) if message == "the value [garden] of the preset [Indoor] is not an option of the [category] filter"
    ));
}
