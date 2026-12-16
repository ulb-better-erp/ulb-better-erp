//! Links between any two artifacts, shown on both sides. A link has no
//! direction; both ends must be visible to whoever creates, sees or
//! deletes it.

use laravel::db;
use laravel::model::{create, model};
use laravel::time::Timestamp;
use serde::Serialize;
use ulb_core::reference::{self as rules, RefError, RefId};
use ulb_core::{Classified, InformationClass};

use super::{BadgeView, resolve, resolve_one};

/// A stored link; `a` is the smaller ID of the pair.
#[model(table = "reference_links")]
pub struct ReferenceLink {
    pub id: u64,
    pub a_prefix: String,
    pub a_number: u64,
    pub b_prefix: String,
    pub b_number: u64,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A link alone tells only that two IDs belong together; what the viewer
/// sees of either end is decided by its resolver: intranet data [D].
impl Classified for ReferenceLink {
    const CLASS: InformationClass = InformationClass::V2;
}

impl ReferenceLink {
    fn ends(&self) -> Option<(RefId, RefId)> {
        Some((
            RefId::new(&self.a_prefix, self.a_number).ok()?,
            RefId::new(&self.b_prefix, self.b_number).ok()?,
        ))
    }
}

/// One link as seen from one artifact: the badge of the other end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkView {
    /// The badge of the other end.
    pub other: BadgeView,
}

/// Why a link is refused, before it becomes an HTTP answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// An end is malformed, unknown or not visible (same answer for all).
    NotFound,
    /// Both ends are the same artifact.
    SelfLink,
    /// The pair is linked already, in either direction.
    Duplicate,
}

/// Text of [`Refusal::Duplicate`].
pub const DUPLICATE: &str = "the artifacts are linked already";

impl Refusal {
    /// The REST and MCP answer.
    pub fn into_error(self) -> laravel::Error {
        match self {
            Self::NotFound => super::not_found(),
            Self::SelfLink => laravel::abort_with(422, RefError::SelfLink.to_string()),
            Self::Duplicate => laravel::abort_with(422, DUPLICATE),
        }
    }
}

fn parse(text: &str) -> Result<RefId, Refusal> {
    text.parse().map_err(|_: RefError| Refusal::NotFound)
}

/// The links of `id` that `user_id` sees, sorted by the other end's ID.
/// Links whose other end the viewer may not see are left out without a
/// trace, not even a count.
///
/// # Errors
///
/// `Ok(Err(NotFound))` when `id` itself is not visible; a database error.
pub async fn links_of(user_id: u64, id: &str) -> laravel::Result<Result<(BadgeView, Vec<LinkView>), Refusal>> {
    let me = match parse(id) {
        Ok(me) => me,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let Some(badge) = resolve_one(user_id, &me).await? else {
        return Ok(Err(Refusal::NotFound));
    };
    let rows = links_touching(&me).await?;
    let mut others: Vec<RefId> = rows
        .iter()
        .filter_map(ReferenceLink::ends)
        .filter_map(|(a, b)| rules::other_end(&a, &b, &me).cloned())
        .collect();
    others.sort();
    others.dedup();
    let mut links = Vec::with_capacity(others.len());
    for chunk in others.chunks(rules::MAX_RESOLVE) {
        links.extend(
            resolve(user_id, chunk)
                .await?
                .into_iter()
                .map(|other| LinkView { other }),
        );
    }
    Ok(Ok((badge, links)))
}

/// The stored links with `me` at either end, unfiltered by visibility: never
/// answer a caller with it, only through [`links_of`]. Reachable outside the
/// crate only as `app::testing::links_touching`.
///
/// # Errors
///
/// A database error.
pub async fn links_touching(me: &RefId) -> laravel::Result<Vec<ReferenceLink>> {
    let (prefix, number) = (me.prefix(), me.number());
    ReferenceLink::query()
        .filter(
            (ReferenceLink::a_prefix.eq(prefix) & ReferenceLink::a_number.eq(number))
                | (ReferenceLink::b_prefix.eq(prefix) & ReferenceLink::b_number.eq(number)),
        )
        .get()
        .await
}

/// Links `from` and `to` for `user_id`, who must see both.
///
/// # Errors
///
/// `Ok(Err(..))` for a refusal; a database error.
pub async fn link(user_id: u64, from: &str, to: &str) -> laravel::Result<Result<LinkView, Refusal>> {
    let (from, to) = match (parse(from), parse(to)) {
        (Ok(from), Ok(to)) => (from, to),
        _ => return Ok(Err(Refusal::NotFound)),
    };
    if resolve_one(user_id, &from).await?.is_none() {
        return Ok(Err(Refusal::NotFound));
    }
    let Some(other) = resolve_one(user_id, &to).await? else {
        return Ok(Err(Refusal::NotFound));
    };
    let Ok((a, b)) = rules::link_ends(from, to) else {
        return Ok(Err(Refusal::SelfLink));
    };
    let created = create!(ReferenceLink {
        a_prefix: a.prefix(),
        a_number: a.number(),
        b_prefix: b.prefix(),
        b_number: b.number(),
        created_by: Some(user_id),
    })
    .await;
    match created {
        Ok(_) => Ok(Ok(LinkView { other })),
        Err(error) if db::is_unique_violation(&error) => Ok(Err(Refusal::Duplicate)),
        Err(error) => Err(error),
    }
}

/// Links `derived`, just made by `user_id`, to `source`, the artifact it
/// was made from (WI-06: a work item from a ticket). The caller has
/// checked that `user_id` sees `source`; runs in the caller's transaction.
///
/// # Errors
///
/// A database error; `422` if both are the same artifact.
pub async fn link_derived(user_id: u64, derived: &RefId, source: &RefId) -> laravel::Result<()> {
    let (a, b) = rules::link_ends(derived.clone(), source.clone())
        .map_err(|_| laravel::abort_with(422, "an artifact cannot be made from itself"))?;
    create!(ReferenceLink {
        a_prefix: a.prefix(),
        a_number: a.number(),
        b_prefix: b.prefix(),
        b_number: b.number(),
        created_by: Some(user_id),
    })
    .await?;
    Ok(())
}

/// Removes the link between `from` and `to` for `user_id`, who must see
/// both. Removing a link that does not exist is `NotFound`.
///
/// # Errors
///
/// `Ok(Err(..))` for a refusal; a database error.
pub async fn unlink(user_id: u64, from: &str, to: &str) -> laravel::Result<Result<(), Refusal>> {
    let (from, to) = match (parse(from), parse(to)) {
        (Ok(from), Ok(to)) => (from, to),
        _ => return Ok(Err(Refusal::NotFound)),
    };
    if resolve_one(user_id, &from).await?.is_none() || resolve_one(user_id, &to).await?.is_none() {
        return Ok(Err(Refusal::NotFound));
    }
    let Ok((a, b)) = rules::link_ends(from, to) else {
        return Ok(Err(Refusal::NotFound));
    };
    let deleted = ReferenceLink::query()
        .filter(
            ReferenceLink::a_prefix.eq(a.prefix())
                & ReferenceLink::a_number.eq(a.number())
                & ReferenceLink::b_prefix.eq(b.prefix())
                & ReferenceLink::b_number.eq(b.number()),
        )
        .delete()
        .await?;
    Ok(if deleted == 0 { Err(Refusal::NotFound) } else { Ok(()) })
}
