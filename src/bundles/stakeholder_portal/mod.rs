//! Bundle `stakeholder-portal` (#75, slice #76; STK-01, STK-02, STK-04,
//! STK-05): the slim page `/portal` of stakeholders and product owners.
//! The rules are in the crate `ulb_bundle_stakeholder_portal`; the
//! requirements, their parties and their stages are the bundle
//! `requirements`'.
//!
//! * **Listed:** the requirements the account submitted (#74) or is named
//!   on as stakeholder or product owner (`requirements.parties.update`),
//!   newest change first, at most [`rules::MAX_LISTED`]. A requirement of
//!   a space with this bundle switched off stays off the page.
//! * **Shown:** title, why it is listed, and per section the stage in
//!   plain words (STK-04) and the environment to see it on (STK-01). Never
//!   a ticket, a board or a work item, not even as a count (STK-02),
//!   whether the account is in the team or not (STK-05).

mod demo;
mod doors;

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;
use ulb_bundle_requirements::parties::Role;
use ulb_bundle_stakeholder_portal as rules;

use crate::bundles::requirements::chain::{self, SectionEnvironment};
use crate::bundles::requirements::{Requirement, RequirementSubmission, artifact, parties};
use crate::models::User;
use crate::registry::search::NotSearchable;
use crate::registry::{
    BundleEntry, Call, Command, CommandFuture, CommandSpace, Method, NavEntry, ShowsNoPersons, SpaceOf, Views, to_json,
};

/// The bundle's key.
pub const KEY: &str = rules::KEY;

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &["requirements"],
        description: "The slim page of stakeholders and product owners: their requirements with the stage of each \
            section and where to see it, no tickets, boards or work items (STK-01, STK-02, STK-04, STK-05).",
    }
}

inventory::submit! {
    NotSearchable {
        bundle: KEY,
        reason: "the page holds no records of its own; its requirements are found through the requirements source",
    }
}

inventory::submit! {
    NavEntry { bundle: KEY, path: "/portal", label: "Meine Anforderungen", icon: "user" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/portal",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", page);
            });
        },
        params: &[],
    }
}

/// One section as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PortalSection {
    pub key: String,
    pub heading: String,
    /// The stage in plain words, or "Stand unvollständig".
    pub stage: &'static str,
    /// Where its current state can be looked at.
    pub environment: Option<SectionEnvironment>,
}

/// One requirement on the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PortalEntry {
    pub id: u64,
    /// `REQ-<id>`.
    pub r#ref: String,
    pub title: String,
    /// The requirement's own page.
    pub url: String,
    /// Why it is listed, in plain words.
    pub why: Vec<&'static str>,
    pub sections: Vec<PortalSection>,
}

/// The requirements on `user`'s page.
///
/// # Errors
///
/// A database error.
pub async fn list(user: &User) -> laravel::Result<Vec<PortalEntry>> {
    let mut ids = parties::named(user.id).await?;
    ids.extend(
        RequirementSubmission::query()
            .filter(RequirementSubmission::submitted_by.eq(user.id))
            .pluck(RequirementSubmission::requirement_id)
            .await?,
    );
    let mut rows = Requirement::query()
        .filter(Requirement::id.is_in(ids.into_iter().collect::<Vec<_>>()))
        .order_by(Requirement::updated_at.desc())
        .get()
        .await?;
    rows.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(b.id.cmp(&a.id)));
    let switches = crate::registry::all_switches().await?;
    let mut entries = Vec::new();
    for row in rows {
        if entries.len() == rules::MAX_LISTED {
            break;
        }
        if !ulb_core::registry::is_on(KEY, Some(row.space_id), &switches, &crate::registry::depends_on) {
            continue;
        }
        // A requirement this account no longer reads (flagged, #591)
        // leaves the page without a trace.
        let Ok(shown) = chain::show(user, row.id).await else {
            continue;
        };
        let submitted = RequirementSubmission::query()
            .filter(RequirementSubmission::requirement_id.eq(row.id) & RequirementSubmission::submitted_by.eq(user.id))
            .first()
            .await?
            .is_some();
        let roles = parties::roles_of(user.id, row.id).await?;
        let why = rules::reasons(
            submitted,
            roles.contains(&Role::Stakeholder),
            roles.contains(&Role::ProductOwner),
        );
        if why.is_empty() {
            continue;
        }
        entries.push(PortalEntry {
            id: row.id,
            r#ref: artifact(row.id),
            title: row.title,
            url: format!("/requirements/{}", row.id),
            why: why.into_iter().map(rules::Why::label).collect(),
            sections: shown
                .sections
                .into_iter()
                .map(|section| PortalSection {
                    key: section.key,
                    heading: section.heading,
                    stage: section.stage_label,
                    environment: section.environment,
                })
                .collect(),
        });
    }
    Ok(entries)
}

/// `GET /portal`: the page.
async fn page(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    Ok(inertia::render(
        "portal/Index",
        props! {
            requirements => list(&user).await?,
            sections => crate::registry::navigation::portal_sections(user.id).await?,
        },
    ))
}

inventory::submit! {
    Command {
        bundle: KEY, name: "stakeholder_portal.requirements", method: Method::Get,
        path: "/api/portal/requirements", status: 200,
        description: "The caller's own requirements (STK-02, STK-05): those they submitted or are named on as \
                      stakeholder or product owner, each with why it is listed and per section the stage in plain \
                      words and the environment to see it on. No tickets, boards or work items.",
        input_schema: || json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        run: run_list,
    }
}
inventory::submit! {
    CommandSpace { command: "stakeholder_portal.requirements", space: SpaceOf::Instance }
}
inventory::submit! {
    ShowsNoPersons {
        command: "stakeholder_portal.requirements",
        reason: "titles, sections, stages and environment links of the caller's own requirements; no persons",
    }
}

fn run_list(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(list(&call.user).await?) })
}
