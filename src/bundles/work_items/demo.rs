//! Demo set `work-items`: the file "Metadaten-Vorlage.json" of the demo
//! set `files` (origin work-item) attached to the demo work item "Viewer
//! für Handschriften" of the same team, so its full page shows a file;
//! links between demo work items (one blocked card), a checklist and a
//! measure across both demo teams.

use ulb_bundle_work_items::links::{LinkKind, row};

use super::{ChecklistEntry, KEY, Measure, MeasurePart, WorkItemFile, WorkItemLink};
use crate::bundles::files::SpaceFile;
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// Work item title, then the name of the file of its team's space.
const ATTACHED: [(&str, &str); 1] = [("Viewer für Handschriften", "Metadaten-Vorlage.json")];

/// Work item, link kind, other work item (by title).
const LINKS: [(&str, LinkKind, &str); 2] = [
    ("Suchindex neu aufbauen", LinkKind::Blocks, "Viewer für Handschriften"),
    (
        "Katalogexport beschleunigen",
        LinkKind::RelatesTo,
        "Normdaten nachladen",
    ),
];

/// Work item, then its checklist with done marks.
const CHECKLISTS: [(&str, &[(&str, bool)]); 1] = [(
    "Katalogexport beschleunigen",
    &[
        ("Messung des Exports", true),
        ("Index für Signaturen", false),
        ("Lasttest", false),
    ],
)];

/// A measure across the two demo teams: title, then its parts (work item
/// title, the team's forecast).
const MEASURE: (&str, [(&str, Option<&str>); 2]) = (
    "Neue Recherche-Oberfläche",
    [
        ("Normdaten nachladen", Some("2027-03-31")),
        ("Viewer für Handschriften", Some("2027-05-29")),
    ],
);

async fn seed_measure() -> laravel::Result<()> {
    let (title, parts) = MEASURE;
    if Measure::first_where(Measure::title.eq(title)).await?.is_some() {
        return Ok(());
    }
    let measure = laravel::model::create!(Measure { title: title }).await?;
    for (item, forecast) in parts {
        let item = demo_item(item).await?;
        laravel::model::create!(MeasurePart {
            measure_id: measure.id,
            work_item_id: item.id,
            org_unit_id: item.org_unit_id,
            forecast_on: forecast.map(str::to_owned)
        })
        .await?;
    }
    Ok(())
}

async fn demo_item(title: &str) -> laravel::Result<WorkItem> {
    WorkItem::first_where(WorkItem::title.eq(title))
        .await?
        .ok_or_else(|| laravel::abort_with(500, format!("demo work item `{title}` is missing")))
}

async fn seed_links_and_checklists() -> laravel::Result<()> {
    for (this, kind, other) in LINKS {
        let (this, other) = (demo_item(this).await?, demo_item(other).await?);
        let row = row(this.id, other.id, kind).map_err(|error| laravel::abort_with(500, error.to_string()))?;
        let present = WorkItemLink::query()
            .filter(WorkItemLink::from_item_id.eq(row.from))
            .filter(WorkItemLink::to_item_id.eq(row.to))
            .filter(WorkItemLink::kind.eq(row.kind.key()))
            .count()
            .await?;
        if present == 0 {
            laravel::model::create!(WorkItemLink {
                from_item_id: row.from,
                to_item_id: row.to,
                kind: row.kind.key()
            })
            .await?;
        }
    }
    for (title, entries) in CHECKLISTS {
        let item = demo_item(title).await?;
        let present = ChecklistEntry::query()
            .filter(ChecklistEntry::artifact_prefix.eq("WI"))
            .filter(ChecklistEntry::artifact_number.eq(item.id))
            .count()
            .await?;
        if present == 0 {
            for (position, (text, done)) in (0_i32..).zip(entries.iter()) {
                laravel::model::create!(ChecklistEntry {
                    artifact_prefix: "WI",
                    artifact_number: item.id,
                    position: position,
                    text: *text,
                    done: *done
                })
                .await?;
            }
        }
    }
    Ok(())
}

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["gitlab-sync", "files"],
        description: "A file attached to a demo work item, links between demo work items, a checklist and a measure",
        seed: seed_work_items,
    }
}

fn seed_work_items(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        for (title, name) in ATTACHED {
            let item = demo_item(title).await?;
            let space = super::team_space(&item)
                .await?
                .ok_or_else(|| laravel::abort_with(500, format!("the team of `{title}` has no demo space")))?;
            let file = SpaceFile::query()
                .filter(SpaceFile::space_id.eq(space.id))
                .filter(SpaceFile::name.eq(name))
                .first()
                .await?
                .ok_or_else(|| laravel::abort_with(500, format!("demo file `{name}` is missing")))?;
            let attached = WorkItemFile::query()
                .filter(WorkItemFile::space_file_id.eq(file.id))
                .count()
                .await?;
            if attached == 0 {
                laravel::model::create!(WorkItemFile {
                    work_item_id: item.id,
                    space_file_id: file.id
                })
                .await?;
            }
        }
        seed_links_and_checklists().await?;
        seed_measure().await
    })
}
