use laravel::db::{self, Migrations};
use laravel::http::{Json, Request};
use laravel::{Application, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use table_builder::{Alignment, Column, Filter, Table, TableRequest};

#[derive(Debug, Clone, db::FromRow, Serialize, Deserialize)]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub sku: String,
    pub category: String,
    pub price: f64,
    pub stock: i64,
    pub active: i64,
}

pub fn migrations() -> Migrations {
    db::migrations!("tests/migrations")
}

pub fn app() -> Application {
    Application::configure()
        .for_testing("./")
        .with_env("APP_URL", "http://localhost")
        .with_env("DB_CONNECTION", "sqlite")
        .with_env("DATABASE_URL", "sqlite::memory:")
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
            "INSERT INTO products (id, name, sku, category, price, stock, active) VALUES ({product.id}, {product.name}, {product.sku}, {product.category}, {product.price}, {product.stock}, {product.active})"
        )
        .insert()
        .await?;
    }

    Ok(())
}

pub fn euro(amount: f64) -> String {
    let cents = (amount * 100.0).round() as i64;
    let whole = (cents / 100).to_string();

    let mut grouped = String::new();

    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }

        grouped.push(digit);
    }

    format!("€ {grouped},{:02}", cents % 100)
}

pub fn products_table() -> Table<Product> {
    Table::for_query(db::table("products"))
        .name("products")
        .with_global_search(["name", "sku"])
        .filter(Filter::select(
            "category",
            [
                ("office", "Office"),
                ("kitchen", "Kitchen"),
                ("garden", "Garden"),
            ],
        ))
        .filter(Filter::text("sku").label("SKU"))
        .column(Column::new("name").label("Name").sortable())
        .column(Column::new("sku").label("SKU").can_be_hidden(false))
        .column(Column::new("category").label("Category"))
        .column(
            Column::new("price")
                .label("Price")
                .sortable()
                .align(Alignment::Right)
                .format(|_, product: &Product| Value::from(euro(product.price))),
        )
        .column(
            Column::new("stock")
                .label("Stock")
                .sortable()
                .align(Alignment::Right),
        )
        .column(Column::new("active").label("Active").boolean())
        .default_sort("name")
        .per_page_options([5, 10, 25])
        .paginate(5)
}

async fn products(request: Request) -> Result<Json<Value>> {
    let table_request = TableRequest::from_request(&request)?;

    Ok(Json(products_table().render(&table_request).await?))
}
