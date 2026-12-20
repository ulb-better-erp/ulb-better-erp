//! The chain of a requirement (#73; ANF-02, ANF-03): a section links work
//! items, a work item's merge requests, review apps and environments come
//! from gitlab-sync (`delivery_of`), and each section has one stage in
//! plain text. The rules are `ulb_bundle_requirements::chain`.
//!
//! * **See the chain:** whoever sees the requirement's space sees every
//!   section with its stage and the linked work items they may see, each
//!   with every environment of its project (also short-lived review apps).
//!   A submitter outside the team sees the stages and the feedback, never
//!   a work item (STK-02).
//! * **Link and unlink:** [`WRITE`] on the space's team; the work item must
//!   be one the writer sees, the section one of the newest version.
//! * **Feedback (ANF-03):** the stage job reads every section's stage each
//!   minute; a section that reached another stage than it had gets a
//!   feedback entry, which its readers see, and its submitter a mail when
//!   the mail gateway is on. The first stage a section is seen in is
//!   recorded without feedback.

use std::collections::{BTreeMap, BTreeSet};

use laravel::db;
use laravel::model::create;
use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use serde::{Deserialize, Serialize};
use serde_json::json;
use ulb_bundle_requirements::chain::{self as rules, Item, Request, Stage};
use ulb_core::{Classified, InformationClass};

use super::commands::{readable_requirement_space, requirement_space};
use super::models::{RequirementFeedback, RequirementSectionItem, RequirementSectionStage};
use super::{
    KEY, PREFIX, Reader, Requirement, RequirementSubmission, RequirementVersion, read_sections, readable,
    require_write, rfc3339, visible,
};
use crate::bundles::gitlab_sync::delivery::{DeliveryView, delivery_of};
use crate::bundles::gitlab_sync::items::{PREFIX as ITEM_PREFIX, visible_item};
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::events::log::ArtifactEvent;
use crate::models::User;
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, to_json};

/// Most feedback entries the chain shows, newest first.
pub const FEEDBACK_SHOWN: u64 = 50;

/// A link names a requirement's section and a work item: intranet data
/// like both ends [D].
impl Classified for RequirementSectionItem {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A section's stage: what the requirement's readers see anyway [D].
impl Classified for RequirementSectionStage {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The feedback text names the requirement, a section and a stage [D].
impl Classified for RequirementFeedback {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A linked work item as the chain shows it to who sees the space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChainItem {
    /// The link, to remove it.
    pub link_id: u64,
    /// `WI-<n>`.
    pub id: String,
    pub title: String,
    /// GitLab's state: `opened` or `closed`.
    pub state: String,
    pub web_url: Option<String>,
    /// The stage the work item reached, in plain text.
    pub stage: &'static str,
    /// Its merge requests and every environment of its project.
    pub delivery: DeliveryView,
}

/// One section of the newest version with its stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChainSection {
    pub key: String,
    pub heading: String,
    /// `submitted`, `released`, `in_progress`, `on_test` or `live`.
    pub stage: Stage,
    /// The stage in plain text (STK-04); "Stand unvollständig" for a
    /// submitter while the chain is broken.
    pub stage_label: &'static str,
    /// The section links no work item while others are under way (#289);
    /// always `false` for a submitter, who reads it in `stage_label`.
    pub incomplete: bool,
    /// Where its current state can be looked at (STK-01): a review app or
    /// another test environment on test, production when live, else
    /// `null`. Every reader sees it, a submitter too.
    pub environment: Option<SectionEnvironment>,
    /// The linked work items the viewer sees; empty for a submitter.
    pub items: Vec<ChainItem>,
}

/// The environment where a section can be seen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SectionEnvironment {
    /// Such as `review/teil-1` or `production`.
    pub name: String,
    /// Its address.
    pub url: String,
}

/// One feedback entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FeedbackView {
    pub section: String,
    pub text: String,
    /// RFC 3339.
    pub at: String,
}

