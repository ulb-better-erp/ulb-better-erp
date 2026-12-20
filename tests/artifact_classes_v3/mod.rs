//! Reading artefacts by their class in zone V3 (CLS-02.9, #707): a V3
//! requirement or ticket hides from whoever lacks the V3 clearance on the
//! space's team, like a missing one, in reads, lists and badges; the
//! requester of a ticket reads their own [V]. Part of `tests/zones_v3.rs`.

use app::bundles::requirements::{create_classed, index, show};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::references::classes::{Asked, hidden};
use app::roles::{Role, RoleAssignment, RolePermission};
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;
use ulb_core::zone::data_access::READ_V3;

async fn unit(parent: Option<&OrgUnit>, key: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: false,
        owns_services: key == "team"
    })
    .await
    .unwrap();
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: key
    })
    .await
    .unwrap()
}

async fn join(unit: &OrgUnit) -> User {
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await
    .unwrap();
    user
}

/// Gives `user` the V3 read key on `on`.
async fn clear_v3(user: &User, root: &OrgUnit, on: &OrgUnit) {
    give(user, root, on, READ_V3).await;
}

/// Gives `user` the key `key` on `on`, by a role of its own.
async fn give(user: &User, root: &OrgUnit, on: &OrgUnit, key: &str) {
    let role = create!(Role {
        org_unit_id: root.id,
        name: format!("{key}_{}", user.id)
    })
    .await
    .unwrap();
    create!(RolePermission {
        role_id: role.id,
        permission: key
    })
    .await
    .unwrap();
    create!(RoleAssignment {
        role_id: role.id,
        user_id: user.id,
        org_unit_id: on.id
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn a_v3_artefact_hides_from_whoever_lacks_the_v3_clearance(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    clear_v3(&lead, &root, &team).await;
    let member = join(&team).await;
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V3"
    })
    .await
    .unwrap();
    let sections = json!([{ "key": "1", "heading": "Ziel", "text": "Titel merken." }]);
    let open = create_classed(lead.id, space.id, "Offen", &sections, &Asked::default())
        .await
        .unwrap();
    let secret = create_classed(
        lead.id,
        space.id,
        "Mit Personendaten",
        &sections,
        &Asked {
            class: Some("V3"),
            service: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(secret.class.class, "V3");
    assert!(show(lead.id, secret.id, None).await.is_ok(), "cleared for V3");
    let refused = show(member.id, secret.id, None).await.unwrap_err();
    assert_eq!(refused.status().as_u16(), 404, "hidden like a missing one");
    assert!(
        show(member.id, open.id, None).await.is_ok(),
        "V2 stays with the space's sight"
    );
    let listed: Vec<u64> = index(member.id, None).await.unwrap().iter().map(|row| row.id).collect();
    assert_eq!(listed, [open.id]);
    let listed = index(lead.id, None).await.unwrap().len();
    assert_eq!(listed, 2);
    let badges = app::references::resolve(member.id, &[ulb_core::reference::RefId::new("REQ", secret.id).unwrap()])
        .await
        .unwrap();
    assert!(badges.is_empty(), "no badge either: {badges:?}");
    assert_eq!(
        hidden(member.id, "REQ", &[open.id, secret.id])
            .await
            .unwrap()
            .into_iter()
            .collect::<Vec<_>>(),
        [secret.id]
    );
    assert!(hidden(lead.id, "REQ", &[secret.id]).await.unwrap().is_empty());
    let seen = app::references::resolve(lead.id, &[ulb_core::reference::RefId::new("REQ", secret.id).unwrap()])
        .await
        .unwrap();
    assert_eq!(seen.len(), 1, "the cleared lead sees its badge");
    assert_eq!(seen[0].class, "V3", "the badge carries the artefact's class: {seen:?}");
    // Nobody stores a class they could not read themselves.
    let uncleared = join(&team).await;
    give(&uncleared, &root, &team, app::bundles::requirements::WRITE).await;
    let above = Asked {
        class: Some("V3"),
        service: None,
    };
    let refused = create_classed(uncleared.id, space.id, "Zu hoch", &sections, &above)
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 403);
    let refused = app::references::classes::set_class(uncleared.id, &format!("REQ-{}", open.id), "V3")
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 403);
    assert!(
        app::references::classes::set_class(lead.id, &format!("REQ-{}", open.id), "V3")
            .await
            .is_ok()
    );
    assert_eq!(
        show(uncleared.id, open.id, None).await.unwrap_err().status().as_u16(),
        404
    );
}

#[laravel::test]
async fn the_requester_reads_their_own_v3_ticket(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    let requester = join(&root).await;
    let space = create!(Space {
        team_id: team.id,
        name: "Hilfe",
        class: "V3"
    })
    .await
    .unwrap();
    laravel::db::query!(
        "INSERT INTO ticket_desks (space_id, name, open, created_at, updated_at) VALUES ({space.id}, 'Hilfe', true, now(), now())"
    )
    .statement()
    .await
    .unwrap();
    let ticket = app::bundles::tickets::open_ticket_classed(
        space.id,
        app::bundles::tickets::Requester::Account(requester.id),
        "Prüfungsdaten",
        "Matrikelnummer falsch.",
        app::bundles::tickets::Channel::Portal,
        &Asked {
            class: Some("V3"),
            service: None,
        },
    )
    .await
    .unwrap();
    assert!(
        app::bundles::tickets::visible_ticket(requester.id, ticket.id)
            .await
            .is_ok()
    );
    let refused = app::bundles::tickets::visible_ticket(lead.id, ticket.id)
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 404, "the team needs the V3 clearance");
    let pull = app::registry::command("tickets.pull").unwrap();
    let mut input = serde_json::Map::new();
    input.insert("space_id".to_owned(), json!(space.id));
    let refused = app::registry::execute(pull, lead.clone(), input.clone())
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 404, "{refused}");
    assert!(
        refused.to_string().contains("Kein freies Ticket"),
        "no V3 ticket to pull for the uncleared: {refused}"
    );
    clear_v3(&lead, &root, &team).await;
    assert!(app::bundles::tickets::visible_ticket(lead.id, ticket.id).await.is_ok());
    let pulled = app::registry::execute(pull, lead.clone(), input).await.unwrap();
    assert_eq!(
        pulled["ticket_id"],
        json!(ticket.id),
        "the cleared member pulls it: {pulled}"
    );
}

