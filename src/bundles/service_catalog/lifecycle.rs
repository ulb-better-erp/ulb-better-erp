//! The lifecycle frame on the service page (SLC-01,
//! `okf/requirements/slc/SLC-01.md`); the rules are
//! `ulb_bundle_service_catalog::lifecycle`, the hook is
//! [`crate::registry::lifecycle`].
//!
//! * **Gate:** the catalog tells the platform whether a viewer reads a
//!   service and where it stands; every practice asks through
//!   [`crate::registry::lifecycle::admit`] before it writes.
//! * **Retirement:** the catalog's own practice. It keeps no table: it
//!   reads the retirement of the service, and counts an announced end as
//!   one open matter. Announcing and retiring are SLC-08.
//! * **Practices:** the eight practices of a service for its page, each
//!   with its `FitSM` process, whether the phase offers it, and the count of
//!   a practice that is built and on.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::json;
use ulb_bundle_service_catalog::lifecycle::{Access, Practice, offer};
use ulb_bundle_service_catalog::parties::Segment;
use ulb_bundle_service_catalog::phase::Retirement;
use ulb_core::registry as rules;

use super::{KEY, find, phase_of, retirement_of};
use crate::registry::lifecycle::{self as hook, Count, LifecyclePractice, ServiceGate, Standing};
use crate::registry::{Command, CommandSpace, DeclarationCheck, Method, ShowsNoPersons, SpaceOf, to_json};

/// Where service `id` stands for `viewer`: the sight of [`find`], so the
/// gate and the catalog agree on who reads a service.
async fn standing(viewer: u64, id: u64) -> laravel::Result<Option<Standing>> {
    let row = match find(viewer, id).await {
        Ok(row) => row,
        Err(error) if error.status().as_u16() == 404 => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(Standing {
        phase: phase_of(&row)?,
        retirement: retirement_of(&row),
    }))
}

inventory::submit! {
    ServiceGate { bundle: KEY, standing: |viewer, id| Box::pin(standing(viewer, id)) }
}

inventory::submit! { DeclarationCheck { bundle: KEY, problems: hook::problems } }

/// An announced end is one open matter of the service; only services the
/// viewer reads are counted.
async fn retirement_count(viewer: u64, services: Vec<u64>) -> laravel::Result<BTreeMap<u64, Count>> {
    let mut out = BTreeMap::new();
    for id in services {
        if let Some(standing) = standing(viewer, id).await? {
            let open = u64::from(standing.retirement == Some(Retirement::Announced));
            out.insert(id, Count { open, next_date: None });
        }
    }
    Ok(out)
}

inventory::submit! {
    LifecyclePractice {
        bundle: KEY,
        key: "retirement",
        records: None,
        count: |viewer, services| Box::pin(retirement_count(viewer, services)),
    }
}

/// One practice as the service page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PracticeView {
    pub key: &'static str,
    pub label: &'static str,
    /// Its `FitSM` process with abbreviation (SLC-01.21).
    pub fitsm: &'static str,
    /// What the phase offers (SLC-01.13 to SLC-01.15).
    pub access: Access,
    /// Its count for this service; `None` while it is not built or off.
    pub count: Option<Count>,
}

/// The practices of a service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Practices {
    /// The engineering phase, 1 to 5, with its name (SLC-01.1).
    pub phase: u8,
    pub phase_label: &'static str,
    /// The phase group of the handbook (SLC-09.13).
    pub segment_label: &'static str,
    /// The status of the data set (element 1.13).
    pub status: &'static str,
    /// `announced` or `retired`; none while the end is not in sight.
    pub retirement: Option<Retirement>,
    pub practices: Vec<PracticeView>,
}

/// The registered practices whose bundle is on, by key: the first that is
/// on answers for its key.
async fn active() -> laravel::Result<BTreeMap<&'static str, &'static LifecyclePractice>> {
    let switches = crate::registry::all_switches().await?;
    let mut out = BTreeMap::new();
    for entry in hook::practices() {
        if rules::is_on(entry.bundle, None, &switches, &crate::registry::depends_on) {
            out.entry(entry.key).or_insert(entry);
        }
    }
    Ok(out)
}