/// The chain of a requirement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Chain {
    pub sections: Vec<ChainSection>,
    /// Newest first, at most [`FEEDBACK_SHOWN`].
    pub feedback: Vec<FeedbackView>,
    /// Whether the viewer may link and unlink work items.
    pub may_write: bool,
}

/// One work item with what the stage needs.
struct Facts {
    item: WorkItem,
    stage: Stage,
    delivery: DeliveryView,
}

/// The work items of `items` that someone moved from one board column to
/// another; placing a card in its first column starts nothing.
async fn moved(items: &[u64]) -> laravel::Result<BTreeSet<u64>> {
    if items.is_empty() {
        return Ok(BTreeSet::new());
    }
    // Few events per work item; the type is checked with the move, so an
    // event of another type with the same number never counts.
    let events = ArtifactEvent::query()
        .filter(ArtifactEvent::artifact_number.is_in(items.to_vec()))
        .get()
        .await?;
    let column = |side: &Option<laravel::db::Json<serde_json::Value>>| {
        side.as_ref().and_then(|value| value.0.get("column").cloned())
    };
    Ok(events
        .into_iter()
        .filter(|event| {
            event.artifact_prefix == ITEM_PREFIX
                && matches!((column(&event.before), column(&event.after)), (Some(from), Some(to)) if from != to)
        })
        .map(|event| event.artifact_number)
        .collect())
}

/// The stage of `item` from its delivery and whether it was moved.
fn stage_of(item: &WorkItem, delivery: &DeliveryView, moved: bool) -> Stage {
    let available = |name: &str| {
        delivery
            .environments
            .iter()
            .any(|environment| environment.name == name && environment.state == "available")
    };
    rules::item_stage(&Item {
        closed: item.state == "closed",
        moved,
        requests: delivery
            .merge_requests
            .iter()
            .map(|request| Request {
                merged: request.state == "merged",
                review_app: request.review_app.as_deref().is_some_and(available),
            })
            .collect(),
        production: delivery
            .environments
            .iter()
            .any(|environment| environment.tier.as_deref() == Some("production") && environment.state == "available"),
    })
}

/// The links of requirement `id` and the facts of their work items.
async fn linked(id: u64) -> laravel::Result<(Vec<RequirementSectionItem>, BTreeMap<u64, Facts>)> {
    let links = RequirementSectionItem::query()
        .filter(RequirementSectionItem::requirement_id.eq(id))
        .order_by(RequirementSectionItem::id)
        .get()
        .await?;
    let mut numbers: Vec<u64> = links.iter().map(|link| link.work_item_id).collect();
    numbers.sort_unstable();
    numbers.dedup();
    let moved = moved(&numbers).await?;
    let mut facts = BTreeMap::new();
    for number in numbers {
        let Some(item) = WorkItem::find(number).await? else {
            continue;
        };
        let delivery = delivery_of(&item).await?;
        let stage = stage_of(&item, &delivery, moved.contains(&number));
        facts.insert(number, Facts { item, stage, delivery });
    }
    Ok((links, facts))
}

/// One section of the newest version with its stage, the work items it
/// links and whether its chain is broken.
struct Row {
    section: ulb_bundle_requirements::Section,
    stage: Stage,
    incomplete: bool,
    environment: Option<SectionEnvironment>,
}

/// The environments of `facts` as [`rules::place`] reads them.
fn places(facts: &Facts) -> Vec<rules::Place<'_>> {
    let open = |iid: u64| {
        facts
            .delivery
            .merge_requests
            .iter()
            .any(|request| request.iid == iid && request.state == "opened")
    };
    facts
        .delivery
        .environments
        .iter()
        .map(|environment| rules::Place {
            name: &environment.name,
            url: environment.external_url.as_deref(),
            available: environment.state == "available",
            production: environment.tier.as_deref() == Some("production"),
            open_review_app: environment.review_app_of.is_some_and(open),
            item: facts.stage,
        })
        .collect()
}

