//! Board definitions (#219, BRF-01, BRF-03, BRF-04, `okf/architecture/board.md`):
//! a board's column axis and filter as versioned data, and the columns
//! derived from field values. New nullable columns and a new table: every
//! existing board keeps its own columns (no axis, version 0).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE boards ADD COLUMN definition text NULL")
        .statement()
        .await?;
    tx.query("ALTER TABLE boards ADD COLUMN definition_version integer NOT NULL DEFAULT 0")
        .statement()
        .await?;
    // A derived column: the JSON array of its value keys. Free columns have none.
    tx.query("ALTER TABLE board_columns ADD COLUMN value_key text NULL")
        .statement()
        .await?;
    tx.query(
        "CREATE UNIQUE INDEX board_columns_value_key_unique ON board_columns (board_id, value_key)
         WHERE value_key IS NOT NULL",
    )
    .statement()
    .await?;
    tx.schema()
        .create("board_definitions", |table| {
            table.id();
            table.foreign_id("board_id").references("boards").cascade_on_delete();
            table.integer("version");
            table.text("definition");
            table.foreign_id("user_id").nullable().references("users").null_on_delete();
            table.timestamps();

            table.unique(["board_id", "version"]);
        })
        .await?;
    Ok(())
}
