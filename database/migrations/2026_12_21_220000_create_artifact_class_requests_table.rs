//! Lowering an artefact's class below its default (CLS-02.7, #707): the
//! request waits here, with its reason, until a second person who may edit
//! the artefact approves it. At most one waiting request per artefact; the
//! decided ones stay as the record of who lowered what and why. Accounts
//! restrict (they are disabled, never deleted, #8).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("artifact_class_requests", |table| {
            table.id();
            table.string("artifact_prefix").length(16);
            table.big_integer("artifact_number");
            // The class asked for, below the artefact's default.
            table.string("class").length(2);
            table.text("reason");
            table.string("status").length(12);
            table.foreign_id("requested_by").references("users").restrict_on_delete();
            table.foreign_id("decided_by").nullable().references("users").restrict_on_delete();
            table.timestamp("decided_at").nullable();
            table.timestamps();
        })
        .await?;
    tx.query(
        "ALTER TABLE artifact_class_requests ADD CONSTRAINT artifact_class_requests_values \
         CHECK (class IN ('V1', 'V2', 'V3') \
            AND status IN ('waiting', 'approved', 'withdrawn', 'superseded') \
            AND length(btrim(reason)) BETWEEN 1 AND 1000)",
    )
    .statement()
    .await?;
    tx.query(
        "CREATE UNIQUE INDEX artifact_class_requests_one_waiting \
         ON artifact_class_requests (artifact_prefix, artifact_number) WHERE status = 'waiting'",
    )
    .statement()
    .await?;
    Ok(())
}
