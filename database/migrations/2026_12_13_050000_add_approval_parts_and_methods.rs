//! RACI/DACI for approvals (#45, ANF-06, `okf/architecture/approvals.md`):
//! each rule names the part its role's holders play (do, approve, consult,
//! inform; existing rules approve), and an artifact type may name its
//! method (RACI unless set). Existing data keeps its meaning.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE approval_rules ADD COLUMN part varchar(16) NOT NULL DEFAULT 'approve'")
        .statement()
        .await?;
    tx.query(
        "ALTER TABLE approval_rules ADD CONSTRAINT approval_rules_part \
         CHECK (part IN ('do', 'approve', 'consult', 'inform'))",
    )
    .statement()
    .await?;
    // One role may play several parts for one target (approve tickets and
    // be informed about them), each once.
    tx.query("DROP INDEX approval_rules_unique").statement().await?;
    tx.query(
        "CREATE UNIQUE INDEX approval_rules_unique ON approval_rules (role_id, artifact_type, space_id, part) \
         NULLS NOT DISTINCT",
    )
    .statement()
    .await?;
    tx.schema()
        .create("approval_methods", |table| {
            table.id();
            // The prefix of an artifact type, such as `TK`; one method per type.
            table.string("artifact_type").length(16).unique();
            table.string("method").length(8);
            table.timestamps();
        })
        .await?;
    tx.query("ALTER TABLE approval_methods ADD CONSTRAINT approval_methods_method CHECK (method IN ('raci', 'daci'))")
        .statement()
        .await?;
    Ok(())
}
