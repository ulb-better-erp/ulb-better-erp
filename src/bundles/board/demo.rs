//! Demo set `board`: the boards of the demo teams' spaces with the default
//! columns, one card in "In Arbeit" and one in its sub-column "fertig".

use ulb_bundle_board::Part;

use super::BoardCard;
use super::KEY;
use super::view::{columns_of, ensure};
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// Work item title, column name, part.
const PLACED: [(&str, &str, Part); 2] = [
    ("Viewer für Handschriften", "In Arbeit", Part::Doing),
    ("Katalogexport beschleunigen", "In Arbeit", Part::Done),
];

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["gitlab-sync"],
        description: "The boards of the demo spaces with a card in \"In Arbeit\" and one in its sub-column \"fertig\"",
        seed: seed_board,
    }
}

fn missing(what: &str) -> laravel::Error {
    laravel::abort_with(500, format!("demo board: {what} is missing"))
}

fn seed_board(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        for (title, column, part) in PLACED {
            let item = WorkItem::first_where(WorkItem::title.eq(title))
                .await?
                .ok_or_else(|| missing(title))?;
            let space = crate::bundles::work_items::team_space(&item)
                .await?
                .ok_or_else(|| missing("the space of the demo team"))?;
            let board = ensure(&space).await?;
            let column = columns_of(&board)
                .await?
                .into_iter()
                .find(|row| row.name == column)
                .ok_or_else(|| missing(column))?;
            if BoardCard::first_where(BoardCard::work_item_id.eq(item.id))
                .await?
                .is_none()
            {
                laravel::model::create!(BoardCard {
                    work_item_id: item.id,
                    column_id: column.id,
                    part: part.key(),
                    state: item.state.clone()
                })
                .await?;
            }
        }
        Ok(())
    })
}
