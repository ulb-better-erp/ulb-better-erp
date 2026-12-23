//! Links of catalog services to connection kinds (#369): one row per
//! service and kind that may send data over it, with the state the last
//! change of a class or a clearance left. A new table, empty; no person is
//! stored.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("data_connection_links", |table| {
            table.id();
            table.string("kind").length(32);
            table.string("service").length(255);
            table.timestamp("suspended_since").nullable();
            table.string("reason").length(255).nullable();
            table.timestamps();
            table.unique(["kind", "service"]);
        })
        .await
}
