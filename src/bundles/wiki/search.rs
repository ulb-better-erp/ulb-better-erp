//! Wiki pages in the command palette and on the search page (#285): by
//! title, only pages of spaces the caller sees (`visible_page`, the check
//! of the wiki page `/wiki/spaces/{space_id}?page=`).

use super::{KEY, WikiPage, visible_page};
use crate::models::User;
use crate::registry::search::{CANDIDATES, Hit, HitsFuture, SearchSource};

fn find<'a>(user: &'a User, term: &'a str) -> HitsFuture<'a> {
    Box::pin(async move {
        let candidates = WikiPage::query()
            .filter(WikiPage::title.contains(term))
            .order_by(WikiPage::id)
            .limit(CANDIDATES)
            .get()
            .await?;
        let mut hits = Vec::new();
        for page in candidates {
            if visible_page(user.id, page.space_id, page.id).await.is_ok() {
                hits.push(Hit {
                    href: format!("/wiki/spaces/{}?page={}", page.space_id, page.id),
                    title: page.title,
                    space: Some(page.space_id),
                });
            }
        }
        Ok(hits)
    })
}

inventory::submit! { SearchSource { bundle: KEY, group: "Wiki-Seiten", find } }
