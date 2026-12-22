//! Demo set `requirements`: two requirements in Katalogdienste written by
//! the team's lead, a workflow for requirements whose release needs the
//! approvals (role Leitung approves, RACI), one requirement released in
//! version 1 by the department's lead and changed since (version 2 waits),
//! and one with a screenshot and markers (ANF-07); an open intake of
//! Katalogdienste with one submission from outside the team (ANF-11); the
//! released one's sections lead to two work items of the catalogue
//! (ANF-02), and their stages sent feedback (ANF-03).
//! Everything goes through the same functions as the commands.

use serde_json::{Value, json};
use ulb_bundle_approvals::{Method, Part};
use ulb_bundle_files::Origin;

use super::{KEY, PREFIX, Requirement, RequirementSectionItem, artifact, chain, create, submit, update, update_intake};
use crate::bundles::approvals::{self, ApprovalRule};
use crate::bundles::files::{SpaceFile, upload};
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::bundles::workflows::{self, Workflow};
use crate::identity::demo::{ADMIN, account};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};
use crate::roles::{LEAD, Role};

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &[
            "core-identity",
            "core-org",
            "core-roles",
            "core-spaces",
            "files",
            "approvals",
            "workflows",
            "gitlab-sync",
        ],
        description: "Two requirements in Katalogdienste: one released in version 1 with version 2 waiting for \
            approval, one with a screenshot and markers; an open intake with one submission from another \
            institute; a requirement workflow gated by approvals",
        seed: seed_requirements,
    }
}

/// The space, its writer and the approver of the demo.
const SPACE: &str = "Katalogdienste";
const WRITER: &str = "ben.schulz@example.org";
const APPROVER: &str = "anna.weber@example.org";
/// Who submits from outside the team (#74).
const SUBMITTER: &str = "eva.lindner@example.org";
/// The intake's name.
const INTAKE: &str = "Anforderungen an die Katalogdienste";

/// Key of the demo workflow for requirements.
pub const WORKFLOW: &str = "anforderung";

/// The screenshot of the second requirement.
const SCREENSHOT: &[u8] = include_bytes!("demo-trefferliste.png");
const SCREENSHOT_NAME: &str = "Trefferliste-Entwurf.png";

/// The workflow: draft, review, released; release needs the approvals and
/// records the released version.
#[must_use]
pub fn workflow() -> Value {
    json!({
        "states": [
            { "key": "entwurf", "label": "Entwurf", "category": "todo" },
            { "key": "pruefung", "label": "In Prüfung", "category": "in_progress" },
            { "key": "freigegeben", "label": "Freigegeben", "category": "done" }
        ],
        "initial": "entwurf",
        "transitions": [
            { "key": "einreichen", "label": "Zur Prüfung geben", "from": ["entwurf"], "to": "pruefung" },
            { "key": "freigeben", "label": "Version freigeben", "from": ["pruefung"], "to": "freigegeben",
              "conditions": [{ "type": "hook", "key": "approvals.approved" }],
              "post_functions": [{ "type": "hook", "key": "requirements.release" }] },
            { "key": "zurueckweisen", "label": "Zurückweisen", "from": ["pruefung"], "to": "entwurf",
              "validators": [{ "type": "comment" }] },
            { "key": "neue_version", "label": "Neue Version prüfen", "from": ["freigegeben"], "to": "pruefung" }
        ]
    })
}

fn released_sections() -> Value {
    json!([
        { "key": "1", "heading": "Ziel", "text": "Gemerkte Titel lassen sich in Literaturverwaltungen übernehmen." },
        { "key": "2", "heading": "Anforderungen", "text": "" },
        { "key": "2.1", "text": "Export als RIS und BibTeX." }
    ])
}

fn waiting_sections() -> Value {
    json!([
        { "key": "1", "heading": "Ziel", "text": "Gemerkte Titel lassen sich in Literaturverwaltungen übernehmen." },
        { "key": "2", "heading": "Anforderungen", "text": "" },
        { "key": "2.1", "text": "Export als RIS und BibTeX." },
        { "key": "2.2", "text": "Umlaute und Sonderzeichen bleiben erhalten." }
    ])
}

