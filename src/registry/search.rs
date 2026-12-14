//! Search over records for the command palette and the search page (#285,
//! G4 of `okf/requirements/conflicts.md`, `okf/design/components/command-palette.md`).
//!
//! Each bundle registers a [`SearchSource`] for its records next to its
//! pages, or declares [`NotSearchable`] with the reason; `tests/search.rs`
//! fails a bundle that does neither. The core reads the spaces the caller
//! sees once and hands them to every source, which narrows its candidates
//! to them in SQL (before the limit, so hidden rows never crowd out visible
//! ones) and keeps only what the record's own read check admits. The core
//! then drops every hit in a space where the bundle is switched off, and
//! every [`Access::Space`] hit in a space the caller does not see, so a
//! source that forgets its check still leaks nothing of a hidden space; it
//! ranks and cuts only after that. The test
//! `every_hit_opens_for_whoever_found_it` opens every hit as the account
//! that searched, over the demo data, and expects the page.

use std::future::Future;
use std::pin::Pin;

use serde::Serialize;
use serde_json::{Value, json};
use ulb_core::registry::{self as rules, CORE};

use super::{Call, Command, CommandFuture, Method, ShowsNoPersons, all_switches, depends_on, to_json};
use crate::models::User;
use crate::spaces::{Space, visible_spaces};

/// Longest search term kept; matches the inputs' `maxLength`.
pub const MAX_QUERY_CHARS: usize = 200;
/// Shorter terms find nothing: one letter matches almost every record.
pub const MIN_QUERY_CHARS: usize = 2;
/// Hits shown per source.
pub const HITS_PER_SOURCE: usize = 8;
/// Rows a source reads by title before its read check; enough that hidden
/// records among the first ones do not hide visible ones behind them.
pub const CANDIDATES: u64 = 64;

/// Why the caller may open a hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Seeing its space: the core drops it unless the caller sees the space.
    Space,
    /// The record itself, whatever the space (the requester of a ticket):
    /// the source's read check admitted it; the core checks only the switch.
    Own,
}

/// One record found: its title, its page and the space it lies in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// What the record's page shows as its title.
    pub title: String,
    /// The record's page, a path of this application such as `/tickets/7`.
    pub href: String,
    /// The space of the record; `None` for records outside spaces (catalog).
    pub space: Option<u64>,
    /// Why the caller may open it.
    pub access: Access,
}

/// What a source returns.
pub type HitsFuture<'a> = Pin<Box<dyn Future<Output = laravel::Result<Vec<Hit>>> + Send + 'a>>;

/// A bundle's records in the palette and on the search page.
#[derive(Debug)]
pub struct SearchSource {
    /// Bundle key, or `"core"`; the source runs only while the bundle is on.
    pub bundle: &'static str,
    /// The group heading in German, plural, such as `Anfragen`.
    pub group: &'static str,
    /// Records whose title contains the term (case ignored) that `user` may
    /// open, given the spaces `user` sees; at most [`CANDIDATES`] read.
    pub find: for<'a> fn(&'a User, &'a str, &'a [Space]) -> HitsFuture<'a>,
}

inventory::collect!(SearchSource);

/// A bundle without records to search, with the reason (or the issue that
/// adds its source).
#[derive(Debug)]
pub struct NotSearchable {
    /// Bundle key.
    pub bundle: &'static str,
    /// Why nothing of it is found.
    pub reason: &'static str,
}

inventory::collect!(NotSearchable);

/// Every registered source, by group.
#[must_use]
pub fn sources() -> Vec<&'static SearchSource> {
    let mut all: Vec<&'static SearchSource> = inventory::iter::<SearchSource>.into_iter().collect();
    all.sort_by_key(|source| source.group);
    all
}

/// Every [`NotSearchable`] declaration.
#[must_use]
pub fn not_searchable() -> Vec<&'static NotSearchable> {
    inventory::iter::<NotSearchable>.into_iter().collect()
}

/// The term as searched: trimmed, cut to [`MAX_QUERY_CHARS`]; `None` when
/// shorter than [`MIN_QUERY_CHARS`].
#[must_use]
pub fn term(query: &str) -> Option<String> {
    let term: String = query.trim().chars().take(MAX_QUERY_CHARS).collect();
    (term.chars().count() >= MIN_QUERY_CHARS).then_some(term)
}