#[laravel::test]
async fn a_routed_ticket_takes_its_class_to_the_new_team(_app: Application) {
    let root = unit(None, "directorate").await;
    let first = unit(Some(&root), "team").await;
    let second = unit(Some(&root), "team2").await;
    let router = join(&root).await;
    give(&router, &root, &root, app::bundles::tickets::routing::TICKETS_ROUTE).await;
    clear_v3(&router, &root, &root).await;
    let requester = join(&root).await;
    let lead_first = join(&first).await;
    clear_v3(&lead_first, &root, &first).await;
    let lead_second = join(&second).await;
    let mut spaces = Vec::new();
    for (team, name) in [(&first, "Eins"), (&second, "Zwei")] {
        let space = create!(Space {
            team_id: team.id,
            name: name,
            class: "V3"
        })
        .await
        .unwrap();
        laravel::db::query!(
            "INSERT INTO ticket_desks (space_id, name, open, created_at, updated_at) VALUES ({space.id}, 'Hilfe', true, now(), now())"
        )
        .statement()
        .await
        .unwrap();
        spaces.push(space);
    }
    let ticket = app::bundles::tickets::open_ticket_classed(
        spaces[0].id,
        app::bundles::tickets::Requester::Account(requester.id),
        "Prüfungsdaten",
        "Matrikelnummer falsch.",
        app::bundles::tickets::Channel::Portal,
        &Asked {
            class: Some("V3"),
            service: None,
        },
    )
    .await
    .unwrap();
    assert!(
        app::bundles::tickets::visible_ticket(lead_first.id, ticket.id)
            .await
            .is_ok()
    );
    let route = app::registry::command("tickets.route").unwrap();
    let mut input = serde_json::Map::new();
    input.insert("ticket_id".to_owned(), json!(ticket.id));
    input.insert("to_space_id".to_owned(), json!(spaces[1].id));
    app::registry::execute(route, router.clone(), input).await.unwrap();
    let space: Option<i64> = laravel::db::query!(
        "SELECT space_id FROM artifact_classes WHERE artifact_prefix = 'TK' AND artifact_number = {ticket.id}"
    )
    .scalar()
    .await
    .unwrap();
    assert_eq!(space, Some(i64::try_from(spaces[1].id).unwrap()));
    let refused = app::bundles::tickets::visible_ticket(lead_second.id, ticket.id)
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 404, "the new team's clearance decides");
    clear_v3(&lead_second, &root, &second).await;
    assert!(
        app::bundles::tickets::visible_ticket(lead_second.id, ticket.id)
            .await
            .is_ok()
    );
}
