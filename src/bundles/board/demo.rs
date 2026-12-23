//! Demo set `board`: the boards of the demo teams' spaces with the default
//! columns, one card in "In Arbeit" and one in its sub-column "fertig",
//! and a priority queue lane "Dringend" (BRD-02) whose fields "Bereit" and
//! "In Arbeit" form the merged cell "Eilt" with its own WIP limit (BRD-01).
//! The board of the viewer's team takes its columns from the field
//! "Status" (#219); its own columns stay dormant.

use ulb_bundle_board::Part;
use ulb_bundle_board::cells::{Cell, Lane};

use super::KEY;
use super::definition::{AxisDef, Definition, ModeKey};
use super::setup::store_definition;
use super::view::{Layout, columns_of, ensure, store_cells, store_lanes};
use super::{Board, BoardCard};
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
            urgent_lane(&board).await?;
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
                    lane_id: None,
                    part: part.key(),
                    state: item.state.clone()
                })
                .await?;
            }
            if title == PLACED[0].0 && board.definition_version == 0 {
                let definition = Definition {
                    axis: Some(AxisDef {
                        fields: vec!["work_items.state".to_owned()],
                        mode: ModeKey::All,
                        subset: Vec::new(),
                    }),
                    filter: Vec::new(),
                };
                store_definition(&board, &definition, None).await?;
            }
        }
        Ok(())
    })
}

/// Adds the queue lane "Dringend" with the merged cell "Eilt" over "Bereit" and
/// "In Arbeit", once.
async fn urgent_lane(board: &Board) -> laravel::Result<()> {
    let layout = Layout::load(board, None).await?;
    if layout.lanes.len() > 1 {
        return Ok(());
    }
    let ids: Vec<Option<u64>> = layout.lanes.iter().map(|lane| Some(lane.id)).chain([None]).collect();
    let mut wanted: Vec<Lane> = layout
        .lanes
        .iter()
        .map(|lane| Lane {
            name: lane.name.clone(),
            queue: lane.queue,
        })
        .collect();
    wanted.push(Lane {
        name: "Dringend".to_owned(),
        queue: true,
    });
    store_lanes(board, &layout.lanes, &wanted, &ids).await?;
    let layout = Layout::load(board, None).await?;
    let cell = Cell {
        name: "Eilt".to_owned(),
        lanes: (1, 1),
        columns: (0, 1),
        wip_limit: Some(2),
    };
    store_cells(board, &layout, &[cell]).await
}
