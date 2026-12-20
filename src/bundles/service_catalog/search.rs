//! Services in the command palette and on the search page (#285): by name
//! (the hit's title), every service the searcher may read (what the
//! register `/services` lists to them).

use super::{KEY, register};
use crate::models::User;
use crate::registry::search::{Access, Hit, HitsFuture, SearchSource, matches};
use crate::spaces::Space;

fn find<'a>(user: &'a User, term: &'a str, _seen: &'a [Space]) -> HitsFuture<'a> {
    Box::pin(async move {
        Ok(register(user.id)
            .await?
            .into_iter()
            .filter(|service| matches(&service.name, term))
            .map(|service| Hit {
                href: format!("/services/{}", service.id),
                title: service.name,
                space: None,
                // The register admitted it by its visibility; services lie in no space.
                access: Access::Own,
                class: None,
            })
            .collect())
    })
}

inventory::submit! { SearchSource { bundle: KEY, group: "Servicekatalog", find } }
