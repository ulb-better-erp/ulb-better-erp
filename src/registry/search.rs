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

use std::collections::BTreeSet;
use std::future::Future;
use std::pin::Pin;

use serde::Serialize;
use serde_json::{Value, json};
use ulb_core::registry::{self as rules, CORE};

use super::{Call, Command, CommandFuture, Method, ShowsNoPersons, all_switches, depends_on, to_json};
use crate::models::User;
use crate::outbox::connections::answers::{Asked, CorrectedFuture, ServiceList};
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
    /// Its confidentiality class as it counts, for a classed artefact
    /// (CLS-02.14); `None` for other records.
    pub class: Option<&'static str>,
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
            .map(|hit| json!({ "title": hit.title, "href": hit.href, "class": hit.class }))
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

/// Over MCP the catalog's hits name services (#835): a hit whose service
/// the door may not carry is left out, and a group left empty with it, so
/// the answer does not tell that a held service matched.
fn catalog_hits(answer: &mut Value) -> Option<&mut Vec<Value>> {
    answer
        .as_array_mut()?
        .iter_mut()
        .find(|group| group["group"] == CATALOG_GROUP)?
        .get_mut("hits")?
        .as_array_mut()
}

/// The group heading of the catalog's source (`software_catalog::search`).
pub const CATALOG_GROUP: &str = "Software-Katalog";

/// The catalog service a hit opens: its page `/catalog/{kind}/{namespace}/
/// {name}` (each part encoded) names the entity reference; a hit whose
/// page cannot be read names `None` and is left out.
fn catalog_service(hit: &Value) -> Option<Vec<String>> {
    let href = hit.get("href").and_then(Value::as_str).unwrap_or_default();
    let mut parts = href.strip_prefix("/catalog/").unwrap_or_default().split('/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(kind), Some(namespace), Some(name), None) => {
            Some(vec![format!("{}:{}/{}", decode(kind), decode(namespace), decode(name))])
        }
        _ => None,
    }
}

/// A part of a path decoded as `decodeURIComponent` does.
fn decode(part: &str) -> String {
    let bytes = part.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                at += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// `answer` without the groups that have no hit.
fn without_empty_groups(mut answer: Value, _asked: Asked, _held: BTreeSet<String>) -> CorrectedFuture {
    if let Some(groups) = answer.as_array_mut() {
        groups.retain(|group| group["hits"].as_array().is_none_or(|hits| !hits.is_empty()));
    }
    Box::pin(async move { Ok(answer) })
}

inventory::submit! {
    ServiceList { command: "search.index", group: ulb_bundle_software_catalog::meta::Governs::Data, entries: catalog_hits, services: catalog_service, after: without_empty_groups }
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
                class: None,
            })
            .collect())
    })
}

inventory::submit! { SearchSource { bundle: CORE, group: "Räume", find: spaces } }

#[cfg(test)]
mod tests {
    use super::*;

    /// The service of a catalog hit is read from its page, parts decoded;
    /// a path of another shape names none.
    #[test]
    fn a_catalog_hit_names_the_service_of_its_page() {
        let hit = |href: &str| json!({ "title": "t", "href": href });
        assert_eq!(
            catalog_service(&hit("/catalog/system/default/opac")),
            Some(vec!["system:default/opac".to_owned()])
        );
        assert_eq!(
            catalog_service(&hit("/catalog/component/default/a%40b%2Fc%C3%BC")),
            Some(vec!["component:default/a@b/cü".to_owned()])
        );
        for href in ["/catalog/system/default", "/catalog/a/b/c/d", "/tickets/7", ""] {
            assert_eq!(catalog_service(&hit(href)), None, "{href}");
        }
        assert_eq!(catalog_service(&json!({})), None);
    }

    /// `decodeURIComponent`: a lone or malformed `%` stays as written.
    #[test]
    fn parts_are_decoded_like_the_client() {
        assert_eq!(decode("opac"), "opac");
        assert_eq!(decode("a%20b"), "a b");
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%zz%4"), "%zz%4");
    }

    /// The hits of the catalog group are the entries; other groups and
    /// answers of another shape have none.
    #[test]
    fn the_catalog_group_holds_the_entries() {
        let mut answer = json!([
            { "group": "Räume", "hits": [{ "title": "a", "href": "/spaces/1" }] },
            { "group": CATALOG_GROUP, "hits": [{ "title": "b", "href": "/catalog/system/default/b" }] },
        ]);
        assert_eq!(catalog_hits(&mut answer).map(|hits| hits.len()), Some(1));
        let mut other = json!([{ "group": "Räume", "hits": [] }]);
        assert!(catalog_hits(&mut other).is_none());
        let mut no_hits = json!([{ "group": CATALOG_GROUP }]);
        assert!(catalog_hits(&mut no_hits).is_none());
        assert!(catalog_hits(&mut json!({})).is_none());
    }

    /// A group without a hit goes (it would tell that a held service
    /// matched); a group without a list of hits stays as it is.
    #[tokio::test]
    async fn a_group_left_without_hits_is_dropped() {
        let answer = json!([
            { "group": "A", "hits": [] },
            { "group": "B", "hits": [{ "title": "b", "href": "/b" }] },
            { "group": "C" },
        ]);
        let kept = without_empty_groups(answer, Asked::default(), BTreeSet::new())
            .await
            .expect("answer");
        assert_eq!(
            kept,
            json!([{ "group": "B", "hits": [{ "title": "b", "href": "/b" }] }, { "group": "C" }])
        );
        let object = json!({ "other": 1 });
        assert_eq!(
            without_empty_groups(object.clone(), Asked::default(), BTreeSet::new())
                .await
                .expect("answer"),
            object
        );
    }
}
