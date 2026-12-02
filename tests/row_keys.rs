mod common;

use common::Product;
use laravel::db;
use laravel::testing::prelude::*;
use tranquil_tools_table_builder::{Column, Table, TableRequest};

#[laravel::test(app = common::app)]
async fn the_row_key_is_the_raw_value_before_the_columns_escape_it(_app: Application) {
    let props = Table::<Product>::for_query(db::table("products"))
        .name("products")
        .with_global_search(["name"])
        .column(Column::new("name"))
        .row_key("name")
        .render(&TableRequest::new(
            "http://localhost/products",
            "products_filter[global]=jerry",
        ))
        .await
        .unwrap();

    assert_eq!(
        props["data"][0]["name"],
        "Tom &amp; Jerry &quot;mug&quot; &lt;set&gt;"
    );
    assert_eq!(props["data"][0]["__key"], r#"Tom & Jerry "mug" <set>"#);
}