fn marked_sections(file_id: u64) -> Value {
    json!([
        { "key": "1", "heading": "Ziel",
          "text": "Alle Treffer, Facetten und Aktionen sind per Tastatur erreichbar." },
        { "key": "2", "heading": "Problem", "text": "Der Fokus springt nach dem Filtern an den Seitenanfang.",
          "images": [{ "file_id": file_id, "alt": "Trefferliste mit Suchfeld und vier Treffern", "markers": [
              { "shape": "arrow", "from": { "x": 850, "y": 450 }, "to": { "x": 700, "y": 230 },
                "label": "Fokus fehlt hier" },
              { "shape": "circle", "from": { "x": 630, "y": 20 }, "to": { "x": 790, "y": 110 }, "label": "Suchen" },
              { "shape": "rect", "from": { "x": 20, "y": 160 }, "to": { "x": 980, "y": 380 },
                "label": "Erster Treffer" }
          ] }] }
    ])
}

async fn workflow_bound(admin: u64) -> laravel::Result<()> {
    let id = match Workflow::first_where(Workflow::key.eq(WORKFLOW)).await? {
        Some(workflow) => workflow.id,
        None => {
            workflows::create(admin, WORKFLOW, "Anforderung mit Freigabe", &workflow())
                .await?
                .id
        }
    };
    workflows::bind(admin, PREFIX, Some(id)).await?;
    Ok(())
}

async fn approval_rule(admin: u64) -> laravel::Result<()> {
    let lead = Role::first_where(Role::name.eq(LEAD))
        .await?
        .ok_or_else(|| laravel::abort_with(500, "demo role Leitung is missing"))?;
    let exists = ApprovalRule::query()
        .filter(ApprovalRule::role_id.eq(lead.id))
        .get()
        .await?
        .iter()
        .any(|rule| rule.artifact_type.as_deref() == Some(PREFIX) && rule.space_id.is_none());
    if !exists {
        approvals::create(admin, lead.id, Some(PREFIX), None, Part::Approve).await?;
    }
    approvals::set_method(admin, PREFIX, Method::Raci.key()).await?;
    Ok(())
}

async fn existing(title: &str) -> laravel::Result<Option<Requirement>> {
    Requirement::first_where(Requirement::title.eq(title)).await
}

/// "Merkliste exportieren": released in version 1, version 2 waits.
async fn released_one(space: u64) -> laravel::Result<()> {
    const TITLE: &str = "Merkliste exportieren";
    if existing(TITLE).await?.is_some() {
        return Ok(());
    }
    let writer = account(WRITER).await?;
    let approver = account(APPROVER).await?;
    let created = create(writer.id, space, TITLE, &released_sections()).await?;
    let id = artifact(created.id);
    workflows::transition(writer.id, &id, "einreichen", None).await?;
    approvals::approve(approver.id, &id).await?;
    workflows::transition(approver.id, &id, "freigeben", None).await?;
    update(writer.id, created.id, 1, TITLE, &waiting_sections()).await?;
    Ok(())
}

/// The chain of "Merkliste exportieren": section 1 leads to a closed work
/// item, section 2.1 to one with a running merge request. The stages are
/// read once before the links and once after, so the change sends its
/// feedback as the stage job would.
async fn chain_of_released() -> laravel::Result<()> {
    let Some(requirement) = existing("Merkliste exportieren").await? else {
        return Ok(());
    };
    let linked = RequirementSectionItem::query()
        .filter(RequirementSectionItem::requirement_id.eq(requirement.id))
        .first()
        .await?;
    if linked.is_some() {
        return Ok(());
    }
    let writer = account(WRITER).await?;
    chain::refresh_stages(&requirement).await?;
    for (key, title) in [("1", "Normdaten nachladen"), ("2.1", "Katalogexport beschleunigen")] {
        if let Some(item) = WorkItem::first_where(WorkItem::title.eq(title)).await? {
            chain::link(&writer, requirement.id, key, item.id).await?;
        }
    }
    chain::refresh_stages(&requirement).await?;
    Ok(())
}

