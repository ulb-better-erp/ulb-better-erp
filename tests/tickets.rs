//! Tickets (#49, TKT-01 to TKT-04): desks per space, requests from the
//! portal, the team's queue, answers on both sides. The pure rules are
//! tested in `crates/bundles/tickets/src/rules_tests.rs`; these tests check
//! the commands (REST and MCP), rights, the switch, the badge and the pages
//! on the server.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::set_switch;
use app::roles::{Role, RoleAssignment, RolePermission};
use app::spaces::{SPACES_MANAGE, Space};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;

/// A team with its space; a member, a member who manages the space, two
/// requesters of an institute who cannot see the space, and a member of
/// the root who sees the space but not the team's persons.
struct Fixture {
    space: Space,
    member: User,
    manager: User,
    requester: User,
    other: User,
    above: User,
}

async fn kind(key: &str, isolated: bool, owns_services: bool) -> laravel::Result<OrgUnitKind> {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: owns_services
    })
    .await
}

async fn unit(parent: Option<&OrgUnit>, kind: &OrgUnitKind, name: &str) -> laravel::Result<OrgUnit> {
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
}

async fn join(unit: &OrgUnit, name: &str) -> laravel::Result<User> {
    let mut user = User::factory().create().await?;
    laravel::model::update!(user { name: name }).await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    Ok(user)
}

async fn fixture() -> laravel::Result<Fixture> {
    let top = kind("directorate", false, false).await?;
    let team_kind = kind("team", false, true).await?;
    let institute_kind = kind("institute", true, false).await?;
    let root = unit(None, &top, "Organisation").await?;
    let team = unit(Some(&root), &team_kind, "Team Service").await?;
    let institute = unit(Some(&root), &institute_kind, "Institut").await?;
    let institute_team = unit(Some(&institute), &team_kind, "Institutsteam").await?;
    let space = create!(Space {
        team_id: team.id,
        name: "Service",
        class: "V2"
    })
    .await?;
    let manager = join(&team, "Margaret").await?;
    let role = create!(Role {
        org_unit_id: team.id,
        name: "Raumpflege"
    })
    .await?;
    create!(RolePermission {
        role_id: role.id,
        permission: SPACES_MANAGE
    })
    .await?;
    create!(RoleAssignment {
        role_id: role.id,
        user_id: manager.id,
        org_unit_id: team.id
    })
    .await?;
    Ok(Fixture {
        member: join(&team, "Ada").await?,
        manager,
        requester: join(&institute_team, "Rita").await?,
        other: join(&institute_team, "Otto").await?,
        above: join(&root, "Leitung oben").await?,
        space,
    })
}

fn desk_path(space: &Space) -> String {
    format!("/api/spaces/{}/tickets/desk", space.id)
}

fn tickets_path(space: &Space) -> String {
    format!("/api/spaces/{}/tickets", space.id)
}

async fn open_desk(app: &Application, f: &Fixture) {
    app.put(desk_path(&f.space))
        .acting_as(&f.manager)
        .json(json!({ "name": "IT-Service", "open": true }))
        .await
        .assert_ok();
}

/// The id of the space's desk; an id no desk has when there is none.
async fn desk_id(space: &Space) -> u64 {
    use app::bundles::tickets::TicketDesk;
    TicketDesk::query()
        .filter(TicketDesk::space_id.eq(space.id))
        .first()
        .await
        .unwrap()
        .map_or(999_999, |desk| desk.id)
}

async fn store_path(space: &Space) -> String {
    format!("/api/ticket-desks/{}/tickets", desk_id(space).await)
}

async fn request(app: &Application, user: &User, space: &Space, subject: &str) -> TestResponse {
    app.post(store_path(space).await)
        .acting_as(user)
        .json(json!({ "subject": subject, "body": "Bitte helfen Sie mir." }))
        .await
}

async fn ticket_id(app: &Application, user: &User, space: &Space, subject: &str) -> u64 {
    request(app, user, space, subject).await.assert_created().json()["id"]
        .as_u64()
        .unwrap()
}

