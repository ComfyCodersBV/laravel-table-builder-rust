use laravel::db::{self, Migrations};
use laravel::http::{Json, Request};
use laravel::{Application, Result};
use serde_json::Value;
use tranquil_tools_table_builder::TableRequest;

#[path = "../../demo/src/products.rs"]
mod products;

pub use products::{Product, products_table};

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
    Application::configure()
        .for_testing("./")
        .with_env("APP_URL", "http://localhost")
        .with_env("DB_CONNECTION", "testing")
        .with_env("DATABASE_URL", database_url())
        .with_migrations(migrations())
        .refresh_database()
        .seed(seed)
        .with_routing(|routing, _| {
            routing.routes(|route| {
                route.get("/products", products);
            });
        })
        .create()
}

async fn seed() -> Result<()> {
    let products: Vec<Product> =
        serde_json::from_str(include_str!("../fixtures/products.seed.json"))
            .map_err(|error| laravel::Error::new(500, error))?;

    for product in products {
        db::query!(
            "INSERT INTO products (id, name, sku, category, price, stock, active, released_on, starts_at, ends_at, ends_on) VALUES ({product.id}, {product.name}, {product.sku}, {product.category}, {product.price}, {product.stock}, {product.active}, {product.released_on}, {product.starts_at}, {product.ends_at}, {product.ends_on})"
        )
        .insert()
        .await?;
    }

    Ok(())
}

async fn products(request: Request) -> Result<Json<Value>> {
    let table_request = TableRequest::from_request(&request);

    Ok(Json(products_table().render(&table_request).await?))
}
