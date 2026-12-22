//! Work items in the command palette and on the search page (#285): by
//! title, items of teams whose space the caller sees (in the query, so
//! hidden items never take the places of visible ones), then the check of
//! the page `/work-items/{item_id}` (`visible_item`: a unit hidden by its
//! flag stays hidden); newest first. An item of a team without a space is
//! not found: its space decides the bundle's switch.

use super::KEY;
use crate::bundles::gitlab_sync::items::visible_item;
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::models::User;
use crate::registry::search::{Access, CANDIDATES, HITS_PER_SOURCE, Hit, HitsFuture, SearchSource};
use crate::spaces::Space;

fn find<'a>(user: &'a User, term: &'a str, seen: &'a [Space]) -> HitsFuture<'a> {
    Box::pin(async move {
        let teams: Vec<u64> = seen.iter().map(|space| space.team_id).collect();
        let candidates = WorkItem::query()
            .filter(WorkItem::title.contains(term) & WorkItem::org_unit_id.is_in(&teams))
            .order_by(WorkItem::id.desc())
            .limit(CANDIDATES)
            .get()
            .await?;
        let mut hits = Vec::new();
        for item in candidates {
            // Enough to rank from; each check costs queries.
            if hits.len() >= 2 * HITS_PER_SOURCE {
                break;
            }
            let Some(space) = seen.iter().find(|space| space.team_id == item.org_unit_id) else {
                continue;
            };
            if visible_item(user, item.id).await.is_ok() {
                hits.push(Hit {
                    href: format!("/work-items/{}", item.id),
                    title: item.title,
                    space: Some(space.id),
                    access: Access::Space,
                    class: None,
                });
            }
        }
        Ok(hits)
    })
}

inventory::submit! { SearchSource { bundle: KEY, group: "Arbeitspakete", find } }
