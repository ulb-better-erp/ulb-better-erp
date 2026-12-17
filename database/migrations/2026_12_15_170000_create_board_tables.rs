//! The Kanban board of a space (#26, BRD-03, BRD-04, BRD-05,
//! `okf/architecture/board.md`): one board per space, its columns and
//! where a card (a work item) stands. New tables; existing data is not
//! touched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("boards", |table| {
            table.id();
            table.foreign_id("space_id").references("spaces").cascade_on_delete();
            // Raised by every change; the row lock serialises the writers.
            table.big_integer("version").default(1);
            table.timestamps();

            table.unique(["space_id"]);
        })
        .await?;
    tx.schema()
        .create("board_columns", |table| {
            table.id();
            table.foreign_id("board_id").references("boards").cascade_on_delete();
            table.integer("position");
            table.string("name").length(60);
            table.integer("wip_limit").nullable();
            table.boolean("split").default(false);
            table.boolean("done").default(false);
            table.timestamps();

            table.index(["board_id", "position"]);
        })
        .await?;
    tx.schema()
        .create("board_cards", |table| {
            table.id();
            table.foreign_id("work_item_id").references("work_items").cascade_on_delete();
            table.foreign_id("column_id").references("board_columns").cascade_on_delete();
            // `doing` or `done` (sub-columns, BRD-03).
            table.string("part").length(8);
            // The GitLab state the move asked for, kept while GitLab has
            // not taken it yet.
            table.string("state").length(16);
            table.timestamps();

            table.unique(["work_item_id"]);
            table.index(["column_id"]);
        })
        .await?;
    tx.query(
        "ALTER TABLE board_cards ADD CONSTRAINT board_cards_part CHECK (part IN ('doing', 'done'))",
    )
    .statement()
    .await?;
    Ok(())
}
