//! The project of a service draft and what its next decision point still
//! needs (SLC-09.5 to SLC-09.8, `okf/requirements/slc/SLC-09.md`); the
//! rules are `ulb_bundle_service_catalog::project`.
//!
//! * **Link:** from phase 2 on an editor of the draft ([`MANAGE`] on its
//!   unit) links one space they see of that unit or a unit below it, where
//!   the catalog is on; a second space, or a space that carries another
//!   draft, is refused. Unlinking needs the same right, in any phase.
//! * **Progress:** whoever reads the draft and sees the space reads the
//!   space's work items in a done column of all; the board counts them.
//! * **What is missing:** the next decision point's missing mandatory
//!   fields, the user stories (requirements of the project's space) and a
//!   prototype (a design linked to one of them), each with who delivers it.
//!   Only for a reader who sees the space, and only counts of what every
//!   reader of the space reads, never a title.
//! * **The space page** names the draft to whoever may read it.

use serde::Serialize;
use serde_json::{Value, json};
use ulb_bundle_service_catalog::parties::Role;
use ulb_bundle_service_catalog::project::{Evidence, FIELDS_BY, evidence_for, may_link};
use ulb_core::{Classified, InformationClass};

use super::{
    KEY, MANAGE, Service, ServiceProject, definition, find, gaps, manages, phase_of, readable_rows, service_id, text,
};
use crate::registry::tallies::{self, SpaceNote, Tally};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, to_json};
use crate::spaces::{find_visible, visible_spaces};

/// A link of a draft and a space names who set it: intranet data [D].
impl Classified for ServiceProject {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The linked space as a reader of the draft who sees it reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectView {
    pub space_id: u64,
    pub space: String,
    /// Work items in a done column, of all; none while the board is off.
    pub progress: Option<Tally>,
}

/// One thing the next decision point still needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Need {
    /// `field`, `user_stories` or `prototype`.
    pub kind: &'static str,
    /// The field's API label, or the kind.
    pub key: String,
    pub label: String,
    /// Who delivers it.
    pub role: &'static str,
    pub role_label: String,
}

/// A space an editor may link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub id: u64,
    pub name: String,
}

/// The project of a draft and what its next decision point needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Project {
    /// The linked space, for a viewer who sees it.
    pub project: Option<ProjectView>,
    /// Whether a space is linked, also one the viewer does not see.
    pub linked: bool,
    /// Whether the viewer may link a space now (an editor, from phase 2).
    pub may_link: bool,
    /// Whether the viewer may unlink the space (an editor, any phase).
    pub may_unlink: bool,
    /// For an editor: the spaces they see that carry no other draft.
    pub choices: Vec<Choice>,
    pub next_point: Option<u8>,
    pub needs: Vec<Need>,
    /// User stories and prototype are left out: the viewer does not see
    /// the linked space.
    pub evidence_hidden: bool,
}

fn need(kind: &'static str, key: String, label: String, role: Role) -> Need {
    Need {
        kind,
        key,
        label,
        role: role.key(),
        role_label: role.label(),
    }
}

/// The link of draft `id`, if any.
async fn link_of(id: u64) -> laravel::Result<Option<ServiceProject>> {
    ServiceProject::query()
        .filter(ServiceProject::service_id.eq(id))
        .first()
        .await
}

/// Whether the project's space holds the evidence; a bundle that is off
/// holds none.
async fn holds(space_id: Option<u64>, evidence: Evidence) -> laravel::Result<bool> {
    let Some(space_id) = space_id else { return Ok(false) };
    Ok(tallies::tally(evidence.key(), space_id)
        .await?
        .is_some_and(|tally| tally.total > 0))
}

/// The project of draft `id` as `viewer_id` sees it.
///
/// # Errors
///
/// `404` for a draft they may not read; a database error.
pub async fn show(viewer_id: u64, id: u64) -> laravel::Result<Project> {
    let row = find(viewer_id, id).await?;
    let phase = phase_of(&row)?;
    let link = link_of(id).await?;
    let mut project = None;
    if let Some(link) = &link
        && let Some(space) = find_visible(viewer_id, link.space_id).await?
    {
        project = Some(ProjectView {
            space_id: space.id,
            space: space.name,
            progress: tallies::tally("progress", link.space_id).await?,
        });
    }
    let evidence_hidden = link.is_some() && project.is_none();
    let next_point = phase.decision_point();
    let mut needs = Vec::new();
    if let Some(point) = next_point {
        for gap in gaps(&definition()?, &row.field_values.0, point) {
            needs.push(need("field", gap.key, gap.label, FIELDS_BY));
        }
        for evidence in evidence_for(point) {
            if evidence_hidden {
                break;
            }
            if !holds(link.as_ref().map(|link| link.space_id), evidence).await? {
                let kind = evidence.key();
                needs.push(need(
                    kind,
                    kind.to_owned(),
                    evidence.label().to_owned(),
                    evidence.delivered_by(),
                ));
            }
        }
    }
    let editor = manages(viewer_id, row.owner_unit_id).await?;
    let mut choices = Vec::new();
    if editor {
        let taken: Vec<u64> = ServiceProject::query()
            .filter(ServiceProject::service_id.ne(id))
            .pluck(ServiceProject::space_id)
            .await?;
        for space in visible_spaces(viewer_id).await? {
            if !taken.contains(&space.id) && fits(row.owner_unit_id, &space).await? {
                choices.push(Choice {
                    id: space.id,
                    name: space.name,
                });
            }
        }
    }
    Ok(Project {
        project,
        linked: link.is_some(),
        may_link: editor && may_link(phase),
        may_unlink: editor && link.is_some(),
        choices,
        next_point,
        needs,
        evidence_hidden,
    })
}