#[laravel::test]
async fn who_manages_the_space_opens_its_desk(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    // A member without `spaces.manage` may not; a stranger does not see the space.
    app.put(desk_path(&f.space))
        .acting_as(&f.member)
        .json(json!({ "name": "IT-Service", "open": true }))
        .await
        .assert_forbidden();
    app.put(desk_path(&f.space))
        .acting_as(&f.requester)
        .json(json!({ "name": "IT-Service", "open": true }))
        .await
        .assert_not_found();
    // No desk yet: nothing to write to.
    let desks = app
        .get("/api/ticket-desks")
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .json();
    assert_eq!(desks, json!([]));
    app.put(desk_path(&f.space))
        .acting_as(&f.manager)
        .json(json!({ "name": "  IT-\nService ", "open": true }))
        .await
        .assert_ok()
        .assert_json_fragment(json!({ "space_id": f.space.id, "name": "IT- Service", "open": true }));
    let desks = app
        .get("/api/ticket-desks")
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .json();
    // The desk's id and name, never its space (T2).
    assert_eq!(desks, json!([{ "id": desk_id(&f.space).await, "name": "IT- Service" }]));
    // Closing keeps the row and hides the desk; a second save updates it.
    app.put(desk_path(&f.space))
        .acting_as(&f.manager)
        .json(json!({ "name": "IT-Service", "open": false }))
        .await
        .assert_ok()
        .assert_json_fragment(json!({ "space_id": f.space.id, "name": "IT-Service", "open": false }));
    let desks = app
        .get("/api/ticket-desks")
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .json();
    assert_eq!(desks, json!([]));
    app.assert_database_count("ticket_desks", 1).await;
    app.put(desk_path(&f.space))
        .acting_as(&f.manager)
        .json(json!({ "name": " ", "open": true }))
        .await
        .assert_unprocessable()
        .assert_see("Der Name der Anlaufstelle ist leer.");
    Ok(())
}

#[laravel::test]
async fn two_saves_of_a_desk_at_once_both_succeed(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let save = |name: &'static str| {
        app.put(desk_path(&f.space))
            .acting_as(&f.manager)
            .json(json!({ "name": name, "open": true }))
    };
    let (first, second) = tokio::join!(save("Eins"), save("Zwei"));
    first.assert_ok();
    second.assert_ok();
    app.assert_database_count("ticket_desks", 1).await;
    Ok(())
}

// req: TKT-01.1, TKT-03.1
#[laravel::test]
async fn a_requester_writes_to_an_open_desk_and_the_team_answers(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let created = request(&app, &f.requester, &f.space, "  Drucker\n streikt ")
        .await
        .assert_created()
        .json();
    let id = created["id"].as_u64().unwrap();
    assert_eq!(created["ref"], format!("TK-{id}"));
    assert_eq!(created["subject"], "Drucker streikt");
    assert_eq!(created["status"], "new");
    assert_eq!(created["channel"], "portal");
    assert_eq!(created["role"], "requester");
    assert_eq!(created["desk"], "IT-Service");
    assert_eq!(created["requester"]["name"], "Rita");
    assert_eq!(created["entries"][0]["side"], "requester");
    assert_eq!(created["entries"][0]["body"], "Bitte helfen Sie mir.");

    // The team sees it in its queue, with the requester.
    let queue = app
        .get(tickets_path(&f.space))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(queue["tickets"][0]["id"], id);
    assert_eq!(queue["tickets"][0]["requester"]["name"], "Rita");
    assert_eq!(
        queue["desk"],
        json!({ "id": desk_id(&f.space).await, "space_id": f.space.id, "name": "IT-Service", "open": true })
    );
    assert_eq!(queue["more"], false);

    // The team answers; the requester answers back.
    app.post(format!("/api/tickets/{id}/entries"))
        .acting_as(&f.member)
        .json(json!({ "body": "Wir schauen nach." }))
        .await
        .assert_created()
        .assert_json_fragment(json!({ "side": "team", "ticket_id": id }));
    app.post(format!("/api/tickets/{id}/entries"))
        .acting_as(&f.requester)
        .json(json!({ "body": "Danke!" }))
        .await
        .assert_created()
        .assert_json_fragment(json!({ "side": "requester" }));

    let team_view = app
        .get(format!("/api/tickets/{id}"))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(team_view["role"], "team");
    let sides: Vec<(&str, &str)> = team_view["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| (entry["side"].as_str().unwrap(), entry["author"].as_str().unwrap_or("-")))
        .collect();
    assert_eq!(sides, [("requester", "Rita"), ("team", "Ada"), ("requester", "Rita")]);

    // The requester reads the answer without the team member's name (RCH-02).
    let own_view = app
        .get(format!("/api/tickets/{id}"))
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .json();
    assert_eq!(own_view["role"], "requester");
    assert_eq!(own_view["entries"][1]["author"], Value::Null);
    assert_eq!(own_view["entries"][1]["author_id"], Value::Null);
    assert_eq!(own_view["entries"][1]["body"], "Wir schauen nach.");
    assert!(!own_view.to_string().contains("Ada"), "{own_view}");

    // Their own requests, with the desk's name.
    let mine = app.get("/api/tickets").acting_as(&f.requester).await.assert_ok().json();
    assert_eq!(mine["tickets"][0]["id"], id);
    assert_eq!(mine["tickets"][0]["desk"], "IT-Service");
    app.assert_database_count("ticket_entries", 3).await;
    Ok(())
}

#[laravel::test]
async fn a_team_member_asking_their_own_desk_stays_the_requester(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.member, &f.space, "Eigenes Anliegen").await;
    app.post(format!("/api/tickets/{id}/entries"))
        .acting_as(&f.member)
        .json(json!({ "body": "Noch ein Detail" }))
        .await
        .assert_created()
        .assert_json_fragment(json!({ "side": "requester" }));
    let view = app
        .get(format!("/api/tickets/{id}"))
        .acting_as(&f.manager)
        .await
        .assert_ok()
        .json();
    assert_eq!(view["role"], "team");
    assert_eq!(view["entries"][1]["side"], "requester");
    Ok(())
}

