//! Feedback to requesters on workflow transitions (#39, TKT-06): a
//! transition's `feedback` post-function reaches the requester of a ticket
//! as the team's answer and as a mail, on every path that runs a
//! transition (the command, and a bundle that moves a document on its own,
//! such as a ticket following its work item). The text rules are tested in
//! `crates/bundles/workflows/src/definition_tests.rs`.

mod doors;

use app::bundles::tickets::{Ticket, TicketEntry};
use app::bundles::workflows::{self as workflows};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::outbox::OutboxEntry;
use app::registry;
use app::spaces::Space;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

/// A team with its space, an administrator, a team member, and a ticket
/// of a requester account in the space.
struct Org {
    admin: User,
    member: User,
    requester: User,
    ticket: Ticket,
}

async fn kind(key: &str, owns_services: bool) -> laravel::Result<OrgUnitKind> {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: false,
        owns_services: owns_services
    })
    .await
}

async fn join(unit: &OrgUnit) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    Ok(user)
}

async fn org() -> laravel::Result<Org> {
    let root = create!(OrgUnit {
        parent_id: None,
        kind_id: kind("directorate", false).await?.id,
        name: "Organisation"
    })
    .await?;
    let team = create!(OrgUnit {
        parent_id: Some(root.id),
        kind_id: kind("team", true).await?.id,
        name: "Team Service"
    })
    .await?;
    let admin = join(&root).await?;
    app::roles::give_root_role(app::roles::ADMINISTRATION, |_| true, admin.id, root.id).await?;
    let space = create!(Space {
        team_id: team.id,
        name: "Service",
        class: "V2"
    })
    .await?;
    let requester = User::factory().create().await?;
    let ticket = create!(Ticket {
        space_id: space.id,
        requester_id: Some(requester.id),
        requester_email: None,
        subject: "Drucker",
        channel: "portal",
        status: "new"
    })
    .await?;
    Ok(Org {
        member: join(&team).await?,
        admin,
        requester,
        ticket,
    })
}

/// Open, in progress, solved; starting tells the requester, solving too,
/// with every placeholder; a note in between tells nobody.
fn service() -> Value {
    json!({
        "states": [
            { "key": "open", "label": "Offen", "category": "todo" },
            { "key": "working", "label": "In Arbeit", "category": "in_progress" },
            { "key": "solved", "label": "Gelöst", "category": "done" }
        ],
        "initial": "open",
        "transitions": [
            { "key": "start", "label": "Bearbeiten", "from": ["open"], "to": "working",
              "post_functions": [{ "type": "feedback", "message": "Wir bearbeiten {{artifact}}." }] },
            { "key": "park", "label": "Zurückstellen", "from": ["working"], "to": "open" },
            { "key": "solve", "label": "Lösen", "from": ["working"], "to": "solved",
              "post_functions": [{ "type": "feedback", "message": "{{transition}}: {{artifact}} ist {{state}}." }] }
        ]
    })
}

async fn call(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let command = registry::command(name).unwrap_or_else(|| panic!("no command {name}"));
    doors::rest(app, user, command, input).await
}

async fn bind(app: &Application, org: &Org) {
    let input = json!({ "key": "service", "name": "Service", "definition": service() });
    let (status, created) = call(app, &org.admin, "workflows.store", &input).await;
    assert_eq!(status, 201, "{created}");
    let binding = json!({ "artifact_type": "TK", "workflow_id": created["id"] });
    assert_eq!(
        call(app, &org.admin, "workflows.bindings.update", &binding).await.0,
        200
    );
}

fn artifact(org: &Org) -> String {
    format!("TK-{}", org.ticket.id)
}

async fn run(app: &Application, user: &User, artifact: &str, key: &str) -> (u16, Value) {
    let input = json!({ "artifact": artifact, "transition": key });
    call(app, user, "workflows.documents.transition", &input).await
}