/// Every section of the newest version of `requirement` with its stage
/// and its links.
async fn sections_of(
    requirement: &Requirement,
) -> laravel::Result<(Vec<Row>, Vec<RequirementSectionItem>, BTreeMap<u64, Facts>)> {
    let version = RequirementVersion::query()
        .filter(
            RequirementVersion::requirement_id.eq(requirement.id)
                & RequirementVersion::number.eq(requirement.current_version),
        )
        .first()
        .await?;
    let sections = version.as_ref().map(read_sections).unwrap_or_default();
    let (links, facts) = linked(requirement.id).await?;
    let released = requirement.released_version.is_some();
    let staged: Vec<(
        ulb_bundle_requirements::Section,
        Stage,
        usize,
        Option<SectionEnvironment>,
    )> = sections
        .into_iter()
        .map(|section| {
            let linked: Vec<&Facts> = links
                .iter()
                .filter(|link| link.section_key == section.key)
                .filter_map(|link| facts.get(&link.work_item_id))
                .collect();
            let stages: Vec<Stage> = linked.iter().map(|facts| facts.stage).collect();
            let stage = rules::section_stage(released, &stages);
            let places: Vec<rules::Place<'_>> = linked.iter().flat_map(|facts| places(facts)).collect();
            let environment = rules::place(stage, &places).map(|(name, url)| SectionEnvironment {
                name: name.to_owned(),
                url: url.to_owned(),
            });
            (section, stage, stages.len(), environment)
        })
        .collect();
    let rows = staged
        .iter()
        .enumerate()
        .map(|(index, (section, stage, linked, environment))| {
            let others_started = staged
                .iter()
                .enumerate()
                .any(|(other, (_, stage, _, _))| other != index && *stage > Stage::Released);
            Row {
                section: section.clone(),
                stage: *stage,
                incomplete: rules::incomplete(released, *linked, others_started),
                environment: environment.clone(),
            }
        })
        .collect();
    Ok((rows, links, facts))
}

/// The chain of requirement `id` as `user` sees it.
///
/// # Errors
///
/// `404` for a requirement the caller does not read; a database error.
pub async fn show(user: &User, id: u64) -> laravel::Result<Chain> {
    let (requirement, reader) = readable(user.id, id).await?;
    let (rows, links, facts) = sections_of(&requirement).await?;
    let may_write = match &reader {
        Reader::Space(space) => super::may_write(user.id, space).await?,
        Reader::Submitter { .. } => false,
    };
    let mut sections = Vec::with_capacity(rows.len());
    let submitter = matches!(reader, Reader::Submitter { .. });
    for Row {
        section,
        stage,
        incomplete,
        environment,
    } in rows
    {
        let mut items = Vec::new();
        if matches!(reader, Reader::Space(_)) {
            for link in links.iter().filter(|link| link.section_key == section.key) {
                let Some(facts) = facts.get(&link.work_item_id) else {
                    continue;
                };
                // A work item of a team the viewer does not see stays out,
                // without a trace.
                if visible_item(user, link.work_item_id).await.is_err() {
                    continue;
                }
                items.push(ChainItem {
                    link_id: link.id,
                    id: format!("{ITEM_PREFIX}-{}", facts.item.id),
                    title: facts.item.title.clone(),
                    state: facts.item.state.clone(),
                    web_url: facts.item.web_url.clone(),
                    stage: facts.stage.label(),
                    delivery: facts.delivery.clone(),
                });
            }
        }
        sections.push(ChainSection {
            key: section.key,
            heading: section.heading,
            stage,
            stage_label: if submitter && incomplete {
                rules::INCOMPLETE
            } else {
                stage.label()
            },
            // The team reads the marker; a submitter only the plain words.
            incomplete: incomplete && !submitter,
            environment,
            items,
        });
    }
    let feedback = RequirementFeedback::query()
        .filter(RequirementFeedback::requirement_id.eq(id))
        .order_by(RequirementFeedback::id.desc())
        .limit(FEEDBACK_SHOWN)
        .get()
        .await?
        .into_iter()
        .map(|row| FeedbackView {
            section: row.section_key,
            text: row.text,
            at: rfc3339(row.created_at),
        })
        .collect();
    Ok(Chain {
        sections,
        feedback,
        may_write,
    })
}

