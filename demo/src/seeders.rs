use laravel::db::{self, seeder};
use laravel::time::civil::{Date, DateTime};
use serde::Deserialize;

#[seeder(default)]
pub async fn database() -> laravel::Result<()> {
    let suppliers: Vec<SeededSupplier> =
        serde_json::from_str(include_str!("../../tests/fixtures/suppliers.seed.json"))
            .map_err(|error| laravel::Error::new(500, error))?;

    for supplier in suppliers {
        db::query!("INSERT INTO suppliers (id, name) VALUES ({supplier.id}, {supplier.name})")
            .insert()
            .await?;
    }

    let products: Vec<SeededProduct> =
        serde_json::from_str(include_str!("../../tests/fixtures/products.seed.json"))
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