/// The answers on the ticket as its requester reads them.
async fn requester_reads(app: &Application, org: &Org) -> Vec<String> {
    let (status, ticket) = call(
        app,
        &org.requester,
        "tickets.show",
        &json!({ "ticket_id": org.ticket.id }),
    )
    .await;
    assert_eq!(status, 200, "{ticket}");
    ticket["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| entry["body"].as_str().map(str::to_owned))
        .collect()
}

async fn feedback_mails() -> laravel::Result<Vec<OutboxEntry>> {
    db::query!("SELECT * FROM outbox_entries WHERE dedupe_key LIKE 'ticket-feedback-%' ORDER BY id")
        .select_as::<OutboxEntry>()
        .await
}

fn with_mail() -> Application {
    app::testing::configure()
        .with_env("MAIL_GATEWAY_FROM", "service@ulb.example")
        .with_env("MAIL_GATEWAY_SMTP_HOST", "127.0.0.1")
        .with_env("MAIL_GATEWAY_SMTP_PORT", "9")
        .with_env("MAIL_GATEWAY_SMTP_SECURITY", "none")
        .create()
}

#[laravel::test(app = with_mail)]
async fn a_transition_with_feedback_answers_and_mails_the_requester_req_tkt_01_2_c058(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    bind(&app, &org).await;
    let id = artifact(&org);
    assert_eq!(run(&app, &org.member, &id, "start").await.0, 200);
    assert_eq!(requester_reads(&app, &org).await, [format!("Wir bearbeiten {id}.")]);
    let entry = TicketEntry::first_where(TicketEntry::ticket_id.eq(org.ticket.id))
        .await?
        .expect("entry");
    assert_eq!((entry.side.as_str(), entry.internal), ("team", false));
    let mails = feedback_mails().await?;
    assert_eq!(mails.len(), 1);
    assert_eq!(mails[0].dedupe_key, format!("ticket-feedback-{}", entry.id));
    let mail: Value = serde_json::from_str(&mails[0].payload).unwrap();
    assert_eq!(mail["to"], json!([org.requester.email]));
    assert_eq!(mail["subject"], format!("[{id}] Drucker"));
    assert_eq!(mail["text"], format!("Wir bearbeiten {id}."));
    assert_eq!(mail["auto"], "generated");

    // A transition without feedback tells nobody.
    assert_eq!(run(&app, &org.member, &id, "park").await.0, 200);
    assert_eq!(requester_reads(&app, &org).await.len(), 1);
    assert_eq!(feedback_mails().await?.len(), 1);
    Ok(())
}

#[laravel::test]
async fn a_bundle_moving_the_document_itself_gives_the_same_feedback_req_tkt_06_2_2d1e(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    bind(&app, &org).await;
    let id = artifact(&org);
    // As a bundle does when a linked work item changes (#51): the one
    // transition path of workflows, no command.
    workflows::transition(org.member.id, &id, "start", None).await?;
    workflows::transition(org.member.id, &id, "solve", None).await?;
    assert_eq!(
        requester_reads(&app, &org).await,
        [format!("Wir bearbeiten {id}."), format!("Lösen: {id} ist Gelöst.")]
    );
    // Without SMTP the requester reads the answer, and no mail waits.
    assert!(feedback_mails().await?.is_empty());
    Ok(())
}

#[laravel::test]
async fn a_refused_transition_gives_no_feedback(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    bind(&app, &org).await;
    let id = artifact(&org);
    assert_eq!(
        run(&app, &org.member, &id, "solve").await.0,
        422,
        "solve does not start from open"
    );
    assert!(requester_reads(&app, &org).await.is_empty());
    Ok(())
}

#[laravel::test]
async fn the_requester_reads_the_state_but_runs_no_transition(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    bind(&app, &org).await;
    let id = artifact(&org);
    let (status, document) = call(
        &app,
        &org.requester,
        "workflows.documents.show",
        &json!({ "artifact": id }),
    )
    .await;
    assert_eq!((status, &document["state"]["key"]), (200, &json!("open")), "{document}");
    assert_eq!(document["transitions"], json!([]), "a reader is offered no transition");
    let (status, body) = run(&app, &org.requester, &id, "start").await;
    assert_eq!(status, 403, "{body}");
    assert!(
        requester_reads(&app, &org).await.is_empty(),
        "and so sends no feedback to themselves"
    );
    // The team runs it.
    assert_eq!(run(&app, &org.member, &id, "start").await.0, 200);
    Ok(())
}

#[test]
fn every_artifact_type_has_at_most_one_feedback_receiver() {
    assert_eq!(workflows::feedback_problems(), Vec::<String>::new());
    assert!(workflows::feedback_sink("TK").is_some(), "tickets take feedback");
    assert!(workflows::feedback_sink("XX").is_none());
}
