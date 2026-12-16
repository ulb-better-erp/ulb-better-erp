//! Availability and response time per service from Grafana (#107, bundle
//! `metrics-reports`, KPI-03, `okf/architecture/metrics-reports.md`). A new
//! table; existing data is not touched. One row per service (catalog
//! System), refreshed every hour: the values Grafana gave last, when, and
//! why the last read failed, if it did.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("metrics_service_health", |table| {
            table.id();
            table.string("entity_ref").length(255).unique();
            table.integer("availability_permille").nullable();
            table.big_integer("response_ms").nullable();
            table.timestamp("read_at").nullable();
            table.text("problem").nullable();
            table.timestamps();
        })
        .await?;
    Ok(())
}