/// Links work item `work_item_id` to section `key` of requirement `id`.
///
/// # Errors
///
/// `404` for a hidden requirement or a work item the writer does not see,
/// `403` without `requirements.write`, `422` for a section the newest
/// version does not have or a full section; a database error.
pub async fn link(user: &User, id: u64, key: &str, work_item_id: u64) -> laravel::Result<Chain> {
    let (requirement, space) = visible(user.id, id).await?;
    require_write(user.id, &space).await?;
    visible_item(user, work_item_id).await?;
    let (rows, links, _) = sections_of(&requirement).await?;
    if !rows.iter().any(|row| row.section.key == key) {
        return Err(laravel::abort_with(
            422,
            format!("section: Die neueste Version hat keinen Abschnitt {key}."),
        ));
    }
    let in_section = links.iter().filter(|link| link.section_key == key).count();
    if in_section >= rules::MAX_ITEMS_PER_SECTION {
        return Err(laravel::abort_with(
            422,
            format!(
                "work_item_id: Ein Abschnitt verknüpft höchstens {} Work Items.",
                rules::MAX_ITEMS_PER_SECTION
            ),
        ));
    }
    let (now, user_id) = (laravel::now().timestamp(), user.id);
    // The unique (requirement, section, work item) makes a second link of
    // the same pair a no-op, also in parallel.
    db::query!(
        "INSERT INTO requirement_section_items (requirement_id, section_key, work_item_id, created_by, created_at, updated_at)
         VALUES ({id}, {key}, {work_item_id}, {user_id}, {now}, {now})
         ON CONFLICT (requirement_id, section_key, work_item_id) DO NOTHING"
    )
    .statement()
    .await?;
    show(user, id).await
}

/// Removes link `link_id` of requirement `id`.
///
/// # Errors
///
/// `404` for a hidden requirement or a link of another one, `403` without
/// `requirements.write`; a database error.
pub async fn unlink(user: &User, id: u64, link_id: u64) -> laravel::Result<Chain> {
    let (_, space) = visible(user.id, id).await?;
    require_write(user.id, &space).await?;
    let deleted = RequirementSectionItem::query()
        .filter(RequirementSectionItem::id.eq(link_id) & RequirementSectionItem::requirement_id.eq(id))
        .delete()
        .await?;
    if deleted == 0 {
        return Err(laravel::abort_with(404, "no such link"));
    }
    show(user, id).await
}

/// Reads the stage of every section of `requirement`; a section that
/// reached another stage than recorded gets feedback, and the submitter a
/// mail.
///
/// # Errors
///
/// A database error.
pub async fn refresh_stages(requirement: &Requirement) -> laravel::Result<()> {
    let (rows, _, _) = sections_of(requirement).await?;
    let stored: BTreeMap<String, RequirementSectionStage> = RequirementSectionStage::query()
        .filter(RequirementSectionStage::requirement_id.eq(requirement.id))
        .get()
        .await?
        .into_iter()
        .map(|row| (row.section_key.clone(), row))
        .collect();
    let id = requirement.id;
    for Row { section, stage, .. } in rows {
        let now_stage = stage.as_str();
        let (now, key) = (laravel::now().timestamp(), section.key.as_str());
        match stored.get(key) {
            Some(row) if row.stage == now_stage => continue,
            Some(row) => {
                // Only the run that changes the stored stage sends the
                // feedback, so two runs never send it twice.
                let before = row.stage.as_str();
                let changed = db::query!(
                    "UPDATE requirement_section_stages SET stage = {now_stage}, updated_at = {now}
                     WHERE requirement_id = {id} AND section_key = {key} AND stage = {before}"
                )
                .statement()
                .await?;
                if changed.rows_affected() == 1 {
                    send_feedback(requirement, &section, stage).await?;
                }
            }
            None => {
                db::query!(
                    "INSERT INTO requirement_section_stages (requirement_id, section_key, stage, created_at, updated_at)
                     VALUES ({id}, {key}, {now_stage}, {now}, {now})
                     ON CONFLICT (requirement_id, section_key) DO NOTHING"
                )
                .statement()
                .await?;
            }
        }
    }
    Ok(())
}

