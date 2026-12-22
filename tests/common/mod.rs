use laravel::db::{self, Migrations};
use laravel::http::{Json, Request};
use laravel::time::civil::{Date, DateTime};
use laravel::url::InvalidSignature;
use laravel::{Application, Result};
use serde::Deserialize;
use serde_json::{Value, json};
use tranquil_tools_table_builder::{TableBuilderServiceProvider, TableDefinition};

#[path = "../../demo/src/products.rs"]
mod products;
pub mod tables;

#[allow(unused_imports)]
pub use products::{Product, ProductsTable, products_table};

pub const APP_KEY: &str = "base64:2fl+Ktvkfl+Fuz4Qp/A75G2RTiWVA/ZoKZvp6fiiM10=";

pub fn migrations() -> Migrations {
    db::migrations!("tests/migrations")
}

const DATABASE_URL_VARIABLE: &str = "TEST_DATABASE_URL";

fn database_url() -> String {
    std::env::var(DATABASE_URL_VARIABLE)
        .ok()
        .filter(|url| !url.is_empty())
        .unwrap_or_else(|| "sqlite::memory:".to_owned())
}

pub fn app() -> Application {
    app_with(|provider| provider)
}

pub fn app_with(
    configure: impl Fn(TableBuilderServiceProvider) -> TableBuilderServiceProvider + 'static,
) -> Application {
    Application::configure()
        .for_testing("./")
        .with_env("APP_URL", "http://localhost")
        .with_env("APP_KEY", APP_KEY)
        .with_env("DB_CONNECTION", "testing")
        .with_env("DATABASE_URL", database_url())
        .with_migrations(migrations())
        .refresh_database()
        .seed(seed)
        .with_providers(|providers| {
            providers.add(configure(
                TableBuilderServiceProvider::new()
                    .table::<ProductsTable>()
                    .table::<tables::CategoryProductsTable>()
                    .table::<tables::GuardedProductsTable>()
                    .table::<tables::SkuProductsTable>()
                    .table::<tables::ExportProductsTable>()
                    .table::<tables::SelectedColumnsExportTable>()
                    .table::<tables::OfficeReorderTable>()
                    .table::<tables::NamedOfficeReorderTable>()
                    .table::<tables::GuardedReorderTable>()
                    .table::<tables::SupplierProductsTable>()
                    .table::<tables::OptionsProductsTable>()
                    .table::<tables::NormalizedProductsTable>()
                    .table::<tables::MultipleProductsTable>()
                    .table::<tables::ToggleProductsTable>()
                    .table::<tables::PowerProductsTable>()
                    .table::<tables::ContactRowsTable>()
                    .table::<tables::EditProductsTable>()
                    .table::<tables::UnguardedEditTable>()
                    .table::<tables::EditableContactsTable>()
                    .table::<tables::EditableProductsTable>(),
            ));
        })
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.get("/products", products);
                route.get("/table/bulk-action", signature);
                route.get("/table/reorder", signature);
                route.get("/table/update-cell", signature);
                route.get("/table/update-cells", signature);
                route.get("/edit-products", tables::edit_products);
                route.get("/unguarded-edit", tables::unguarded_edit);
                route.get("/editable-contacts", tables::editable_contacts);
                route.get("/editable-products", tables::editable_products);
                route.get("/category-products/{category}", tables::category_products);
                route.get("/guarded-products", tables::guarded_products);
                route.get("/export-products", tables::export_products);
                route.get("/sku-products", tables::sku_products);
                route.get("/unregistered-products", tables::unregistered_products);
                route.post("/unguarded/bulk-action", tables::unguarded_bulk_action);
                route.get("/office-reorder", tables::office_reorder);
                route.get("/named-office-reorder", tables::named_office_reorder);
                route.get("/guarded-reorder", tables::guarded_reorder);
                route.post("/unguarded/reorder", tables::unguarded_reorder);
                route.get("/supplier-products", tables::supplier_products);
                route.get("/products-with-options", tables::options_products);
                route.get("/normalized-products", tables::normalized_products);
                route.get("/multiple-products", tables::multiple_products);
                route.get("/toggle-products", tables::toggle_products);
                route.get("/power-products", tables::power_products);
                route.get("/contacts", tables::contacts_page);
                route.get("/contact-rows", tables::contact_rows);
                route.get(
                    "/products-without-their-relation",
                    tables::products_without_their_relation,
                );
            });
        })
        .create()
}

async fn seed() -> Result<()> {
    let suppliers: Vec<SeededSupplier> =
        serde_json::from_str(include_str!("../fixtures/suppliers.seed.json"))
            .map_err(|error| laravel::Error::new(500, error))?;

    for supplier in suppliers {
        db::query!("INSERT INTO suppliers (id, name) VALUES ({supplier.id}, {supplier.name})")
            .insert()
            .await?;
    }

    let products: Vec<SeededProduct> =
        serde_json::from_str(include_str!("../fixtures/products.seed.json"))
            .map_err(|error| laravel::Error::new(500, error))?;

    for product in products {
        db::query!(
            "INSERT INTO products (id, name, sku, category, price, stock, active, released_on, starts_at, ends_at, ends_on, sort_order, supplier_id) VALUES ({product.id}, {product.name}, {product.sku}, {product.category}, {product.price}, {product.stock}, {product.active}, {product.released_on}, {product.starts_at}, {product.ends_at}, {product.ends_on}, {product.sort_order}, {product.supplier_id})"
        )
        .insert()
        .await?;
    }

    Ok(())
}

async fn products(request: Request) -> Result<Json<Value>> {
    Ok(Json(ProductsTable.render(&request).await?))
}

async fn signature(request: Request) -> Json<Value> {
    let state = match request.validate_signature(&[]) {
        Ok(()) => "valid",
        Err(InvalidSignature::Expired) => "expired",
        Err(_) => "invalid",
    };

    Json(json!({ "signature": state }))
}

#[derive(Deserialize)]
struct SeededProduct {
    id: i64,
    name: String,
    sku: String,
    category: String,
    price: f64,
    stock: i64,
    active: i64,
    released_on: Option<Date>,
    starts_at: Option<DateTime>,
    ends_at: Option<DateTime>,
    ends_on: Option<Date>,
    sort_order: i64,
    supplier_id: Option<i64>,
}

#[derive(Deserialize)]
struct SeededSupplier {
    id: i64,
    name: String,
}