#[laravel::test]
async fn nobody_else_sees_a_ticket(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Vertraulich").await;
    app.get(format!("/api/tickets/{id}"))
        .acting_as(&f.other)
        .await
        .assert_not_found();
    app.post(format!("/api/tickets/{id}/entries"))
        .acting_as(&f.other)
        .json(json!({ "body": "Ich auch" }))
        .await
        .assert_not_found();
    // Unknown and hidden answer alike.
    app.get("/api/tickets/999999")
        .acting_as(&f.other)
        .await
        .assert_not_found();
    app.get(tickets_path(&f.space))
        .acting_as(&f.requester)
        .await
        .assert_not_found();
    let mine = app.get("/api/tickets").acting_as(&f.other).await.assert_ok().json();
    assert_eq!(mine["tickets"], json!([]));
    app.get(format!("/tickets/{id}"))
        .acting_as(&f.other)
        .await
        .assert_not_found();
    // A unit above the team sees the space, and so the ticket.
    app.get(format!("/api/tickets/{id}"))
        .acting_as(&f.above)
        .await
        .assert_ok();
    app.assert_database_count("ticket_entries", 1).await;
    Ok(())
}

#[laravel::test]
async fn a_closed_desk_takes_no_requests(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    // No desk at all, then a closed one: the same 404.
    request(&app, &f.requester, &f.space, "Hallo").await.assert_not_found();
    app.put(desk_path(&f.space))
        .acting_as(&f.manager)
        .json(json!({ "name": "IT-Service", "open": false }))
        .await
        .assert_ok();
    request(&app, &f.requester, &f.space, "Hallo").await.assert_not_found();
    request(&app, &f.member, &f.space, "Hallo").await.assert_not_found();
    app.assert_database_count("tickets", 0).await;
    Ok(())
}

#[laravel::test]
async fn empty_and_too_long_texts_are_refused(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    app.post(store_path(&f.space).await)
        .acting_as(&f.requester)
        .json(json!({ "subject": " ", "body": "Text" }))
        .await
        .assert_unprocessable()
        .assert_see("Der Betreff ist leer.");
    app.post(store_path(&f.space).await)
        .acting_as(&f.requester)
        .json(json!({ "subject": "Betreff", "body": "x".repeat(20_001) }))
        .await
        .assert_unprocessable()
        .assert_see("höchstens 20000");
    app.assert_database_count("tickets", 0).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Betreff").await;
    app.post(format!("/api/tickets/{id}/entries"))
        .acting_as(&f.member)
        .json(json!({ "body": "\n" }))
        .await
        .assert_unprocessable()
        .assert_see("Der Text ist leer.");
    app.assert_database_count("ticket_entries", 1).await;
    Ok(())
}

