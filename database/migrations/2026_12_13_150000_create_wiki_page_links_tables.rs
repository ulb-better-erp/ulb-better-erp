//! Wiki pages linked with work items, and the files of a wiki page (#36,
//! CHT-06, `okf/architecture/wiki.md`): a file is a row of `space_files` in
//! the page's space (origin `wiki`); these rows say which page it belongs
//! to and which work items a page documents. New tables; existing data is
//! not touched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("wiki_page_links", |table| {
            table.id();
            table.foreign_id("wiki_page_id").references("wiki_pages").cascade_on_delete();
            table.foreign_id("work_item_id").references("work_items").cascade_on_delete();
            table.timestamps();

            // A page links a work item once.
            table.unique(["wiki_page_id", "work_item_id"]);
            // The pages of a work item.
            table.index(["work_item_id", "wiki_page_id"]);
        })
        .await?;
    tx.schema()
        .create("wiki_page_files", |table| {
            table.id();
            table.foreign_id("wiki_page_id").references("wiki_pages").cascade_on_delete();
            table.foreign_id("space_file_id").references("space_files").cascade_on_delete();
            table.timestamps();

            // A file belongs to one page.
            table.unique(["space_file_id"]);
            // The files of a page, newest first.
            table.index(["wiki_page_id", "id"]);
        })
        .await?;
    Ok(())
}
