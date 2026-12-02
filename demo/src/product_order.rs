use laravel::db;
use laravel::http::Request;
use serde_json::{Map, Value};
use tranquil_tools_table_builder::{Alignment, Column, Reorder, Table, TableDefinition};

use crate::products::Product;

pub struct ProductOrderTable;

impl TableDefinition for ProductOrderTable {
    type Row = Product;

    const NAME: &'static str = "ProductOrderTable";

    async fn table(&self, _request: &Request) -> laravel::Result<Table<Product>> {
        Ok(Table::for_query(db::table("products"))
            .name("product_order")
            .column(
                Column::new("sort_order")
                    .label("Position")
                    .sortable()
                    .align(Alignment::Right),
            )
            .column(Column::new("name").label("Name").sortable())
            .column(Column::new("sku").label("SKU"))
            .column(Column::new("category").label("Category"))
            .default_sort("sort_order")
            .reorderable(Reorder::new()))
    }

    async fn from_signed_parameters(
        _parameters: Map<String, Value>,
        _request: &Request,
    ) -> laravel::Result<Self> {
        Ok(Self)
    }
}
