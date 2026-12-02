use laravel::inertia::{self, Page, Props, props};
use laravel::prelude::*;
use tranquil_tools_table_builder::{TableDefinition, translations};

use crate::products::ProductsTable;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, _request: &Request) -> laravel::Result<Props> {
        Ok(props! {
            "vue_table_builder_table_translations" => translations(),
        })
    }
}

pub async fn products(request: Request) -> laravel::Result<Page> {
    let table = ProductsTable.render(&request).await?;

    Ok(inertia::render("Products", props! { products => table }))
}
