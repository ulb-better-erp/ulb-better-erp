//! What already lies in a V3 space starts as V3 (CLS-02.5, #707): one row
//! of class V3 per requirement, ticket and wiki page of such a space.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for backfill in [
        "INSERT INTO artifact_classes \
            (artifact_prefix, artifact_number, space_id, class, default_class, created_at, updated_at) \
         SELECT 'REQ', artefact.id, artefact.space_id, 'V3', 'V3', now(), now() \
         FROM requirements AS artefact JOIN spaces ON spaces.id = artefact.space_id WHERE spaces.class = 'V3' \
         ON CONFLICT (artifact_prefix, artifact_number) DO UPDATE SET class = 'V3'",
        "INSERT INTO artifact_classes \
            (artifact_prefix, artifact_number, space_id, class, default_class, created_at, updated_at) \
         SELECT 'TK', artefact.id, artefact.space_id, 'V3', 'V3', now(), now() \
         FROM tickets AS artefact JOIN spaces ON spaces.id = artefact.space_id WHERE spaces.class = 'V3' \
         ON CONFLICT (artifact_prefix, artifact_number) DO UPDATE SET class = 'V3'",
        "INSERT INTO artifact_classes \
            (artifact_prefix, artifact_number, space_id, class, default_class, created_at, updated_at) \
         SELECT 'WIKI', artefact.id, artefact.space_id, 'V3', 'V3', now(), now() \
         FROM wiki_pages AS artefact JOIN spaces ON spaces.id = artefact.space_id WHERE spaces.class = 'V3' \
         ON CONFLICT (artifact_prefix, artifact_number) DO UPDATE SET class = 'V3'",
    ] {
        tx.query(backfill).statement().await?;
    }
    Ok(())
}
