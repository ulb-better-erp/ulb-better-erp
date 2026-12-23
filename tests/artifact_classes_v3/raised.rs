//! A space raised to V3 and the ways out of it (CLS-02.3, CLS-02.5): the
//! class shown and the class enforced agree, a routed ticket keeps its
//! class, GitLab neither fills nor receives a V3 space, and nothing above
//! V2 leaves by mail.

use app::references::classes::{Asked, classes_of, mail_hides};
use app::registry::set_switch;
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;
use ulb_core::InformationClass;

use super::{clear_v3, give, join, run, unit};

#[path = "../fake_gitlab/mod.rs"]
mod fake_gitlab;

async fn space_with_desk(team: &app::org::OrgUnit, name: &str) -> Space {
    let space = create!(Space {
        team_id: team.id,
        name: name,
        class: "V2"
    })
    .await
    .unwrap();
    laravel::db::query!(
        "INSERT INTO ticket_desks (space_id, name, open, created_at, updated_at) VALUES ({space.id}, 'Hilfe', true, now(), now())"
    )
    .statement()
    .await
    .unwrap();
    space
}

async fn ticket_in(space: &Space, requester: &app::models::User, subject: &str) -> u64 {
    app::bundles::tickets::open_ticket(
        space.id,
        app::bundles::tickets::Requester::Account(requester.id),
        subject,
        "Text.",
        app::bundles::tickets::Channel::Portal,
    )
    .await
    .unwrap()
    .id
}

async fn class_of_ticket(id: u64) -> InformationClass {
    classes_of("TK", &[id]).await.unwrap()[&id]
}

#[laravel::test]
async fn a_ticket_keeps_the_class_of_a_raised_space_when_routed_out_and_takes_it_when_routed_in(_app: Application) {
    let root = unit(None, "directorate").await;
    let first = unit(Some(&root), "team").await;
    let second = unit(Some(&root), "team2").await;
    let router = join(&root).await;
    give(&router, &root, &root, app::bundles::tickets::routing::TICKETS_ROUTE).await;
    clear_v3(&router, &root, &root).await;
    let lead = join(&first).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, first.id)
        .await
        .unwrap();
    let other = join(&second).await;
    let requester = join(&root).await;
    let raised = space_with_desk(&first, "Amt").await;
    let plain = space_with_desk(&second, "Hilfe").await;
    let out = ticket_in(&raised, &requester, "Bleibt geheim").await;
    let legacy = ticket_in(&raised, &requester, "Ohne Zeile").await;
    let incoming = ticket_in(&plain, &requester, "Wird geheim").await;
    // An artefact stored before classes existed has no class row.
    laravel::db::query!("DELETE FROM artifact_classes WHERE artifact_prefix = 'TK' AND artifact_number = {legacy}")
        .statement()
        .await
        .unwrap();
    assert_eq!(class_of_ticket(out).await, InformationClass::V2);
    run(
        "spaces.update",
        &lead,
        json!({ "space_id": raised.id, "class": "V3" }),
        false,
    )
    .await
    .unwrap();
    // The raise writes the class: what is shown is what is enforced.
    assert_eq!(class_of_ticket(out).await, InformationClass::V3);
    assert_eq!(class_of_ticket(legacy).await, InformationClass::V3);
    assert_eq!(
        class_of_ticket(incoming).await,
        InformationClass::V2,
        "other spaces stay"
    );
    let shown = run("tickets.show", &lead, json!({ "ticket_id": out }), false)
        .await
        .unwrap();
    assert_eq!(shown["class"]["class"], "V3", "{shown}");
    // A row lost after the raise: the space it leaves still makes it V3.
    laravel::db::query!("DELETE FROM artifact_classes WHERE artifact_prefix = 'TK' AND artifact_number = {legacy}")
        .statement()
        .await
        .unwrap();
    // A lowering asked by the old team does not follow the ticket.
    let second_lead = join(&second).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, second_lead.id, second.id)
        .await
        .unwrap();
    app::references::lowering::request(second_lead.id, &format!("TK-{incoming}"), "V1", Some("Harmlos"))
        .await
        .unwrap();
    for (ticket, to) in [(out, plain.id), (legacy, plain.id), (incoming, raised.id)] {
        run(
            "tickets.route",
            &router,
            json!({ "ticket_id": ticket, "to_space_id": to }),
            false,
        )
        .await
        .unwrap();
    }
    assert_eq!(
        class_of_ticket(out).await,
        InformationClass::V3,
        "never lowered on the way"
    );
    assert_eq!(class_of_ticket(legacy).await, InformationClass::V3, "nor without a row");
    assert_eq!(
        class_of_ticket(incoming).await,
        InformationClass::V3,
        "takes the class it enters"
    );
    let left: Option<String> = laravel::db::query!(
        "SELECT status FROM artifact_class_requests WHERE artifact_prefix = 'TK' AND artifact_number = {incoming}"
    )
    .scalar()
    .await
    .unwrap();
    assert_eq!(left.as_deref(), Some("superseded"));
    let refused = run("tickets.show", &other, json!({ "ticket_id": out }), false)
        .await
        .unwrap_err();
    assert_eq!(
        refused.status().as_u16(),
        404,
        "the uncleared new team does not read it"
    );
    // Routed back to the V2 space, the ticket that entered keeps V3.
    run(
        "tickets.route",
        &router,
        json!({ "ticket_id": incoming, "to_space_id": plain.id }),
        false,
    )
    .await
    .unwrap();
    assert_eq!(class_of_ticket(incoming).await, InformationClass::V3);
}

