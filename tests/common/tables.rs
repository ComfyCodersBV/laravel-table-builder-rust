#![allow(dead_code)]

use std::sync::Mutex;

use laravel::db::{self, col};
use laravel::http::{Json, Request, Response};
use serde_json::{Map, Value, json};
use tranquil_tools_table_builder::{
    BulkAction, BulkSelection, Column, Table, TableDefinition, bulk_action,
};

use super::Product;

pub static RECORDED_CALLS: Mutex<Vec<Value>> = Mutex::new(Vec::new());

pub const PURGE_PERMISSION: &str = "products.purge";

pub struct CategoryProductsTable {
    pub category: String,
}

impl TableDefinition for CategoryProductsTable {
    type Row = Product;

    const NAME: &'static str = "CategoryProductsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(Table::for_query(
            db::table("products").filter(col("category").eq(self.category.clone())),
        )
        .name("category_products")
        .with_global_search(["name"])
        .column(Column::new("name"))
        .bulk_action(BulkAction::new("Delete").each(|product: Product, _| delete(product.id))))
    }

    fn signed_parameters(&self) -> Map<String, Value> {
        let mut parameters = Map::new();
        parameters.insert("category".to_owned(), Value::from(self.category.as_str()));
        parameters
    }

    async fn from_signed_parameters(
        parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        let category = parameters
            .get("category")
            .and_then(Value::as_str)
            .ok_or_else(|| laravel::abort(404))?;

        Ok(Self {
            category: category.to_owned(),
        })
    }
}

pub struct GuardedProductsTable;

impl TableDefinition for GuardedProductsTable {
    type Row = Product;

    const NAME: &'static str = "GuardedProductsTable";

    async fn table(&self, request: &Request) -> laravel::Result<Table<Product>> {
        let may_purge = request.header("x-permission") == Some(PURGE_PERMISSION);

        Ok(Table::for_query(db::table("products"))
            .name("guarded_products")
            .column(Column::new("name"))
            .bulk_action(
                BulkAction::new("Purge")
                    .each(|product: Product, _| delete(product.id))
                    .authorize(may_purge),
            )
            .bulk_action(
                BulkAction::new("Touch")
                    .before(|selection: BulkSelection| async move {
                        record(json!(["before", selection.ids, selection.choice]));
                        Ok(())
                    })
                    .each(|product: Product, choice| async move {
                        record(json!(["each", product.id, choice]));
                        Ok(())
                    })
                    .after(|selection: BulkSelection| async move {
                        record(json!(["after", selection.ids, selection.choice]));
                        Ok(())
                    })
                    .choices([(1, "One"), (2, "Two")]),
            ))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct SkuProductsTable;

impl TableDefinition for SkuProductsTable {
    type Row = Product;

    const NAME: &'static str = "SkuProductsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(Table::for_query(db::table("products"))
            .name("sku_products")
            .row_key("sku")
            .column(Column::new("name"))
            .bulk_action(BulkAction::new("Delete").each(|product: Product, _| delete(product.id))))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub struct UnregisteredProductsTable;

impl TableDefinition for UnregisteredProductsTable {
    type Row = Product;

    const NAME: &'static str = "UnregisteredProductsTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(Table::for_query(db::table("products"))
            .bulk_action(BulkAction::new("Delete").each(|product: Product, _| delete(product.id))))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}

pub async fn category_products(request: Request) -> laravel::Result<Json<Value>> {
    let category = request.route("category").unwrap_or_default().to_owned();

    Ok(Json(
        CategoryProductsTable { category }.render(&request).await?,
    ))
}

pub async fn guarded_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(GuardedProductsTable.render(&request).await?))
}

pub async fn sku_products(request: Request) -> laravel::Result<Json<Value>> {
    Ok(Json(SkuProductsTable.render(&request).await?))
}

pub async fn unregistered_products(request: Request) -> Json<Value> {
    match UnregisteredProductsTable.render(&request).await {
        Ok(props) => Json(props),
        Err(error) => Json(json!({ "error": error.to_string() })),
    }
}

pub async fn unguarded_bulk_action(request: Request) -> laravel::Result<Response> {
    bulk_action(request).await
}

async fn delete(id: i64) -> laravel::Result<()> {
    db::table("products")
        .filter(col("id").eq(id))
        .delete()
        .await?;

    Ok(())
}

fn record(call: Value) {
    RECORDED_CALLS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(call);
}
