mod common;

use common::products_table;
use common::tables::EXPORT_PERMISSION;
use laravel::db;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};
use tranquil_tools_table_builder::{Export, TableRequest, export};

const BYTE_ORDER_MARK: &str = "\u{feff}";
const HEADING: &str = "Name,SKU,Price,Stock,Active\n";
const FROZEN_NOW: &str = "2026-10-18T23:30:00Z";

async fn export_url(app: &Application, page: &str) -> String {
    let props: Value = app
        .get(page)
        .header("x-permission", EXPORT_PERMISSION)
        .await
        .assert_ok()
        .json();

    props["export"]["url"]
        .as_str()
        .unwrap_or_else(|| panic!("no export url on {page}: {props}"))
        .strip_prefix("http://localhost")
        .unwrap()
        .to_owned()
}

async fn csv(app: &Application, url: &str) -> String {
    let response = app.get(url).header("x-permission", EXPORT_PERMISSION).await;

    response.assert_ok();
    response.text()
}

fn rows(lines: &[&str]) -> String {
    let mut body = format!("{BYTE_ORDER_MARK}{HEADING}");

    for line in lines {
        body.push_str(line);
        body.push('\n');
    }

    body
}

fn signed(pairs: &[(&str, &str)]) -> String {
    laravel::url::signed_route(
        export,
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
async fn the_props_carry_the_label_and_a_url_signed_for_the_table_only(app: Application) {
    let props: Value = app
        .get("/export-products?export_products_filter[category]=office")
        .header("x-permission", EXPORT_PERMISSION)
        .await
        .assert_ok()
        .json();

    let url = props["export"]["url"].as_str().unwrap();

    assert_eq!(props["export"]["label"], "Export");
    assert!(
        url.starts_with(&format!(
            "http://localhost/table/export?table={}&expires=",
            base64("ExportProductsTable").replace('=', "%3D")
        )),
        "{url}"
    );
    assert!(!url.contains("category"), "{url}");
}

#[laravel::test(app = common::app)]
async fn it_streams_every_filtered_and_sorted_row_as_a_csv_download(app: Application) {
    app.travel_to(FROZEN_NOW.parse::<laravel::time::Timestamp>().unwrap());

    let url = export_url(&app, "/export-products").await;
    let response = app
        .get(format!(
            "{url}&export_products_filter[category]=office&export_products_sort=-price&export_products_page=2&export_products_perPage=10"
        ))
        .header("x-permission", EXPORT_PERMISSION)
        .await;

    response
        .assert_ok()
        .assert_header("content-type", "text/csv; charset=UTF-8")
        .assert_download("export-products-2026-10-18.csv");

    assert_eq!(
        response.text(),
        rows(&[
            "\"Standing desk\",DK-200,\"EUR 699.0\",\"2 & counting\",Yes",
            "\"Office chair\",CH-100,\"EUR 249.0\",\"4 & counting\",Yes",
            "\"Filing cabinet\",CB-400,\"EUR 189.0\",\"1 & counting\",No",
            "\"Desk lamp\",LP-300,\"EUR 59.95\",\"6 & counting\",Yes",
            "\"Desk organiser\",DO-310,\"EUR 19.95\",\"25 & counting\",Yes",
            "\"Coat hook A\\B\",HK-150,\"EUR 7.25\",\"40 & counting\",Yes",
        ])
    );
}

#[laravel::test(app = common::app)]
async fn the_search_and_the_default_sort_apply_to_the_export(app: Application) {
    let url = export_url(&app, "/export-products").await;

    assert_eq!(
        csv(&app, &format!("{url}&export_products_filter[global]=desk")).await,
        rows(&[
            "\"Desk lamp\",LP-300,\"EUR 59.95\",\"6 & counting\",Yes",
            "\"Desk organiser\",DO-310,\"EUR 19.95\",\"25 & counting\",Yes",
            "\"Standing desk\",DK-200,\"EUR 699.0\",\"2 & counting\",Yes",
        ])
    );
}

#[laravel::test(app = common::app)]
async fn commas_quotes_newlines_and_formulas_are_escaped(app: Application) {
    let name = "Desk, \"XL\"\nwhite";
    let sku = "=HYPERLINK(\"x\")";

    db::query!(
        "INSERT INTO products (id, name, sku, category, price, stock, active) VALUES (99, {name}, {sku}, 'office', 1.5, 3, 1)"
    )
    .insert()
    .await
    .unwrap();

    let url = export_url(&app, "/export-products").await;

    assert_eq!(
        csv(
            &app,
            &format!("{url}&export_products_filter[sku]=HYPERLINK")
        )
        .await,
        rows(&[
            "\"Desk, \"\"XL\"\"\nwhite\",\"'=HYPERLINK(\"\"x\"\")\",\"EUR 1.5\",\"3 & counting\",Yes"
        ])
    );
}

#[laravel::test(app = common::app)]
async fn the_export_picks_its_columns_filename_and_decimal_separator(app: Application) {
    let url = signed(&[("table", &base64("SelectedColumnsExportTable"))]);
    let response = app.get(url).await;

    response
        .assert_ok()
        .assert_download("selected products.csv");

    assert_eq!(
        response.text(),
        format!(
            "{BYTE_ORDER_MARK}\"Price (EUR)\";SKU;\"Released On\"\n59,95;LP-300;2026-11-12\n89,5;KN-110;1999-12-31\n"
        )
    );
}

#[laravel::test(app = common::app)]
async fn a_changed_unsigned_or_moved_url_is_refused(app: Application) {
    let url = export_url(&app, "/export-products").await;
    let (unsigned, signature) = url.split_once("&signature=").unwrap();

    let replacement = if signature.ends_with('0') { '1' } else { '0' };
    let tampered = format!(
        "{unsigned}&signature={}{replacement}",
        &signature[..signature.len() - 1]
    );
    let swapped = url.replace(
        &base64("ExportProductsTable").replace('=', "%3D"),
        &base64("SkuProductsTable").replace('=', "%3D"),
    );

    for refused in [tampered.as_str(), unsigned, swapped.as_str()] {
        app.get(refused)
            .header("x-permission", EXPORT_PERMISSION)
            .await
            .assert_status(403);
    }
}

#[laravel::test(app = common::app)]
async fn an_expired_url_is_refused(app: Application) {
    let url = export_url(&app, "/export-products").await;

    app.travel(721.minutes());

    app.get(&url)
        .header("x-permission", EXPORT_PERMISSION)
        .await
        .assert_status(403);
}

#[laravel::test(app = common::app)]
async fn the_signed_parameters_limit_the_rows_and_cannot_be_swapped(app: Application) {
    let url = export_url(&app, "/category-products/garden").await;

    let body = csv(&app, &url).await;
    assert_eq!(body.lines().count(), 7, "{body}");
    assert!(
        body.contains("Lawn mower") && !body.contains("Office chair"),
        "{body}"
    );

    let swapped = url.replace(
        &base64(r#"{"category":"garden"}"#).replace('=', "%3D"),
        &base64(r#"{"category":"office"}"#).replace('=', "%3D"),
    );
    assert_ne!(swapped, url);

    app.get(&swapped).await.assert_status(403);
}

#[laravel::test(app = common::app)]
async fn an_unauthorized_user_gets_no_export_and_a_forbidden_download(app: Application) {
    let url = export_url(&app, "/export-products").await;
    let props: Value = app.get("/export-products").await.assert_ok().json();

    assert_eq!(props["export"], Value::Null);
    app.get(&url).await.assert_status(403);
}

#[laravel::test(app = common::app)]
async fn a_table_without_an_export_is_not_found(app: Application) {
    let url = signed(&[("table", &base64("SkuProductsTable"))]);

    app.get(&url).await.assert_status(404);
    app.get(signed(&[("table", &base64("UnknownTable"))]))
        .await
        .assert_status(404);
}

#[laravel::test(app = common::app)]
async fn a_table_rendered_without_its_definition_or_with_its_own_url_sends_no_signed_url(
    _app: Application,
) {
    let request = TableRequest::new("http://localhost/products", "");

    let unsigned = products_table()
        .exportable(Export::new().label("Download"))
        .render(&request)
        .await
        .unwrap();

    let own = products_table()
        .exportable(Export::new().url("/products.csv"))
        .render(&request)
        .await
        .unwrap();

    assert_eq!(
        unsigned["export"],
        json!({ "label": "Download", "url": null })
    );
    assert_eq!(
        own["export"],
        json!({ "label": "Export", "url": "/products.csv" })
    );
}
