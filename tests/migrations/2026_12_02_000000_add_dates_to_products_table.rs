use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("products", |table| {
            table.date("released_on").nullable();
            table.date_time("starts_at").nullable();
            table.date_time("ends_at").nullable();
        })
        .await
}
