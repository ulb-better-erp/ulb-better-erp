use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::models::User;
use crate::registry::search::{MAX_QUERY_CHARS, search};

#[laravel::query]
pub struct SearchQuery {
    q: Option<String>,
}

/// The search page of the top bar: the records whose title contains the
/// term, grouped like the command palette's items (#285, G4).
pub async fn index(
    Authenticated(user): Authenticated<User>,
    Query(input): Query<SearchQuery>,
) -> laravel::Result<Page> {
    let query: String = input.q.unwrap_or_default().chars().take(MAX_QUERY_CHARS).collect();
    let groups = search(&user, &query).await?;
    Ok(inertia::render("Search", props! { query => query, groups => groups }))
}
