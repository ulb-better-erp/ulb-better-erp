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
use ulb_bundle_service_catalog::phase::Retirement;
use ulb_core::registry as rules;

use super::{KEY, PREFIX, Service, find, phase_of, readable, retirement_of};
use crate::org::{load_tree, units_of};
use crate::registry::lifecycle::{self as hook, Count, LifecyclePractice, ServiceGate, Standing};
use crate::registry::{Command, CommandSpace, DeclarationCheck, Method, ShowsNoPersons, SpaceOf, to_json};

async fn standing(viewer: u64, id: u64) -> laravel::Result<Option<Standing>> {
    let Some(row) = Service::find(id).await? else {
        return Ok(None);
    };
    let tree = load_tree().await?;
    let units = units_of(viewer).await?;
    if !readable(&tree, &units, &row) || crate::org::hidden_by_flag(viewer).await?.contains(&row.owner_unit_id) {
        return Ok(None);
    }
    if crate::v4_flags::retain_visible(viewer, PREFIX, vec![row.id], |id| *id)
        .await?
        .is_empty()
    {
        return Ok(None);
    }
    Ok(Some(Standing {
        phase: phase_of(&row)?,
        retirement: retirement_of(&row),
    }))
}

inventory::submit! {
    ServiceGate { bundle: KEY, standing: |viewer, id| Box::pin(standing(viewer, id)) }
}

inventory::submit! { DeclarationCheck { bundle: KEY, problems: hook::problems } }

/// An announced end is one open matter of the service.
async fn retirement_count(services: Vec<u64>) -> laravel::Result<BTreeMap<u64, Count>> {
    let mut out = BTreeMap::new();
    for id in services {
        if let Some(row) = Service::find(id).await? {
            let open = u64::from(retirement_of(&row) == Some(Retirement::Announced));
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
        count: |_viewer, services| Box::pin(retirement_count(services)),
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
    /// The status of the data set (element 1.13).
    pub status: &'static str,
    pub practices: Vec<PracticeView>,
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
    let switches = crate::registry::all_switches().await?;
    let mut practices = Vec::new();
    for practice in Practice::ALL {
        let mut count = None;
        for entry in hook::practices() {
            if entry.key == practice.key() && rules::is_on(entry.bundle, None, &switches, &crate::registry::depends_on)
            {
                count = (entry.count)(viewer_id, vec![id]).await?.remove(&id);
            }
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
    Ok(Practices { status, practices })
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
