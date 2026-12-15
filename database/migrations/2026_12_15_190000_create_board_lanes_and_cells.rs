//! Lanes and merged cells of a board (#27, BRD-01,
//! `okf/architecture/board.md`): the rows of the board, rectangles of
//! lanes x columns with a WIP limit of their own, and the lane of a card.
//! New tables and a nullable column; every existing board gets the lane
//! "Alle Karten", and a card without a lane stands in the first lane.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("board_lanes", |table| {
            table.id();
            table.foreign_id("board_id").references("boards").cascade_on_delete();
            table.integer("position");
            table.string("name").length(60);
            table.timestamps();

            table.index(["board_id", "position"]);
        })
        .await?;
    tx.schema()
        .create("board_cells", |table| {
            table.id();
            table.foreign_id("board_id").references("boards").cascade_on_delete();
            table.string("name").length(60);
            // The rectangle by its corner lanes and columns; removed with any of them.
            table.foreign_id("lane_from_id").references("board_lanes").cascade_on_delete();
            table.foreign_id("lane_to_id").references("board_lanes").cascade_on_delete();
            table.foreign_id("column_from_id").references("board_columns").cascade_on_delete();
            table.foreign_id("column_to_id").references("board_columns").cascade_on_delete();
            table.integer("wip_limit").nullable();
            table.timestamps();

            table.index(["board_id"]);
        })
        .await?;
    tx.query(
        "ALTER TABLE board_cards ADD COLUMN lane_id bigint NULL REFERENCES board_lanes (id) ON DELETE SET NULL",
    )
    .statement()
    .await?;
    tx.query(
        "INSERT INTO board_lanes (board_id, position, name, created_at, updated_at)
         SELECT id, 0, 'Alle Karten', created_at, updated_at FROM boards",
    )
    .statement()
    .await?;
    Ok(())
}
