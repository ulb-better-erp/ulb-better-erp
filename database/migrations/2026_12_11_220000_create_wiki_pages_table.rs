//! The wiki of a team space (#35, bundle `wiki`, CHT-08, GRD-04,
//! `okf/architecture/wiki.md`). A new table; existing data is not touched.
//!
//! `wiki_pages` is the platform's copy of the pages of the GitLab group
//! wiki of the space's team (`group_id`): title and text to show and edit.
//! A page made in the platform waits (`pending`) until the outbox created
//! it in GitLab; its slug stays empty until then. `version` counts every
//! change of the copy, so an edit based on an older text is refused
//! instead of overwriting a newer one. Deleting a space is not possible
//! yet, so the foreign key only guards against a wrong id.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("wiki_pages", |table| {
            table.id();
            table.foreign_id("space_id").references("spaces").restrict_on_delete();
            table.big_integer("group_id");
            table.string("slug").length(1024).nullable();
            table.string("title").length(1024);
            table.text("content");
            table.string("format").length(16);
            table.big_integer("version");
            table.string("sync_state").length(16);
            table.timestamps();

            table.index(["space_id", "id"]);
        })
        .await?;
    for statement in [
        "CREATE UNIQUE INDEX wiki_pages_space_slug ON wiki_pages (space_id, slug) WHERE slug IS NOT NULL",
        "ALTER TABLE wiki_pages ADD CONSTRAINT wiki_pages_sync_state_known \
         CHECK (sync_state IN ('pending', 'synced', 'failed'))",
        "ALTER TABLE wiki_pages ADD CONSTRAINT wiki_pages_synced_has_slug \
         CHECK (sync_state <> 'synced' OR slug IS NOT NULL)",
        "ALTER TABLE wiki_pages ADD CONSTRAINT wiki_pages_version_positive CHECK (version >= 1)",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