/// "Barrierefreie Trefferliste": a screenshot with markers, a draft.
async fn marked_one(space: u64) -> laravel::Result<()> {
    const TITLE: &str = "Barrierefreie Trefferliste";
    if existing(TITLE).await?.is_some() {
        return Ok(());
    }
    let writer = account(WRITER).await?;
    let file = match SpaceFile::query()
        .filter(SpaceFile::space_id.eq(space) & SpaceFile::name.eq(SCREENSHOT_NAME))
        .first()
        .await?
    {
        Some(file) => file.id,
        None => {
            upload(writer.id, space, SCREENSHOT_NAME, SCREENSHOT.to_vec(), Origin::Upload)
                .await?
                .id
        }
    };
    create(writer.id, space, TITLE, &marked_sections(file)).await?;
    Ok(())
}

/// CLS-02.7: lowering "Barrierefreie Trefferliste" below its default V2
/// waits for a second person, with its reason.
async fn lowering_one() -> laravel::Result<()> {
    let Some(requirement) = existing("Barrierefreie Trefferliste").await? else {
        return Ok(());
    };
    let number = requirement.id;
    let asked: Option<i64> = laravel::db::query!(
        "SELECT count(*) FROM artifact_class_requests WHERE artifact_prefix = 'REQ' AND artifact_number = {number}"
    )
    .scalar()
    .await?;
    if asked.unwrap_or(0) > 0 {
        return Ok(());
    }
    let writer = account(WRITER).await?;
    crate::references::lowering::request(
        writer.id,
        &artifact(number),
        "V1",
        Some("Zeigt nur Bildschirmfotos der öffentlichen Oberfläche."),
    )
    .await?;
    Ok(())
}

/// CLS-02.8: "Rückruf bei Fernleihfragen" names a mail address, so the
/// personal data check proposes V3; the class stays V2 until a person
/// decides.
async fn proposed_one(space: u64) -> laravel::Result<()> {
    const TITLE: &str = "Rückruf bei Fernleihfragen";
    if existing(TITLE).await?.is_some() {
        return Ok(());
    }
    let writer = account(WRITER).await?;
    let sections = json!([
        { "key": "1", "heading": "Ziel", "text": "Leserinnen bitten um Rückruf statt Mail." },
        { "key": "2", "heading": "Beispiel", "text": "Rückfragen kamen von leserin.beispiel@example.org." }
    ]);
    create(writer.id, space, TITLE, &sections).await?;
    Ok(())
}

/// The open intake of the space and "Fernleihe im Konto anzeigen",
/// submitted through it.
async fn submitted_one(space: u64) -> laravel::Result<()> {
    const TITLE: &str = "Fernleihe im Konto anzeigen";
    let writer = account(WRITER).await?;
    let intake = update_intake(writer.id, space, INTAKE, true).await?;
    if existing(TITLE).await?.is_some() {
        return Ok(());
    }
    let submitter = account(SUBMITTER).await?;
    let sections = json!([
        { "key": "1", "heading": "Ziel", "text": "Leserinnen sehen ihre Fernleihbestellungen im Bibliothekskonto." },
        { "key": "2", "heading": "Warum", "text": "Heute fragen viele per Mail nach dem Stand." }
    ]);
    submit(submitter.id, intake.id, TITLE, &sections).await?;
    Ok(())
}

fn seed_requirements(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        let admin = account(ADMIN).await?;
        workflow_bound(admin.id).await?;
        approval_rule(admin.id).await?;
        let space = crate::spaces::demo_space(SPACE).await?.id;
        released_one(space).await?;
        chain_of_released().await?;
        marked_one(space).await?;
        lowering_one().await?;
        proposed_one(space).await?;
        submitted_one(space).await?;
        Ok(())
    })
}
