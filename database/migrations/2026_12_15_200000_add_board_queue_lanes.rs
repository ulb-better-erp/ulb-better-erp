//! Priority queue lanes (#28, BRD-02, `okf/architecture/board.md`): a lane
//! marked as queue orders its cards by rank. Two new columns with
//! defaults: every existing lane stays a plain lane, every card unranked.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("ALTER TABLE board_lanes ADD COLUMN queue boolean NOT NULL DEFAULT false")
        .statement()
        .await?;
    tx.query("ALTER TABLE board_cards ADD COLUMN rank integer NULL")
        .statement()
        .await?;
    Ok(())
}