#[laravel::test]
async fn the_switch_of_the_space_blocks_the_tickets(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Vorher").await;
    set_switch(app::bundles::tickets::KEY, f.space.id, false).await?;
    // Its desk answers like a closed one, so the refusal tells nothing about the space (T2).
    request(&app, &f.requester, &f.space, "Nachher")
        .await
        .assert_not_found();
    let mine = app.get("/api/tickets").acting_as(&f.requester).await.assert_ok().json();
    assert_eq!(mine["tickets"], json!([]));
    let badge = app
        .get(format!("/api/references?ids=TK-{id}"))
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .json();
    assert!(!badge.to_string().contains("Vorher"), "{badge}");
    // A requester outside the team does not see the space: the refusal is the 404 of an unknown space (#276).
    app.get(format!("/api/tickets/{id}"))
        .acting_as(&f.requester)
        .await
        .assert_not_found();
    app.get(format!("/api/tickets/{id}"))
        .acting_as(&f.member)
        .await
        .assert_forbidden();
    app.get(format!("/tickets/{id}"))
        .acting_as(&f.requester)
        .await
        .assert_not_found();
    app.get(format!("/tickets/spaces/{}", f.space.id))
        .acting_as(&f.member)
        .await
        .assert_not_found();
    // The desk is no longer offered; the data is kept.
    let desks = app
        .get("/api/ticket-desks")
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .json();
    assert_eq!(desks, json!([]));
    app.assert_database_count("tickets", 1).await;
    Ok(())
}

