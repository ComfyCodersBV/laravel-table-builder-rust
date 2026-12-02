use laravel::foundation::ApplicationBuilder;
use laravel::prelude::*;
use laravel::{Application, inertia};
use tranquil_tools_table_builder::TableBuilderServiceProvider;

use crate::http::{HandleInertiaRequests, products};
use crate::products::ProductsTable;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(TableBuilderServiceProvider::new().table::<ProductsTable>());
        })
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_routing(|routing, _| {
            routing.web(|route: &mut Router| {
                route.get("/", async || Redirect::to("/products"));
                route.get("/products", products);
            });
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