/// Whether `title` contains `term`, case ignored; for sources that filter
/// in memory.
#[must_use]
pub fn matches(title: &str, term: &str) -> bool {
    title.to_lowercase().contains(&term.to_lowercase())
}

/// The hits `allowed` admits, best first, at most [`HITS_PER_SOURCE`]:
/// filtered before the cut, so hidden hits never take the places of
/// visible ones.
#[must_use]
pub fn kept(mut hits: Vec<Hit>, allowed: impl Fn(&Hit) -> bool, term: &str) -> Vec<Hit> {
    hits.retain(|hit| allowed(hit));
    ranked(hits, term)
}

/// `hits` best first (titles that start with the term before the others,
/// then by title), at most [`HITS_PER_SOURCE`].
#[must_use]
pub fn ranked(mut hits: Vec<Hit>, term: &str) -> Vec<Hit> {
    let term = term.to_lowercase();
    hits.sort_by_cached_key(|hit| {
        let title = hit.title.to_lowercase();
        (!title.starts_with(&term), title, hit.href.clone())
    });
    hits.dedup_by(|a, b| a.href == b.href);
    hits.truncate(HITS_PER_SOURCE);
    hits
}

/// The hits of one source.
#[derive(Debug, Serialize)]
pub struct Group {
    /// The source's heading.
    pub group: &'static str,
    /// Its hits, best first.
    pub hits: Vec<Value>,
}

/// What `user` finds for `query`: one group per source that found
/// something, in the order of [`sources`].
///
/// # Errors
///
/// A database error.
pub async fn search(user: &User, query: &str) -> laravel::Result<Vec<Group>> {
    let Some(term) = term(query) else {
        return Ok(Vec::new());
    };
    let switches = all_switches().await?;
    let spaces = visible_spaces(user.id).await?;
    let seen: Vec<u64> = spaces.iter().map(|space| space.id).collect();
    let mut groups = Vec::new();
    for source in sources() {
        if !rules::is_on(source.bundle, None, &switches, &depends_on) {
            continue;
        }
        let allowed = |hit: &Hit| {
            hit.space.is_none_or(|space| {
                (hit.access == Access::Own || seen.contains(&space))
                    && rules::is_on(source.bundle, Some(space), &switches, &depends_on)
            })
        };
        let hits: Vec<Value> = kept((source.find)(user, &term, &spaces).await?, allowed, &term)
            .into_iter()
            .map(|hit| json!({ "title": hit.title, "href": hit.href }))
            .collect();
        if !hits.is_empty() {
            groups.push(Group {
                group: source.group,
                hits,
            });
        }
    }
    Ok(groups)
}

fn search_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "q": { "type": "string", "maxLength": MAX_QUERY_CHARS, "description": "Text the titles contain; case is ignored, fewer than 2 characters find nothing" },
        },
        "additionalProperties": false,
    })
}

#[derive(serde::Deserialize)]
struct SearchInput {
    #[serde(default)]
    q: String,
}

fn index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let SearchInput { q } = call.input()?;
        to_json(search(&call.user, &q).await?)
    })
}

inventory::submit! {
    Command {
        bundle: CORE, name: "search.index", method: Method::Get, path: "/api/search", status: 200,
        description: "Finds records whose title contains `q` (spaces, work items, tickets, wiki pages, catalog entities), \
            only those the caller may open, grouped by kind, at most 8 per kind, each with its page.",
        input_schema: search_schema, run: index,
    }
}

inventory::submit! {
    ShowsNoPersons {
        command: "search.index",
        reason: "titles and links of records the caller may open; no person fields",
    }
}

/// Spaces by name: the core's own source.
fn spaces<'a>(_user: &'a User, term: &'a str, seen: &'a [Space]) -> HitsFuture<'a> {
    Box::pin(async move {
        Ok(seen
            .iter()
            .filter(|space| matches(&space.name, term))
            .map(|space| Hit {
                href: format!("/spaces/{}", space.id),
                title: space.name.clone(),
                space: Some(space.id),
                access: Access::Space,
            })
            .collect())
    })
}

inventory::submit! { SearchSource { bundle: CORE, group: "Räume", find: spaces } }