async fn send_feedback(
    requirement: &Requirement,
    section: &ulb_bundle_requirements::Section,
    stage: Stage,
) -> laravel::Result<()> {
    let text = rules::feedback(&requirement.title, &section.key, &section.heading, stage);
    let entry = create!(RequirementFeedback {
        requirement_id: requirement.id,
        section_key: section.key.clone(),
        stage: stage.as_str(),
        text: text.clone()
    })
    .await?;
    let submissions = RequirementSubmission::query()
        .filter(RequirementSubmission::requirement_id.eq(requirement.id))
        .get()
        .await?;
    for submission in submissions {
        // A submitter who can no longer read it (its class, a flag) gets no mail about it.
        // Mail is cleared up to V2: nothing above it leaves by mail.
        if crate::references::classes::mail_hides(submission.submitted_by, PREFIX, requirement.id).await? {
            continue;
        }
        if let Some(submitter) = User::find(submission.submitted_by).await? {
            let subject = format!("{}-{}: {}", PREFIX, requirement.id, stage.label());
            crate::bundles::mail_gateway::notify(
                &format!("requirement-feedback-{}-{}", entry.id, submitter.id),
                &submitter.email,
                &subject,
                &text,
            )
            .await?;
        }
    }
    Ok(())
}

/// Reads the stages of every requirement whose bundle is on in its space.
///
/// # Errors
///
/// A database error.
pub async fn refresh_all() -> laravel::Result<()> {
    let requirements = Requirement::query().order_by(Requirement::id).get().await?;
    for requirement in requirements {
        if crate::bundles::work_items::is_on_in(KEY, requirement.space_id).await? {
            refresh_stages(&requirement).await?;
        }
    }
    Ok(())
}

// Reads only this database; its mails leave through the outbox.
inventory::submit! {
    crate::outbox::connections::ScheduledFlow {
        job: "requirements.stages",
        connection: crate::outbox::Connection::Internal,
    }
}

/// The stage job.
#[derive(Debug, Queueable)]
pub struct RefreshStages;

#[job(name = "requirements.stages", timeout = 4.minutes())]
impl RefreshStages {
    async fn handle(self) -> laravel::Result<()> {
        refresh_all().await
    }
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.job(RefreshStages).every_minute();
}

/// A section whose chain is broken, as the team's list shows it (#289).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gap {
    /// `REQ-<n>`.
    pub requirement: String,
    pub title: String,
    pub section: String,
    pub heading: String,
    /// The requirement's page.
    pub url: String,
}

/// The broken chains of the requirements of space `space_id`, for whoever
/// sees the space: released sections without a work item while other
/// sections of the same requirement are under way. Stakeholders outside
/// the team never get this list, only the marker on the stage.
///
/// # Errors
///
/// `404` for a space the caller does not see; a database error.
pub async fn gaps(user_id: u64, space_id: u64) -> laravel::Result<Vec<Gap>> {
    let mut found = Vec::new();
    for summary in super::index(user_id, Some(space_id)).await? {
        let Some(requirement) = Requirement::find(summary.id).await? else {
            continue;
        };
        let (rows, _, _) = sections_of(&requirement).await?;
        found.extend(rows.into_iter().filter(|row| row.incomplete).map(|row| Gap {
            requirement: summary.r#ref.clone(),
            title: summary.title.clone(),
            section: row.section.key,
            heading: row.section.heading,
            url: summary.url.clone(),
        }));
    }
    found.sort_by(|a, b| (&a.requirement, &a.section).cmp(&(&b.requirement, &b.section)));
    Ok(found)
}

