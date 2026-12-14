//! Work items in the command palette and on the search page (#285): by
//! title, only those the caller may open (`visible_item`, the check of the
//! page `/work-items/{item_id}`).

use super::KEY;
use crate::bundles::gitlab_sync::items::visible_item;
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::models::User;
use crate::registry::search::{CANDIDATES, Hit, HitsFuture, SearchSource};

fn find<'a>(user: &'a User, term: &'a str) -> HitsFuture<'a> {
    Box::pin(async move {
        let candidates = WorkItem::query()
            .filter(WorkItem::title.contains(term))
            .order_by(WorkItem::id)
            .limit(CANDIDATES)
            .get()
            .await?;
        let mut hits = Vec::new();
        for item in candidates {
            if visible_item(user, item.id).await.is_err() {
                continue;
            }
            let space = super::team_space(&item).await?.map(|space| space.id);
            hits.push(Hit {
                href: format!("/work-items/{}", item.id),
                title: item.title,
                space,
            });
        }
        Ok(hits)
    })
}

inventory::submit! { SearchSource { bundle: KEY, group: "Arbeitspakete", find } }
