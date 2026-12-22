//! The personal data check's proposal of V3 (CLS-02.8, #707) on each
//! artefact's class row: the kinds found, comma separated, never a value;
//! and the kinds a person dismissed, which propose nothing again. Both are
//! empty for every existing row.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for statement in [
        "ALTER TABLE artifact_classes ADD COLUMN proposal varchar(255) NULL",
        "ALTER TABLE artifact_classes ADD COLUMN proposal_dismissed varchar(255) NULL",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