#[laravel::test]
async fn rest_and_mcp_answer_alike(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    let desk = app::registry::command("tickets.desk.update").unwrap();
    let store = app::registry::command("tickets.store").unwrap();
    let show = app::registry::command("tickets.show").unwrap();
    let entry = app::registry::command("tickets.entries.store").unwrap();
    let (status, body) = doors::tool(
        &app,
        &f.manager,
        desk,
        &json!({ "space_id": f.space.id, "name": "IT-Service", "open": true }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let (status, by_rest) = doors::rest(
        &app,
        &f.requester,
        store,
        &json!({ "desk_id": desk_id(&f.space).await, "subject": "über REST", "body": "Text" }),
    )
    .await;
    assert_eq!(status, 201, "{by_rest}");
    let (status, by_mcp) = doors::tool(
        &app,
        &f.requester,
        store,
        &json!({ "desk_id": desk_id(&f.space).await, "subject": "über MCP", "body": "Text" }),
    )
    .await;
    assert_eq!(status, 201, "{by_mcp}");
    assert_eq!(by_mcp["requester"], by_rest["requester"]);
    let id = by_rest["id"].as_u64().unwrap();
    for (command, user, input) in [
        ("tickets.desks.list", &f.requester, json!({})),
        ("tickets.mine", &f.requester, json!({})),
        ("tickets.list", &f.member, json!({ "space_id": f.space.id })),
        ("tickets.show", &f.member, json!({ "ticket_id": id })),
        ("tickets.show", &f.requester, json!({ "ticket_id": id })),
    ] {
        let command = app::registry::command(command).unwrap();
        let rest = doors::rest(&app, user, command, &input).await;
        let mcp = doors::tool(&app, user, command, &input).await;
        assert_eq!(rest, mcp, "{}", command.name);
        assert_eq!(rest.0, 200, "{}", command.name);
    }
    // Refusals agree too.
    let hidden = json!({ "ticket_id": id });
    assert_eq!(doors::rest(&app, &f.other, show, &hidden).await.0, 404);
    assert_eq!(doors::tool(&app, &f.other, show, &hidden).await.0, 404);
    let empty = json!({ "ticket_id": id, "body": " " });
    assert_eq!(doors::rest(&app, &f.member, entry, &empty).await.0, 422);
    assert_eq!(doors::tool(&app, &f.member, entry, &empty).await.0, 422);
    let not_manager = json!({ "space_id": f.space.id, "name": "X", "open": true });
    assert_eq!(doors::rest(&app, &f.member, desk, &not_manager).await.0, 403);
    assert_eq!(doors::tool(&app, &f.member, desk, &not_manager).await.0, 403);
    Ok(())
}

#[laravel::test]
async fn older_tickets_are_reached_with_before(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let mut ids = Vec::new();
    for n in 0..3 {
        ids.push(ticket_id(&app, &f.requester, &f.space, &format!("Anfrage {n}")).await);
    }
    let first = app
        .get(format!("{}?limit=2", tickets_path(&f.space)))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    let shown: Vec<u64> = first["tickets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_u64().unwrap())
        .collect();
    assert_eq!(shown, [ids[2], ids[1]]);
    assert_eq!(first["more"], true);
    let older = app
        .get(format!("{}?limit=2&before={}", tickets_path(&f.space), ids[1]))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(older["tickets"][0]["id"], ids[0]);
    assert_eq!(older["more"], false);
    let mine = app
        .get(format!("/api/tickets?limit=1&before={}", ids[2]))
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .json();
    assert_eq!(mine["tickets"][0]["id"], ids[1]);
    assert_eq!(mine["more"], true);
    Ok(())
}

#[laravel::test]
async fn a_ticket_badge_is_shown_only_to_who_sees_the_ticket(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Drucker streikt").await;
    for user in [&f.requester, &f.member] {
        let body = app
            .get(format!("/api/references?ids=TK-{id}"))
            .acting_as(user)
            .await
            .assert_ok()
            .json();
        assert!(body.to_string().contains("Drucker streikt"), "{body}");
        assert!(body.to_string().contains(&format!("/tickets/{id}")), "{body}");
    }
    let hidden = app
        .get(format!("/api/references?ids=TK-{id}"))
        .acting_as(&f.other)
        .await
        .assert_ok()
        .json();
    assert!(!hidden.to_string().contains("Drucker"), "{hidden}");
    Ok(())
}

/// The limits every tickets page hands its forms: the server's own rules,
/// so a form never allows what the command refuses or the reverse.
fn server_limits() -> Value {
    use ulb_bundle_tickets::rules::{MAX_BODY_CHARS, MAX_DESK_NAME_CHARS, MAX_SUBJECT_CHARS};
    json!({ "subject": MAX_SUBJECT_CHARS, "body": MAX_BODY_CHARS, "desk_name": MAX_DESK_NAME_CHARS })
}

#[laravel::test]
async fn the_pages_show_portal_queue_and_ticket(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Drucker streikt").await;
    app.get("/tickets")
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .assert_inertia()
        .component("tickets/Index")
        .equals(
            "desks",
            json!([{ "id": desk_id(&f.space).await, "name": "IT-Service" }]),
        )
        .equals("mine.tickets.0.subject", "Drucker streikt")
        .equals("limits", server_limits());
    app.get(format!("/tickets/spaces/{}", f.space.id))
        .acting_as(&f.manager)
        .await
        .assert_ok()
        .assert_inertia()
        .component("tickets/Queue")
        .equals("limits", server_limits())
        .equals("space.name", "Service")
        .equals("desk.name", "IT-Service")
        .equals("desk.open", true)
        .equals("manages", true)
        .equals("page.tickets.0.id", id);
    app.get(format!("/tickets/spaces/{}", f.space.id))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("manages", false);
    app.get(format!("/tickets/spaces/{}", f.space.id))
        .acting_as(&f.requester)
        .await
        .assert_not_found();
    app.get(format!("/tickets/{id}"))
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .assert_inertia()
        .component("tickets/Show")
        .equals("ticket.ref", format!("TK-{id}"))
        .equals("ticket.role", "requester")
        .equals("limits", server_limits());
    app.get("/tickets/abc").acting_as(&f.requester).await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn other_parts_open_tickets_by_mail_address(app: Application) -> laravel::Result<()> {
    use app::bundles::tickets::{Channel, Requester, open_ticket};
    let f = fixture().await?;
    let refused = open_ticket(
        f.space.id,
        Requester::Email("rita@example.org".into()),
        "Hallo",
        "Text",
        Channel::Mail,
    )
    .await;
    assert_eq!(refused.err().map(|error| error.status().as_u16()), Some(404));
    open_desk(&app, &f).await;
    let ticket = open_ticket(
        f.space.id,
        Requester::Email("rita@example.org".into()),
        "Hallo",
        "Text",
        Channel::Mail,
    )
    .await?;
    assert_eq!(ticket.requester_id, None);
    assert_eq!(ticket.requester_email.as_deref(), Some("rita@example.org"));
    assert_eq!(ticket.channel, "mail");
    let view = app
        .get(format!("/api/tickets/{}", ticket.id))
        .acting_as(&f.member)
        .await
        .assert_ok()
        .json();
    assert_eq!(
        view["requester"],
        json!({ "id": null, "name": null, "email": "rita@example.org" })
    );
    assert_eq!(view["entries"][0]["author_id"], Value::Null);
    Ok(())
}
