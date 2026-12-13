//! Demo set `work-items`: the file "Metadaten-Vorlage.json" of the demo
//! set `files` (origin work-item) attached to the demo work item "Viewer
//! für Handschriften" of the same team, so its full page shows a file.

use super::{KEY, WorkItemFile};
use crate::bundles::files::SpaceFile;
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// Work item title, then the name of the file of its team's space.
const ATTACHED: [(&str, &str); 1] = [("Viewer für Handschriften", "Metadaten-Vorlage.json")];

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["gitlab-sync", "files"],
        description: "A file attached to a demo work item",
        seed: seed_work_items,
    }
}

fn seed_work_items(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        for (title, name) in ATTACHED {
            let item = WorkItem::first_where(WorkItem::title.eq(title))
                .await?
                .ok_or_else(|| laravel::abort_with(500, format!("demo work item `{title}` is missing")))?;
            let space = super::team_space(&item)
                .await?
                .ok_or_else(|| laravel::abort_with(500, format!("the team of `{title}` has no demo space")))?;
            let file = SpaceFile::first_where(SpaceFile::space_id.eq(space.id) & SpaceFile::name.eq(name))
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
        Ok(())
    })
}
