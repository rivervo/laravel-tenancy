use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("domains", |table| {
            table.increments("id");
            table.string("domain").length(255).unique();
            table.string("tenant_id");
            table.timestamps();
            table
                .foreign("tenant_id")
                .references("tenants", "id")
                .cascade_on_update()
                .cascade_on_delete();
        })
        .await
}