/// Links space `space_id` to draft `id`, or unlinks it with `None`.
///
/// # Errors
///
/// `404` for a draft or space the editor may not read; `403` without
/// [`MANAGE`] on the draft's unit; `422` before phase 2, for a draft that
/// has another space or a space that carries another draft; a database
/// error.
pub async fn set(editor_id: u64, id: u64, space_id: Option<u64>) -> laravel::Result<Project> {
    let row = find(editor_id, id).await?;
    if !manages(editor_id, row.owner_unit_id).await? {
        return Err(laravel::abort_with(403, format!("needs {MANAGE} on the unit")));
    }
    let Some(space_id) = space_id else {
        laravel::db::query!("DELETE FROM service_projects WHERE service_id = {id}")
            .statement()
            .await?;
        return show(editor_id, id).await;
    };
    if !may_link(phase_of(&row)?) {
        return Err(laravel::abort_with(422, "a draft links its project from phase 2 on"));
    }
    let space = find_visible(editor_id, space_id)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "no such space"))?;
    if !fits(row.owner_unit_id, &space).await? {
        return Err(laravel::abort_with(
            422,
            "the project is a space of the draft's unit or a unit below it, where the catalog is on",
        ));
    }
    let now = laravel::now().timestamp();
    // The two unique keys decide, also for two editors at once.
    let stored: Option<i64> = laravel::db::query!(
        "INSERT INTO service_projects (service_id, space_id, linked_by, created_at, updated_at)
         VALUES ({id}, {space_id}, {editor_id}, {now}, {now})
         ON CONFLICT DO NOTHING RETURNING id"
    )
    .scalar()
    .await?;
    if stored.is_none() {
        let mine = link_of(id).await?;
        if mine.as_ref().is_none_or(|link| link.space_id != space_id) {
            return Err(laravel::abort_with(
                422,
                if mine.is_some() {
                    "the draft already has a project; unlink it first"
                } else {
                    "the space already carries another draft"
                },
            ));
        }
    }
    show(editor_id, id).await
}

/// Whether `space` may be the project of a draft of `owner_unit_id`: a
/// space of that unit or one below it, where the catalog is on.
async fn fits(owner_unit_id: u64, space: &crate::spaces::Space) -> laravel::Result<bool> {
    if !crate::org::load_tree().await?.is_within(space.team_id, owner_unit_id) {
        return Ok(false);
    }
    let switches = crate::registry::all_switches().await?;
    Ok(ulb_core::registry::is_on(
        KEY,
        Some(space.id),
        &switches,
        &crate::registry::depends_on,
    ))
}

/// The draft whose project space `space_id` is, for a viewer who may read
/// it (SLC-09.6).
async fn note(viewer_id: u64, space_id: u64) -> laravel::Result<Option<Value>> {
    let Some(link) = ServiceProject::query()
        .filter(ServiceProject::space_id.eq(space_id))
        .first()
        .await?
    else {
        return Ok(None);
    };
    let Some(row): Option<Service> = readable_rows(viewer_id)
        .await?
        .into_iter()
        .find(|row| row.id == link.service_id)
    else {
        return Ok(None);
    };
    let phase = phase_of(&row)?;
    Ok(Some(json!({
        "id": row.id,
        "service_id": service_id(row.id),
        "name": text(&row.field_values.0, "name"),
        "phase": phase,
        "phase_label": phase.label(),
        "segment_label": ulb_bundle_service_catalog::parties::Segment::of(phase).label(),
    })))
}

inventory::submit! {
    SpaceNote { bundle: KEY, key: "service_draft", load: |user_id, space_id| Box::pin(note(user_id, space_id)) }
}

fn service_property() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": "The service's number: SV-7 is 7" })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.project", method: Method::Get, path: "/api/services/{service}/project",
        status: 200,
        description: "The project of a service draft (SLC-09.5 to .8): its linked space with the share of work items \
            in a done column, for a caller who sees the space; and what the next decision point still needs \
            (missing mandatory fields, user stories, prototype) with the role that delivers each. For whoever \
            reads the draft; editors also get the spaces they may link.",
        input_schema: || json!({
            "type": "object",
            "properties": { "service": service_property() },
            "required": ["service"],
            "additionalProperties": false,
        }),
        run: |call| Box::pin(async move { to_json(show(call.user.id, call.id("service")?).await?) }),
    }
}
inventory::submit! {
    CommandSpace { command: "service_catalog.project", space: SpaceOf::Object(super::commands::no_space_of_service) }
}
inventory::submit! {
    ShowsNoPersons { command: "service_catalog.project", reason: "spaces, counts and roles, never an account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.project.set", method: Method::Put, path: "/api/services/{service}/project",
        status: 200,
        description: "Links a space as the project of a service draft from phase 2 on (space), or unlinks it \
            (space null). A draft has one space and a space carries one draft. Needs service_catalog.manage on \
            the draft's unit and sight of the space.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "service": service_property(),
                "space": { "type": ["integer", "null"], "minimum": 1, "description": "The space's number, or null to unlink" },
            },
            "required": ["service", "space"],
            "additionalProperties": false,
        }),
        run: run_set,
    }
}
inventory::submit! {
    CommandSpace { command: "service_catalog.project.set", space: SpaceOf::Object(super::commands::no_space_of_service) }
}

fn run_set(call: Call) -> CommandFuture {
    Box::pin(async move {
        let space = call.input.get("space").and_then(Value::as_u64);
        to_json(set(call.user.id, call.id("service")?, space).await?)
    })
}
