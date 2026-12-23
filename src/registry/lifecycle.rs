//! The lifecycle frame of a service (SLC-01): each operating practice
//! (changes, problems, releases, status and maintenance, contracts,
//! reviews, retirement, knowledge) is built by its own bundle and registers
//! here, so the service page and the overview show it without depending on
//! that bundle, and no practice bundle depends on the catalog.
//!
//! * A practice registers a [`LifecyclePractice`]; one that keeps records
//!   names their table, the mandatory service column and the commands that
//!   write them. [`problems`] refuses a wrong registration at start.
//! * The catalog registers the one [`ServiceGate`]: whether a viewer reads
//!   a service and in which phase and retirement it stands.
//! * Every practice calls [`admit`] before it stores or changes a record,
//!   so one rule decides by phase and retirement (SLC-01.12, SLC-01.16).

use std::collections::BTreeMap;

use ulb_bundle_service_catalog::lifecycle::{self as rules, Access, Declared, DeclaredRecords, Known, Practice};
use ulb_bundle_service_catalog::phase::{Phase, Retirement};

/// The records of a practice.
#[derive(Debug)]
pub struct Records {
    /// The table where one row is one record.
    pub table: &'static str,
    /// Its mandatory column naming the service (`services.id`).
    pub service_column: &'static str,
    /// The artefact prefix, when records are artefacts of their own.
    pub prefix: Option<&'static str>,
    /// The commands that create or change a record; each requires the
    /// integer `service`.
    pub writes: &'static [&'static str],
}

/// What a practice counts for a service, such as its open changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Count {
    /// Open records the viewer may read.
    pub open: u64,
    /// The next date due, such as the next review (`YYYY-MM-DD`).
    pub next_date: Option<String>,
}

/// What [`LifecyclePractice::count`] loads: per service number.
pub type CountFuture =
    std::pin::Pin<Box<dyn std::future::Future<Output = laravel::Result<BTreeMap<u64, Count>>> + Send>>;

/// An operating practice of a service.
#[derive(Debug)]
pub struct LifecyclePractice {
    /// The bundle that builds it.
    pub bundle: &'static str,
    /// One of the eight practice keys of SLC-01.
    pub key: &'static str,
    /// `None` for a practice that keeps no table of its own.
    pub records: Option<Records>,
    /// Its counts for `(viewer, services)`, only of records the viewer reads.
    pub count: fn(u64, Vec<u64>) -> CountFuture,
}

inventory::collect!(LifecyclePractice);

/// Where a service stands, for a viewer who reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    pub phase: Phase,
    pub retirement: Option<Retirement>,
}

/// What the gate loads: `None` when the viewer may not read the service.
pub type StandingFuture =
    std::pin::Pin<Box<dyn std::future::Future<Output = laravel::Result<Option<Standing>>> + Send>>;

/// The catalog's answer to where a service stands.
#[derive(Debug)]
pub struct ServiceGate {
    pub bundle: &'static str,
    /// For `(viewer, service)`.
    pub standing: fn(u64, u64) -> StandingFuture,
}

inventory::collect!(ServiceGate);

/// Every registered practice in the order of SLC-01.
#[must_use]
pub fn practices() -> Vec<&'static LifecyclePractice> {
    let mut all: Vec<&'static LifecyclePractice> = inventory::iter::<LifecyclePractice>.into_iter().collect();
    all.sort_by_key(|entry| Practice::parse(entry.key));
    all
}

/// Whether the command `name` requires the integer `service`; `None` for
/// an unknown command.
fn takes_service(name: &str) -> Option<bool> {
    let command = super::command(name)?;
    let schema = (command.input_schema)();
    let required = schema["required"]
        .as_array()
        .is_some_and(|list| list.iter().any(|key| key.as_str() == Some("service")));
    Some(required && schema["properties"]["service"]["type"] == "integer")
}

/// Every problem of the registered practices (SLC-01.11, SLC-01.23).
#[must_use]
pub fn problems() -> Vec<String> {
    let declared: Vec<Declared<'_>> = practices()
        .into_iter()
        .map(|entry| Declared {
            bundle: entry.bundle,
            key: entry.key,
            records: entry.records.as_ref().map(|records| DeclaredRecords {
                table: records.table,
                service_column: records.service_column,
                prefix: records.prefix,
                writes: records.writes,
            }),
        })
        .collect();
    let bundles: Vec<&str> = super::bundles().iter().map(|bundle| bundle.key).collect();
    let classed = |prefix: &str| crate::references::classes::classed_type(prefix).is_some();
    let known = Known {
        bundles: &bundles,
        takes_service: &takes_service,
        classed: &classed,
    };
    let mut out = rules::problems(&declared, &known);
    if inventory::iter::<ServiceGate>.into_iter().count() != 1 {
        out.push("exactly one service gate must be registered".to_owned());
    }
    out
}

/// Where `service` stands for `viewer`; `None` when they may not read it
/// or no catalog answers.
///
/// # Errors
///
/// A database error.
pub async fn standing(viewer: u64, service: u64) -> laravel::Result<Option<Standing>> {
    match inventory::iter::<ServiceGate>.into_iter().next() {
        Some(gate) => (gate.standing)(viewer, service).await,
        None => Ok(None),
    }
}

/// Lets `viewer` write a record of `practice` for `service`, the check
/// every practice makes before it stores or changes one: 404 when they may
/// not read the service, 422 naming `service` when its phase does not
/// offer the practice or it is out of service.
///
/// # Errors
///
/// The refusals above, or a database error.
pub async fn admit(viewer: u64, service: u64, practice: Practice) -> laravel::Result<Standing> {
    let Some(standing) = standing(viewer, service).await? else {
        return Err(laravel::abort(404));
    };
    match rules::offer(practice, standing.phase, standing.retirement) {
        Access::Write => Ok(standing),
        Access::ReadOnly => Err(laravel::abort_with(
            422,
            "Der Dienst (service) ist außer Betrieb; er nimmt nichts Neues mehr an.",
        )),
        Access::NotOffered => Err(laravel::abort_with(
            422,
            format!(
                "{} gibt es erst in einer späteren Phase des Dienstes (service).",
                practice.label()
            ),
        )),
    }
}
