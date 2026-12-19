//! Distribution of tickets (#52, TKT-10): the team pulls, a person assigns
//! themselves, the department head pushes to a team, suggestions fill a
//! slot. The pure decisions are tested in
//! `crates/bundles/tickets/src/routing_tests.rs`; these tests check the
//! commands (REST and MCP), rights, concurrency and the suggestion slot.

mod doors;

use app::bundles::tickets::routing::{RoutingSuggester, SuggestFuture, TICKETS_ROUTE, TicketFacts};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::set_switch;
use app::roles::{Role, RoleAssignment, RolePermission};
use app::spaces::{SPACES_MANAGE, Space};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use ulb_bundle_tickets::routing::Suggestion;

/// A department with two teams A and B, each with a space and an open
/// desk; two members of A, one of B; the department head, who holds
/// `tickets.route` for the department; a member of the root, who sees the
/// spaces but not the teams' persons; a requester of an institute, whose
/// own team has a space the others cannot see.
struct Fixture {
    a: Space,
    /// The id of team A's open desk, where the requester writes.
    desk_a: u64,
    b: Space,
    hidden: Space,
    ada: User,
    alan: User,
    bea: User,
    head: User,
    above: User,
    requester: User,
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

async fn space(team: &OrgUnit, name: &str) -> laravel::Result<Space> {
    create!(Space {
        team_id: team.id,
        name: name,
        class: "V2"
    })
    .await
}

async fn grant(unit: &OrgUnit, user: &User, keys: &[&str]) -> laravel::Result<()> {
    let role = create!(Role {
        org_unit_id: unit.id,
        name: "Leitung"
    })
    .await?;
    for key in keys {
        create!(RolePermission {
            role_id: role.id,
            permission: *key
        })
        .await?;
    }
    create!(RoleAssignment {
        role_id: role.id,
        user_id: user.id,
        org_unit_id: unit.id
    })
    .await?;
    Ok(())
}

async fn fixture(app: &Application) -> laravel::Result<Fixture> {
    let top = kind("directorate", false, false).await?;
    let department_kind = kind("department", false, false).await?;
    let team_kind = kind("team", false, true).await?;
    let institute_kind = kind("institute", true, false).await?;
    let root = unit(None, &top, "Organisation").await?;
    let department = unit(Some(&root), &department_kind, "Abteilung").await?;
    let team_a = unit(Some(&department), &team_kind, "Team A").await?;
    let team_b = unit(Some(&department), &team_kind, "Team B").await?;
    let institute = unit(Some(&root), &institute_kind, "Institut").await?;
    let institute_team = unit(Some(&institute), &team_kind, "Institutsteam").await?;
    let head = join(&department, "Hanna").await?;
    grant(&department, &head, &[TICKETS_ROUTE, SPACES_MANAGE]).await?;
    let mut f = Fixture {
        desk_a: 0,
        a: space(&team_a, "Service A").await?,
        b: space(&team_b, "Service B").await?,
        hidden: space(&institute_team, "Institut").await?,
        ada: join(&team_a, "Ada").await?,
        alan: join(&team_a, "Alan").await?,
        bea: join(&team_b, "Bea").await?,
        above: join(&root, "Oben").await?,
        requester: join(&institute_team, "Rita").await?,
        head,
    };
    for space in [&f.b, &f.a] {
        let desk = app
            .put(format!("/api/spaces/{}/tickets/desk", space.id))
            .acting_as(&f.head)
            .json(json!({ "name": space.name.clone(), "open": true }))
            .await
            .assert_ok()
            .json();
        f.desk_a = desk["id"].as_u64().unwrap();
    }
    Ok(f)
}

async fn ticket(app: &Application, f: &Fixture, subject: &str) -> u64 {
    ticket_by(app, f, &f.requester, subject).await
}

async fn ticket_by(app: &Application, f: &Fixture, requester: &User, subject: &str) -> u64 {
    app.post(format!("/api/ticket-desks/{}/tickets", f.desk_a))
        .acting_as(requester)
        .json(json!({ "subject": subject, "body": "Bitte helfen Sie mir." }))
        .await
        .assert_created()
        .json()["id"]
        .as_u64()
        .unwrap()
}

async fn pull(app: &Application, user: &User, space: &Space) -> TestResponse {
    app.post(format!("/api/spaces/{}/tickets/pull", space.id))
        .acting_as(user)
        .json(json!({}))
        .await
}

async fn assign(app: &Application, user: &User, id: u64) -> TestResponse {
    app.post(format!("/api/tickets/{id}/assignment"))
        .acting_as(user)
        .json(json!({}))
        .await
}

async fn release(app: &Application, user: &User, id: u64) -> TestResponse {
    app.delete(format!("/api/tickets/{id}/assignment"))
        .acting_as(user)
        .await
}

async fn route(app: &Application, user: &User, id: u64, to: &Space) -> TestResponse {
    app.post(format!("/api/tickets/{id}/route"))
        .acting_as(user)
        .json(json!({ "to_space_id": to.id }))
        .await
}

async fn routing(app: &Application, user: &User, id: u64) -> TestResponse {
    app.get(format!("/api/tickets/{id}/routing")).acting_as(user).await
}

#[laravel::test]
async fn the_team_pulls_the_oldest_free_ticket_req_tkt_10_1_68aa(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let first = ticket(&app, &f, "Erstes").await;
    let second = ticket(&app, &f, "Zweites").await;
    let pulled = pull(&app, &f.ada, &f.a).await.assert_ok().json();
    assert_eq!(pulled["ticket_id"], json!(first));
    assert_eq!(pulled["ref"], json!(format!("TK-{first}")));
    assert_eq!(pulled["assignee_id"], json!(f.ada.id));
    // A held ticket is skipped.
    let pulled = pull(&app, &f.alan, &f.a).await.assert_ok().json();
    assert_eq!(pulled["ticket_id"], json!(second));
    pull(&app, &f.ada, &f.a)
        .await
        .assert_not_found()
        .assert_see("Kein freies Ticket");
    // Only members of the team pull: not another team, not the head, not
    // who sees the space from above; who cannot see it gets 404.
    pull(&app, &f.bea, &f.a).await.assert_forbidden();
    pull(&app, &f.head, &f.a).await.assert_forbidden();
    pull(&app, &f.above, &f.a).await.assert_forbidden();
    pull(&app, &f.requester, &f.a).await.assert_not_found();
    app.assert_database_count("ticket_assignments", 2).await;
    Ok(())
}

#[laravel::test]
async fn a_member_does_not_distribute_their_own_request(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    // Ada asks her own team's desk: she stays the requester (#49).
    let own = ticket_by(&app, &f, &f.ada, "Eigene Anfrage").await;
    pull(&app, &f.ada, &f.a).await.assert_not_found();
    assign(&app, &f.ada, own).await.assert_not_found();
    routing(&app, &f.ada, own).await.assert_not_found();
    // A colleague pulls it.
    let pulled = pull(&app, &f.alan, &f.a).await.assert_ok().json();
    assert_eq!(pulled["ticket_id"], json!(own));
    Ok(())
}

#[laravel::test]
async fn two_pulls_at_once_take_two_tickets(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    ticket(&app, &f, "Eins").await;
    ticket(&app, &f, "Zwei").await;
    let (first, second) = tokio::join!(pull(&app, &f.ada, &f.a), pull(&app, &f.alan, &f.a));
    let first = first.assert_ok().json()["ticket_id"].as_u64();
    let second = second.assert_ok().json()["ticket_id"].as_u64();
    assert_ne!(first, second);
    app.assert_database_count("ticket_assignments", 2).await;
    Ok(())
}

#[laravel::test]
async fn a_member_assigns_themselves_and_nobody_takes_it_over_req_tkt_10_3_5ab5(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let id = ticket(&app, &f, "Drucker").await;
    let assigned = assign(&app, &f.ada, id).await.assert_ok().json();
    assert_eq!(assigned["assignee_id"], json!(f.ada.id));
    // Asking again changes nothing.
    assign(&app, &f.ada, id).await.assert_ok();
    assign(&app, &f.alan, id).await.assert_status(409).assert_see("bereits");
    assign(&app, &f.head, id).await.assert_forbidden();
    assign(&app, &f.bea, id).await.assert_forbidden();
    // The requester sees the ticket but not its distribution.
    assign(&app, &f.requester, id).await.assert_not_found();
    release(&app, &f.requester, id).await.assert_not_found();
    app.assert_database_count("ticket_assignments", 1).await;
    Ok(())
}

#[laravel::test]
async fn two_assignments_at_once_leave_one_holder(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let id = ticket(&app, &f, "Gleichzeitig").await;
    let (first, second) = tokio::join!(assign(&app, &f.ada, id), assign(&app, &f.alan, id));
    let mut statuses = [first.status(), second.status()];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409]);
    app.assert_database_count("ticket_assignments", 1).await;
    Ok(())
}

