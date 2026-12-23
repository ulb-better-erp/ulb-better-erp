//! Requirements in the command palette and on the search page (#285): by
//! title, requirements of spaces the caller sees (in the query, so hidden
//! ones never take the places of visible ones), newest change first; the
//! page `/requirements/{id}` admits exactly these.

use super::{KEY, Requirement};
use crate::models::User;
use crate::registry::search::{Access, CANDIDATES, Hit, HitsFuture, SearchSource};
use crate::spaces::Space;

fn find<'a>(user: &'a User, term: &'a str, seen: &'a [Space]) -> HitsFuture<'a> {
    Box::pin(async move {
        let spaces: Vec<u64> = seen.iter().map(|space| space.id).collect();
        let candidates = Requirement::query()
            .filter(Requirement::title.contains(term) & Requirement::space_id.is_in(&spaces))
            .order_by(Requirement::updated_at.desc())
            .limit(CANDIDATES)
            .get()
            .await?;
        let candidates = crate::v4_flags::retain_visible(user.id, super::PREFIX, candidates, |row| row.id).await?;
        let classes = crate::references::classes::classes_of(
            super::PREFIX,
            &candidates.iter().map(|row| row.id).collect::<Vec<_>>(),
        )
        .await?;
        Ok(candidates
            .into_iter()
            .map(|requirement| Hit {
                class: classes.get(&requirement.id).map(|class| class.label()),
                href: format!("/requirements/{}", requirement.id),
                title: requirement.title,
                space: Some(requirement.space_id),
                access: Access::Space,
            })
            .collect())
    })
}

inventory::submit! { SearchSource { bundle: KEY, group: "Anforderungen", find } }
