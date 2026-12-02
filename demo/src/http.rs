use laravel::inertia::{self, Page, Props, props};
use laravel::prelude::*;
use tranquil_tools_table_builder::{TableRequest, translations};

use crate::products::products_table;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, _request: &Request) -> laravel::Result<Props> {
        Ok(props! {
            "vue_table_builder_table_translations" => translations(),
        })
    }
}

pub async fn products(request: Request) -> laravel::Result<Page> {
    let table = products_table()
        .render(&TableRequest::from_request(&request)?)
        .await?;

    Ok(inertia::render("Products", props! { products => table }))
}