#[laravel::test]
async fn an_artefact_without_a_row_in_a_v3_space_counts_as_v3(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    let member = join(&team).await;
    let requester = join(&root).await;
    let space = space_with_desk(&team, "Amt").await;
    let ticket = ticket_in(&space, &requester, "Alt").await;
    run(
        "spaces.update",
        &lead,
        json!({ "space_id": space.id, "class": "V3" }),
        false,
    )
    .await
    .unwrap();
    laravel::db::query!("DELETE FROM artifact_classes WHERE artifact_prefix = 'TK' AND artifact_number = {ticket}")
        .statement()
        .await
        .unwrap();
    // The member sees the space's team but not the V3 space; the requester
    // reads their own, yet not behind the V2 door.
    let hidden = app::references::classes::hidden(member.id, "TK", &[ticket])
        .await
        .unwrap();
    assert!(hidden.contains(&ticket));
    let hidden = app::references::classes::hidden(lead.id, "TK", &[ticket])
        .await
        .unwrap();
    assert!(hidden.is_empty(), "the cleared lead reads it");
    assert!(mail_hides(requester.id, "TK", ticket).await.unwrap());
    // Shown as it counts, and nothing in a V3 space goes below V3: neither
    // without a row nor with one.
    assert_eq!(
        classes_of("TK", &[ticket]).await.unwrap()[&ticket],
        InformationClass::V3
    );
    let reference = format!("TK-{ticket}");
    let shown = app::references::classes::view("TK", ticket).await.unwrap();
    assert_eq!((shown.class, shown.default_class), ("V3", "V3"));
    for _ in 0..2 {
        let refused = app::references::classes::set_class(lead.id, &reference, "V2")
            .await
            .unwrap_err();
        assert_eq!(refused.status().as_u16(), 422, "{refused}");
        assert!(hidden_from(member.id, ticket).await, "still V3");
        // Again with a row of its own.
        app::references::classes::set_class(lead.id, &reference, "V3")
            .await
            .unwrap();
    }
    // Nor with a reason and a second person: a V3 space keeps it V3.
    let refused = app::references::lowering::request(lead.id, &reference, "V2", Some("Grund"))
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 422, "{refused}");
    assert!(refused.to_string().contains("V3 space"), "{refused}");
}

async fn hidden_from(user: u64, ticket: u64) -> bool {
    app::references::classes::hidden(user, "TK", &[ticket])
        .await
        .unwrap()
        .contains(&ticket)
}

#[laravel::test]
async fn mail_is_cleared_up_to_v2_whoever_reads_the_artefact(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    let space = space_with_desk(&team, "Amt").await;
    let sections = json!([{ "key": "1", "heading": "Ziel", "text": "Titel merken." }]);
    let mut ids = Vec::new();
    for class in [Some("V2"), Some("V3")] {
        let stored = app::bundles::requirements::create_classed(
            lead.id,
            space.id,
            "Akte",
            &sections,
            &Asked { class, service: None },
        )
        .await
        .unwrap();
        ids.push(stored.id);
    }
    let hidden = app::references::classes::hidden(lead.id, "REQ", &ids).await.unwrap();
    assert!(hidden.is_empty(), "the lead reads both in the platform");
    assert!(
        !mail_hides(lead.id, "REQ", ids[0]).await.unwrap(),
        "V2 may leave by mail"
    );
    assert!(
        mail_hides(lead.id, "REQ", ids[1]).await.unwrap(),
        "V3 never leaves by mail"
    );
    // Asked twice, a V3 artefact stays hidden from the uncleared member.
    let member = join(&team).await;
    let twice = app::references::classes::hidden(member.id, "REQ", &[ids[1], ids[1], ids[0]])
        .await
        .unwrap();
    assert_eq!(twice.into_iter().collect::<Vec<_>>(), [ids[1]]);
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
async fn a_mention_in_a_v3_space_sends_no_mail(_app: Application) {
    let root = unit(None, "directorate").await;
    let lead = join(&root).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, root.id)
        .await
        .unwrap();
    let mut mails = Vec::new();
    for (key, class) in [("team", "V2"), ("team2", "V3")] {
        let team = unit(Some(&root), key).await;
        let mut colleague = join(&team).await;
        laravel::model::update!(colleague { name: "Kollegin" }).await.unwrap();
        clear_v3(&colleague, &root, &team).await;
        let space = create!(Space {
            team_id: team.id,
            name: class,
            class: class
        })
        .await
        .unwrap();
        set_switch("chat", space.id, true).await.unwrap();
        run(
            "chat.messages.store",
            &lead,
            json!({ "space_id": space.id, "body": "@Kollegin bitte schauen", "mentions": [colleague.id] }),
            false,
        )
        .await
        .unwrap();
        let sent: Option<i64> =
            laravel::db::query!("SELECT count(*) FROM outbox_entries WHERE dedupe_key LIKE 'chat-mention-%'")
                .scalar()
                .await
                .unwrap();
        mails.push(sent.unwrap_or(0));
    }
    assert_eq!(mails, [1, 1], "the V2 space mails, the V3 space does not");
}