fn id_schema() -> serde_json::Value {
    json!({ "type": "integer", "minimum": 1 })
}

const NO_PERSONS: &str = "sections, stages, work items with merge requests and environments: titles, states, links, \
    no persons (#73)";

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.chain", method: Method::Get,
        path: "/api/requirements/{requirement_id}/chain", status: 200,
        description: "Where a requirement stands (ANF-02, ANF-03): every section of its newest version with its stage \
                      in plain text, the linked work items with their merge requests and every environment of their \
                      project, review apps per merge request included, and the feedback sent on stage changes. \
                      A submitter outside the team sees the stages and the feedback only.",
        input_schema: || json!({
            "type": "object",
            "properties": { "requirement_id": id_schema() },
            "required": ["requirement_id"],
        }),
        run: run_show,
    }
}
inventory::submit! {
    CommandSpace { command: "requirements.chain", space: SpaceOf::Object(readable_requirement_space) }
}
inventory::submit! { ShowsNoPersons { command: "requirements.chain", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.chain.link", method: Method::Post,
        path: "/api/requirements/{requirement_id}/chain", status: 201,
        description: "Links a work item to a section of the requirement's newest version, so the section's stage \
                      follows it. Needs requirements.write; the work item must be one the caller sees.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "requirement_id": id_schema(),
                "section": { "type": "string", "minLength": 1, "maxLength": 40 },
                "work_item_id": id_schema(),
            },
            "required": ["requirement_id", "section", "work_item_id"],
            "additionalProperties": false,
        }),
        run: run_link,
    }
}
inventory::submit! {
    CommandSpace { command: "requirements.chain.link", space: SpaceOf::Object(requirement_space) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.chain.unlink", method: Method::Delete,
        path: "/api/requirements/{requirement_id}/chain/{link_id}", status: 200,
        description: "Removes a work item's link from a section of the requirement. Needs requirements.write.",
        input_schema: || json!({
            "type": "object",
            "properties": { "requirement_id": id_schema(), "link_id": id_schema() },
            "required": ["requirement_id", "link_id"],
        }),
        run: run_unlink,
    }
}
inventory::submit! {
    CommandSpace { command: "requirements.chain.unlink", space: SpaceOf::Object(requirement_space) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.chain.gaps", method: Method::Get,
        path: "/api/spaces/{space_id}/requirement-gaps", status: 200,
        description: "Where the chain of the space's requirements is broken (#289): released sections that link no \
                      work item while other sections of the same requirement are under way, so their stage would be \
                      a guess. For the team; stakeholders only see \"Stand unvollständig\" on the stage.",
        input_schema: || json!({
            "type": "object",
            "properties": { "space_id": id_schema() },
            "required": ["space_id"],
        }),
        run: run_gaps,
    }
}
inventory::submit! { CommandSpace { command: "requirements.chain.gaps", space: SpaceOf::Path } }
inventory::submit! { ShowsNoPersons { command: "requirements.chain.gaps", reason: NO_PERSONS } }

fn run_gaps(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(gaps(call.user.id, call.id("space_id")?).await?) })
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(show(&call.user, call.id("requirement_id")?).await?) })
}

/// Empty strings arrive as `null` (the framework).
#[derive(Debug, Deserialize)]
struct LinkInput {
    #[serde(default)]
    section: Option<String>,
    work_item_id: u64,
}

fn run_link(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: LinkInput = call.input()?;
        to_json(
            link(
                &call.user,
                call.id("requirement_id")?,
                input.section.as_deref().unwrap_or_default(),
                input.work_item_id,
            )
            .await?,
        )
    })
}

fn run_unlink(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(unlink(&call.user, call.id("requirement_id")?, call.id("link_id")?).await?) })
}
