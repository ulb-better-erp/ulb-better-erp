use laravel::db::AnyTransaction;

// Certified dashboards (#417, BI-13, okf/architecture/bi-platform.md): a
// dashboard imported from `bi/dashboards/<space>/<name>.json` keeps the
// file's path; it is read-only for persons (copy to edit), and the next
// import of a changed file appends a version to it. No rows.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("bi_dashboards", |table| {
            table.string("certified_path").length(200).nullable();
            table.unique(["certified_path"]);
        })
        .await
}