async fn pages(space: u64) -> Option<i64> {
    laravel::db::query!("SELECT count(*) FROM wiki_pages WHERE space_id = {space}")
        .scalar()
        .await
        .unwrap()
}

fn with_gitlab() -> Application {
    fake_gitlab::fresh(&["healthy"])
}

fn list(group: u64) -> String {
    format!("GET /api/v4/groups/{group}/wikis?with_content=1")
}

#[laravel::test(app = with_gitlab)]
async fn gitlab_neither_fills_nor_receives_a_v3_space(app: Application) {
    let gitlab = fake_gitlab::current();
    let root = unit(None, "directorate").await;
    let lead = join(&root).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, root.id)
        .await
        .unwrap();
    // Two linked teams, one space each.
    let mut spaces = Vec::new();
    for (key, class, group) in [("team", "V2", 11_u64), ("team2", "V3", 12_u64)] {
        gitlab.answer(
            &list(group),
            200,
            json!([{ "slug": "home", "title": "home", "content": "Hallo", "format": "markdown", "encoding": "UTF-8" }]),
        );
        let team = unit(Some(&root), key).await;
        create!(app::bundles::gitlab_sync::models::GitLabGroupLink {
            org_unit_id: team.id,
            group_id: group,
            group_path: format!("ulb/it/{key}").as_str(),
            level: "team"
        })
        .await
        .unwrap();
        let space = create!(Space {
            team_id: team.id,
            name: class,
            class: class
        })
        .await
        .unwrap();
        set_switch("wiki", space.id, true).await.unwrap();
        spaces.push(space);
    }
    app.job(app::bundles::wiki::sync::PullWikis).await.assert_succeeded();
    assert!(
        gitlab.seen().iter().all(|seen| seen.key != list(12)),
        "the V3 space's group is not even read"
    );
    assert_eq!(pages(spaces[0].id).await, Some(1), "the V2 space is filled");
    assert_eq!(
        pages(spaces[1].id).await,
        Some(0),
        "the scheduled pull skips the V3 space"
    );
    let refused = run("wiki.sync", &lead, json!({ "space_id": spaces[1].id }), false)
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 422, "{refused}");
    assert_eq!(pages(spaces[1].id).await, Some(0));
    // A page that is in a V3 space anyway (stored before) is not written
    // back to GitLab.
    let (plain, secret) = (spaces[0].id, spaces[1].id);
    let page: Option<i64> = laravel::db::query!("SELECT id FROM wiki_pages WHERE space_id = {plain}")
        .scalar()
        .await
        .unwrap();
    let page = page.unwrap();
    laravel::db::query!("UPDATE wiki_pages SET space_id = {secret} WHERE id = {page}")
        .statement()
        .await
        .unwrap();
    let page = u64::try_from(page).unwrap();
    let refused = app::bundles::wiki::change(
        lead.id,
        spaces[1].id,
        page,
        app::bundles::wiki::Edit {
            title: None,
            content: Some("Geheim".to_owned()),
            version: 1,
        },
    )
    .await
    .unwrap_err();
    assert_eq!(refused.status().as_u16(), 422, "{refused}");
    assert!(refused.to_string().contains("V3 space"), "{refused}");
}

#[laravel::test]
async fn a_lowering_asked_before_the_space_was_raised_is_not_approved_after(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let mut leads = Vec::new();
    for _ in 0..2 {
        let lead = join(&team).await;
        app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
            .await
            .unwrap();
        leads.push(lead);
    }
    let space = space_with_desk(&team, "Amt").await;
    let sections = json!([{ "key": "1", "heading": "Ziel", "text": "Titel merken." }]);
    let stored =
        app::bundles::requirements::create_classed(leads[0].id, space.id, "Akte", &sections, &Asked::default())
            .await
            .unwrap();
    let reference = format!("REQ-{}", stored.id);
    app::references::lowering::request(leads[0].id, &reference, "V1", Some("Öffentlich"))
        .await
        .unwrap();
    let id = app::references::lowering::waiting(leads[1].id, &reference)
        .await
        .unwrap()
        .unwrap()
        .id;
    run(
        "spaces.update",
        &leads[0],
        json!({ "space_id": space.id, "class": "V3" }),
        false,
    )
    .await
    .unwrap();
    let refused = app::references::lowering::approve(leads[1].id, &reference, id)
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 422, "{refused}");
    assert_eq!(
        classes_of("REQ", &[stored.id]).await.unwrap()[&stored.id],
        InformationClass::V3
    );
}
