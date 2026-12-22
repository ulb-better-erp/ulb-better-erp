//! Wiki pages in the command palette and on the search page (#285): by
//! title, the pages of the spaces the caller sees (what `visible_page`, the
//! check of `/wiki/spaces/{space_id}?page=`, admits), in the query, so
//! hidden pages never take the places of visible ones; newest first.

use super::{KEY, WikiPage};
use crate::models::User;
use crate::registry::search::{Access, CANDIDATES, Hit, HitsFuture, SearchSource};
use crate::spaces::Space;

fn find<'a>(_user: &'a User, term: &'a str, seen: &'a [Space]) -> HitsFuture<'a> {
    Box::pin(async move {
        let spaces: Vec<u64> = seen.iter().map(|space| space.id).collect();
        let candidates = WikiPage::query()
            .filter(WikiPage::title.contains(term) & WikiPage::space_id.is_in(&spaces))
            .order_by(WikiPage::id.desc())
            .limit(CANDIDATES)
            .get()
            .await?;
        let classes = crate::references::classes::classes_of(
            super::PREFIX,
            &candidates.iter().map(|page| page.id).collect::<Vec<_>>(),
        )
        .await?;
        Ok(candidates
            .into_iter()
            .map(|page| Hit {
                class: classes.get(&page.id).map(|class| class.label()),
                href: format!("/wiki/spaces/{}?page={}", page.space_id, page.id),
                title: page.title,
                space: Some(page.space_id),
                access: Access::Space,
            })
            .collect())
    })
}

inventory::submit! { SearchSource { bundle: KEY, group: "Wiki-Seiten", find } }
