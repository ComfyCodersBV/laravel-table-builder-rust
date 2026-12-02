use laravel::db::{self, seeder};

use crate::products::Product;

#[seeder(default)]
pub async fn database() -> laravel::Result<()> {
    let products: Vec<Product> =
        serde_json::from_str(include_str!("../../tests/fixtures/products.seed.json"))
            .map_err(|error| laravel::Error::new(500, error))?;

    for product in products {
        db::query!(
            "INSERT INTO products (id, name, sku, category, price, stock, active, released_on, starts_at, ends_at, ends_on, sort_order) VALUES ({product.id}, {product.name}, {product.sku}, {product.category}, {product.price}, {product.stock}, {product.active}, {product.released_on}, {product.starts_at}, {product.ends_at}, {product.ends_on}, {product.sort_order})"
        )
        .insert()
        .await?;
    }

    Ok(())
}
