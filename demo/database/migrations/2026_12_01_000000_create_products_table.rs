use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("products", |table| {
            table.id();
            table.string("name");
            table.string("sku");
            table.string("category");
            table.double("price");
            table.integer("stock");
            table.integer("active");
        })
        .await
}