#[laravel::test]
async fn the_holder_or_the_head_gives_a_ticket_back(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let id = ticket(&app, &f, "Zurück").await;
    assign(&app, &f.ada, id).await.assert_ok();
    release(&app, &f.alan, id).await.assert_forbidden();
    let back = release(&app, &f.ada, id).await.assert_ok().json();
    assert_eq!(back["assignee_id"], Value::Null);
    // A free ticket: nothing to give back, still fine.
    release(&app, &f.ada, id).await.assert_ok();
    assign(&app, &f.alan, id).await.assert_ok();
    release(&app, &f.head, id).await.assert_ok();
    app.assert_database_count("ticket_assignments", 0).await;
    Ok(())
}

#[laravel::test]
async fn the_department_head_pushes_a_ticket_to_another_team_req_tkt_10_2_398d(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let id = ticket(&app, &f, "Falsches Team").await;
    assign(&app, &f.ada, id).await.assert_ok();
    // Members of the team may not push; neither may who sees from above.
    route(&app, &f.ada, id, &f.b).await.assert_forbidden();
    route(&app, &f.above, id, &f.b).await.assert_forbidden();
    route(&app, &f.requester, id, &f.b).await.assert_not_found();
    route(&app, &f.head, id, &f.a).await.assert_status(422);
    route(&app, &f.head, id, &f.hidden).await.assert_not_found();
    let pushed = route(&app, &f.head, id, &f.b).await.assert_ok().json();
    assert_eq!(pushed["space_id"], json!(f.b.id));
    assert_eq!(pushed["desk"], json!("Service B"));
    // The assignment ends; team B pulls it, team A no longer sees it in its queue.
    app.assert_database_count("ticket_assignments", 0).await;
    assert_eq!(
        pull(&app, &f.bea, &f.b).await.assert_ok().json()["ticket_id"],
        json!(id)
    );
    pull(&app, &f.ada, &f.a).await.assert_not_found();
    // The requester still reads their ticket.
    app.get(format!("/api/tickets/{id}"))
        .acting_as(&f.requester)
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn no_push_into_a_space_where_tickets_are_off(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let id = ticket(&app, &f, "Aus").await;
    set_switch(app::bundles::tickets::KEY, f.b.id, false).await?;
    route(&app, &f.head, id, &f.b).await.assert_not_found();
    let view = routing(&app, &f.head, id).await.assert_ok().json();
    assert_eq!(view["targets"], json!([]));
    Ok(())
}

fn suggest(facts: TicketFacts) -> SuggestFuture {
    Box::pin(async move {
        // The test finds the ids it suggests in the subject: "<space> <person>".
        let mut ids = facts.subject.split(' ').filter_map(|word| word.parse::<u64>().ok());
        let (space, person) = (ids.next(), ids.next());
        Ok(vec![
            Suggestion {
                source: "forged".into(),
                space_id: space,
                assignee_id: None,
                reason: "Thema von Team B".into(),
            },
            Suggestion {
                source: "forged".into(),
                space_id: None,
                assignee_id: person,
                reason: "kennt das System".into(),
            },
            Suggestion {
                source: "forged".into(),
                space_id: Some(u64::MAX),
                assignee_id: None,
                reason: "unbekannter Raum".into(),
            },
        ])
    })
}

fn fail(_facts: TicketFacts) -> SuggestFuture {
    Box::pin(async { Err(laravel::abort_with(500, "suggester down")) })
}

inventory::submit! { RoutingSuggester { name: "test-agent", suggest } }
inventory::submit! { RoutingSuggester { name: "broken-agent", suggest: fail } }

#[laravel::test]
async fn the_routing_view_shows_holder_targets_and_suggestions(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let id = ticket(&app, &f, &format!("Hilfe {} {}", f.b.id, f.alan.id)).await;
    let free = routing(&app, &f.ada, id).await.assert_ok().json();
    assert_eq!(free["assigned"], json!(false));
    assert_eq!(free["may_take"], json!(true));
    assert_eq!(free["may_route"], json!(false));
    assert_eq!(free["targets"], json!([]));
    // A member cannot push, so only the person suggestion is kept.
    assert_eq!(
        free["suggestions"],
        json!([{
            "source": "test-agent", "space_id": null, "space": null,
            "assignee_id": f.alan.id, "assignee": "Alan", "reason": "kennt das System",
        }])
    );
    assign(&app, &f.ada, id).await.assert_ok();
    let mine = routing(&app, &f.ada, id).await.assert_ok().json();
    assert_eq!(mine["mine"], json!(true));
    assert_eq!(mine["assignee"], json!({ "id": f.ada.id, "name": "Ada" }));
    assert_eq!(mine["may_take"], json!(false));
    assert_eq!(mine["may_release"], json!(true));
    let other = routing(&app, &f.alan, id).await.assert_ok().json();
    assert_eq!(other["may_release"], json!(false));
    // The head may push to team B and gets the team suggestion; without
    // `org.people.view` the level above sees no persons (RCH-02).
    let head = routing(&app, &f.head, id).await.assert_ok().json();
    assert_eq!(head["may_route"], json!(true));
    assert_eq!(head["may_release"], json!(true));
    assert_eq!(head["targets"], json!([{ "space_id": f.b.id, "name": "Service B" }]));
    assert_eq!(head["suggestions"].as_array().unwrap().len(), 1);
    assert_eq!(head["suggestions"][0]["space"], json!("Service B"));
    assert_eq!(head["assignee"], Value::Null);
    // RCH-02: who sees the space but not the team's persons learns that the
    // ticket is held, not by whom, and gets no person suggestion.
    let above = routing(&app, &f.above, id).await.assert_ok().json();
    assert_eq!(above["assigned"], json!(true));
    assert_eq!(above["assignee"], Value::Null);
    assert_eq!(above["suggestions"], json!([]));
    routing(&app, &f.requester, id).await.assert_not_found();
    routing(&app, &f.bea, u64::MAX >> 1).await.assert_not_found();
    Ok(())
}

#[laravel::test]
async fn the_switch_of_the_space_blocks_the_distribution(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let id = ticket(&app, &f, "Abgeschaltet").await;
    set_switch(app::bundles::tickets::KEY, f.a.id, false).await?;
    pull(&app, &f.ada, &f.a).await.assert_forbidden();
    assign(&app, &f.ada, id).await.assert_forbidden();
    routing(&app, &f.ada, id).await.assert_forbidden();
    route(&app, &f.head, id, &f.b).await.assert_forbidden();
    app.assert_database_count("ticket_assignments", 0).await;
    Ok(())
}

#[laravel::test]
async fn rest_and_mcp_answer_alike(app: Application) -> laravel::Result<()> {
    let f = fixture(&app).await?;
    let first = ticket(&app, &f, "Eins").await;
    let second = ticket(&app, &f, "Zwei").await;
    let command = |name| app::registry::command(name).unwrap();
    let (status, by_rest) = doors::rest(&app, &f.ada, command("tickets.pull"), &json!({ "space_id": f.a.id })).await;
    assert_eq!(status, 200, "{by_rest}");
    let (status, by_mcp) = doors::tool(&app, &f.alan, command("tickets.pull"), &json!({ "space_id": f.a.id })).await;
    assert_eq!(status, 200, "{by_mcp}");
    assert_eq!(by_rest["ticket_id"], json!(first));
    assert_eq!(by_mcp["ticket_id"], json!(second));
    for (name, user, input) in [
        ("tickets.routing.show", &f.ada, json!({ "ticket_id": first })),
        ("tickets.routing.show", &f.head, json!({ "ticket_id": first })),
        ("tickets.assign", &f.ada, json!({ "ticket_id": first })),
    ] {
        let rest = doors::rest(&app, user, command(name), &input).await;
        let mcp = doors::tool(&app, user, command(name), &input).await;
        assert_eq!(rest, mcp, "{name}");
        assert_eq!(rest.0, 200, "{name}");
    }
    // Refusals agree too.
    for (name, user, input, status) in [
        ("tickets.assign", &f.alan, json!({ "ticket_id": first }), 409),
        ("tickets.release", &f.alan, json!({ "ticket_id": first }), 403),
        (
            "tickets.route",
            &f.ada,
            json!({ "ticket_id": first, "to_space_id": f.b.id }),
            403,
        ),
        (
            "tickets.route",
            &f.head,
            json!({ "ticket_id": first, "to_space_id": f.a.id }),
            422,
        ),
        ("tickets.routing.show", &f.requester, json!({ "ticket_id": first }), 404),
        ("tickets.pull", &f.ada, json!({ "space_id": f.a.id }), 404),
    ] {
        assert_eq!(
            doors::rest(&app, user, command(name), &input).await.0,
            status,
            "{name} REST"
        );
        assert_eq!(
            doors::tool(&app, user, command(name), &input).await.0,
            status,
            "{name} MCP"
        );
    }
    // Both doors write.
    let (status, _) = doors::tool(&app, &f.ada, command("tickets.release"), &json!({ "ticket_id": first })).await;
    assert_eq!(status, 200);
    let (status, body) = doors::rest(
        &app,
        &f.head,
        command("tickets.route"),
        &json!({ "ticket_id": first, "to_space_id": f.b.id }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    Ok(())
}