/// The eight practices of service `id` for `viewer_id`, who must read it.
///
/// # Errors
///
/// `404`; a database error.
pub async fn practices(viewer_id: u64, id: u64) -> laravel::Result<Practices> {
    let row = find(viewer_id, id).await?;
    let phase = phase_of(&row)?;
    let retirement = retirement_of(&row);
    let active = active().await?;
    let mut practices = Vec::new();
    for practice in Practice::ALL {
        let mut count = None;
        if let Some(entry) = active.get(practice.key()) {
            count = (entry.count)(viewer_id, vec![id]).await?.remove(&id);
        }
        practices.push(PracticeView {
            key: practice.key(),
            label: practice.label(),
            fitsm: practice.fitsm(),
            access: offer(practice, phase, retirement),
            count,
        });
    }
    let status = ulb_bundle_service_catalog::phase::status(phase, retirement)
        .map_err(|error| laravel::abort_with(500, error))?;
    Ok(Practices {
        phase: phase.number(),
        phase_label: phase.label(),
        segment_label: Segment::of(phase).label(),
        status,
        retirement,
        practices,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.practices", method: Method::Get, path: "/api/services/{service}/practices",
        status: 200,
        description: "The eight operating practices of a service (SLC-01): changes, problems, releases, status and \
            maintenance, contracts, reviews, retirement and knowledge, each with its FitSM process, whether the \
            service's phase offers it (not_offered, write, read_only) and its open count where the practice is \
            built. For whoever reads the service.",
        input_schema: || json!({
            "type": "object",
            "properties": { "service": { "type": "integer", "minimum": 1, "description": "The service's number: SV-7 is 7" } },
            "required": ["service"],
            "additionalProperties": false,
        }),
        run: |call| Box::pin(async move { to_json(practices(call.user.id, call.id("service")?).await?) }),
    }
}
inventory::submit! {
    CommandSpace { command: "service_catalog.practices", space: SpaceOf::Object(super::commands::no_space_of_service) }
}
inventory::submit! {
    ShowsNoPersons { command: "service_catalog.practices", reason: "practices and counts, never an account" }
}

/// The keys of the practices the overview counts (SLC-01.18 to .20).
const OVERVIEW: [Practice; 3] = [Practice::Changes, Practice::Problems, Practice::Reviews];

/// One service in the lifecycle overview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OverviewRow {
    #[serde(flatten)]
    pub summary: super::Summary,
    /// The engineering phase, 1 to 5.
    pub phase_number: u8,
    /// Open changes, open problems and the next review, by practice key;
    /// `None` while that practice is not built or off, never 0.
    pub counts: BTreeMap<&'static str, Option<Count>>,
}

/// Every service `viewer_id` may read with phase, retirement status and
/// the counts of the practices that are built (SLC-01.4); each practice is
/// asked once for all services.
///
/// # Errors
///
/// A database error.
pub async fn overview(viewer_id: u64) -> laravel::Result<Vec<OverviewRow>> {
    let services = super::register(viewer_id).await?;
    let ids: Vec<u64> = services.iter().map(|service| service.id).collect();
    let active = active().await?;
    let mut counts: BTreeMap<&'static str, Option<BTreeMap<u64, Count>>> = BTreeMap::new();
    for practice in OVERVIEW {
        let found = match active.get(practice.key()) {
            Some(entry) => Some((entry.count)(viewer_id, ids.clone()).await?),
            None => None,
        };
        counts.insert(practice.key(), found);
    }
    Ok(services
        .into_iter()
        .map(|summary| {
            let id = summary.id;
            OverviewRow {
                phase_number: summary.phase.number(),
                counts: counts
                    .iter()
                    .map(|(key, found)| {
                        (
                            *key,
                            found.as_ref().map(|map| map.get(&id).cloned().unwrap_or_default()),
                        )
                    })
                    .collect(),
                summary,
            }
        })
        .collect())
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.lifecycle", method: Method::Get, path: "/api/service-lifecycle",
        status: 200,
        description: "The lifecycle overview (SLC-01.4): every service the caller may read with its phase, its \
            retirement status, and per built practice its open changes, open problems and next review; a \
            practice not built yet counts null, never 0.",
        input_schema: || json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        run: |call| Box::pin(async move { to_json(overview(call.user.id).await?) }),
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.lifecycle", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "service_catalog.lifecycle", reason: "services, units and counts, never an account" }
}
