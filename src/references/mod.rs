//! References and badges (#11, WI-03, UX-05;
//! `okf/architecture/references.md`).
//!
//! An artifact type registers itself with [`ArtifactType`] and
//! `inventory::submit!` in its own file: a prefix, a class and a resolver.
//! The resolver answers only for artifacts the viewer may see; an ID that
//! does not exist and an ID the viewer may not see give the same answer,
//! so a badge never tells that something hidden exists. The pure rules
//! (ID syntax, text scan, type checks, link order) are in
//! `ulb_core::reference`.

pub mod classes;
mod commands;
pub(crate) mod links;
pub mod lowering;
mod org_units;
pub mod personal_data;
mod views;

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use serde::Serialize;
use ulb_core::InformationClass;
use ulb_core::reference::{self as rules, RefId, TypeSpec};
use ulb_core::registry as registry_rules;

use crate::zones::ZONE;

pub use links::{LinkView, ReferenceLink, link, link_derived, links_of, unlink};

/// What a resolver returns per artifact.
pub type ResolveFuture = Pin<Box<dyn Future<Output = laravel::Result<Vec<(u64, Badge)>>> + Send>>;

/// An artifact type: its ID prefix and how to resolve its badges.
#[derive(Debug)]
pub struct ArtifactType {
    /// Prefix of its IDs, such as `WI`.
    pub prefix: &'static str,
    /// Bundle key, or `"core"`.
    pub bundle: &'static str,
    /// German name of the type, shown in the short info.
    pub label: &'static str,
    /// The highest class an artifact of this type can have.
    pub class: InformationClass,
    /// Resolves the numbers for the viewer (`user_id`). It returns only the
    /// artifacts the viewer may see, in any order; a missing number is not
    /// found or not visible, and the caller cannot tell which.
    pub resolve: fn(Lookup) -> ResolveFuture,
}

inventory::collect!(ArtifactType);

/// One resolver call: who looks, at which numbers of the type.
#[derive(Debug, Clone)]
pub struct Lookup {
    /// The viewer's account.
    pub user_id: u64,
    /// Distinct numbers, at most `ulb_core::reference::MAX_RESOLVE`.
    pub numbers: Vec<u64>,
}

/// The short info of one artifact, as its resolver gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    /// Title, such as the name of a unit.
    pub title: String,
    /// One or two lines of short info; IDs in it render as badges too.
    pub summary: String,
    /// Path of the full page ("groß öffnen").
    pub url: String,
    /// The artifact's own class.
    pub class: InformationClass,
    /// The artifact's space, `None` when it belongs to none. A badge of a
    /// space where its bundle is switched off is dropped here, so no
    /// resolver has to filter space switches itself (#265, G7).
    pub space: Option<u64>,
}

/// A badge as the client gets it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BadgeView {
    /// The ID, such as `ORG-3`.
    pub id: String,
    /// German name of the type.
    pub kind: &'static str,
    /// Title.
    pub title: String,
    /// Short info.
    pub summary: String,
    /// Path of the full page.
    pub url: String,
    /// Information class, `V1` or `V2` in zone N.
    pub class: &'static str,
    /// The artifact's space, `None` when it belongs to none: the chat
    /// column of its page shows the artifact's thread there (#31, CHT-04).
    /// Server-side only: the client's badge has no use for it.
    #[serde(skip_serializing)]
    pub space: Option<u64>,
}

/// Every registered artifact type, sorted by prefix.
#[must_use]
pub fn types() -> Vec<&'static ArtifactType> {
    let mut all: Vec<&'static ArtifactType> = inventory::iter::<ArtifactType>.into_iter().collect();
    all.sort_by_key(|kind| kind.prefix);
    all
}

/// The type registered under `prefix`.
#[must_use]
pub fn type_of(prefix: &str) -> Option<&'static ArtifactType> {
    inventory::iter::<ArtifactType>
        .into_iter()
        .find(|kind| kind.prefix == prefix)
}

/// Problems of the registered types for this build's zone, one per entry;
/// part of the start check (`registry::check`).
#[must_use]
pub fn problems(bundles: &[&str]) -> Vec<String> {
    let specs: Vec<TypeSpec> = types()
        .into_iter()
        .map(|kind| TypeSpec {
            prefix: kind.prefix.to_owned(),
            bundle: kind.bundle.to_owned(),
            class: kind.class,
        })
        .collect();
    rules::check_types(&specs, ZONE, bundles)
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// Resolves `ids` for `user_id`: one resolver call per type, only types of
/// switched-on bundles, only badges of spaces where the bundle is on, only
/// badges the zone and the type admit. The
/// answer holds the visible IDs in the order of `ids`.
///
/// # Errors
///
/// A database error of a resolver.
pub async fn resolve(user_id: u64, ids: &[RefId]) -> laravel::Result<Vec<BadgeView>> {
    let mut by_prefix: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for id in ids {
        let numbers = by_prefix.entry(id.prefix()).or_default();
        if !numbers.contains(&id.number()) {
            numbers.push(id.number());
        }
    }
    let mut found: BTreeMap<RefId, BadgeView> = BTreeMap::new();
    let switches = crate::registry::all_switches().await?;
    for (prefix, numbers) in by_prefix {
        let Some(kind) = type_of(prefix) else { continue };
        if !bundle_is_on(kind.bundle, None, &switches) {
            continue;
        }
        // A flag "möglicherweise V4" hides the artifact before its resolver runs (#116).
        let hidden = crate::v4_flags::hidden(user_id, prefix, &numbers).await?;
        let numbers: Vec<u64> = numbers.into_iter().filter(|number| !hidden.contains(number)).collect();
        if numbers.is_empty() {
            continue;
        }
        for (number, badge) in (kind.resolve)(Lookup {
            user_id,
            numbers: numbers.clone(),
        })
        .await?
        {
            if !numbers.contains(&number)
                || !rules::may_show(ZONE, kind.class, badge.class)
                || (badge.space.is_some() && !bundle_is_on(kind.bundle, badge.space, &switches))
            {
                continue;
            }
            let Ok(id) = RefId::new(prefix, number) else { continue };
            found.insert(
                id.clone(),
                BadgeView {
                    id: id.to_string(),
                    kind: kind.label,
                    title: badge.title,
                    summary: badge.summary,
                    url: badge.url,
                    class: badge.class.label(),
                    space: badge.space,
                },
            );
        }
    }
    let mut ordered = Vec::with_capacity(found.len());
    for id in ids {
        if let Some(badge) = found.remove(id) {
            ordered.push(badge);
        }
    }
    Ok(ordered)
}

/// The badge of one ID, or `None` when it does not exist or the viewer
/// may not see it.
///
/// # Errors
///
/// A database error of the resolver.
pub async fn resolve_one(user_id: u64, id: &RefId) -> laravel::Result<Option<BadgeView>> {
    Ok(resolve(user_id, std::slice::from_ref(id)).await?.pop())
}

/// Switch of a bundle for the instance (`space` `None`) or a space,
/// dependencies included; the core is always on.
fn bundle_is_on(bundle: &str, space: Option<u64>, switches: &[registry_rules::Switch]) -> bool {
    bundle == registry_rules::CORE || registry_rules::is_on(bundle, space, switches, &crate::registry::depends_on)
}

/// The answer for an ID that is malformed, unknown or hidden: the same
/// `404` text for all three, so the answer reveals nothing.
pub fn not_found() -> laravel::Error {
    laravel::abort_with(404, NOT_FOUND)
}

/// Text of [`not_found`]; tests compare against it.
pub const NOT_FOUND: &str = "no visible artifact with this ID";
