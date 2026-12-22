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

mod proposed;
mod raised;

async fn unit(parent: Option<&OrgUnit>, key: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: false,
        owns_services: key.starts_with("team")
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
async fn a_v3_artefact_hides_from_whoever_lacks_the_v3_clearance_req_cls_02_9_4a9a(_app: Application) {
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
        class: "V2"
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

#[laravel::test]
async fn a_chat_space_carries_its_space_class_and_v3_needs_the_clearance_req_cls_02_5_e057(_app: Application) {
    let root = unit(None, "directorate").await;
    let other = unit(Some(&root), "team2").await;
    let team = unit(Some(&other), "team").await;
    let lead = join(&other).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, other.id)
        .await
        .unwrap();
    let member = join(&team).await;
    let store = app::registry::command("spaces.store").unwrap();
    let mut input = serde_json::Map::new();
    input.insert("team_id".to_owned(), json!(other.id));
    input.insert("name".to_owned(), json!("Austausch"));
    let plain = app::registry::execute(store, lead.clone(), input.clone())
        .await
        .unwrap();
    assert_eq!(plain["class"], "V2", "a new space without a class: {plain}");
    input.insert("team_id".to_owned(), json!(team.id));
    input.insert("name".to_owned(), json!("Prüfungsamt"));
    input.insert("class".to_owned(), json!("V3"));
    let secret = app::registry::execute(store, lead.clone(), input).await.unwrap();
    assert_eq!(secret["class"], "V3", "a space asked as V3 is stored as V3");
    let secret_id = secret["id"].as_u64().unwrap();
    let plain_id = plain["id"].as_u64().unwrap();
    // The chat of a space is read through the space: a V3 space needs the
    // V3 clearance on its team.
    let chat = app::registry::command("chat.timeline").unwrap();
    let mut read = serde_json::Map::new();
    read.insert("space_id".to_owned(), json!(secret_id));
    let refused = app::registry::execute(chat, member.clone(), read.clone())
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 404, "{refused}");
    assert!(app::registry::execute(chat, lead.clone(), read.clone()).await.is_ok());
    let seen: Vec<u64> = app::spaces::visible_spaces(member.id)
        .await
        .unwrap()
        .iter()
        .map(|space| space.id)
        .collect();
    assert_eq!(seen, [plain_id]);
    clear_v3(&member, &root, &team).await;
    assert!(app::registry::execute(chat, member.clone(), read).await.is_ok());
    // A wiki page lives in GitLab, cleared to V2: nothing above V2 even here.
    let refused = app::references::classes::check(
        &Asked {
            class: Some("V3"),
            service: None,
        },
        ulb_core::InformationClass::V2,
        app::bundles::wiki::CEILING,
    )
    .await
    .unwrap_err();
    assert_eq!(refused.status().as_u16(), 422);
}

#[laravel::test]
async fn the_mcp_door_leaves_out_artefacts_above_its_clearance_req_cls_02_11_0ce6(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V2"
    })
    .await
    .unwrap();
    let sections = json!([{ "key": "1", "heading": "Ziel", "text": "Titel merken." }]);
    let open = create_classed(lead.id, space.id, "Offen", &sections, &Asked::default())
        .await
        .unwrap();
    let above = Asked {
        class: Some("V3"),
        service: None,
    };
    let secret = create_classed(lead.id, space.id, "Mit Personendaten", &sections, &above)
        .await
        .unwrap();
    let show = app::registry::command("requirements.show").unwrap();
    let index = app::registry::command("requirements.index").unwrap();
    let input = |id: u64| {
        let mut input = serde_json::Map::new();
        input.insert("requirement_id".to_owned(), json!(id));
        input
    };
    // The person is cleared for V3; the MCP door only for V2.
    assert!(
        app::registry::execute(show, lead.clone(), input(secret.id))
            .await
            .is_ok()
    );
    let over_mcp = app::outbox::connections::answers::execute_over_mcp(show, lead.clone(), input(secret.id))
        .await
        .unwrap_err();
    assert_eq!(over_mcp.status().as_u16(), 404, "like a missing one: {over_mcp}");
    assert!(
        app::outbox::connections::answers::execute_over_mcp(show, lead.clone(), input(open.id))
            .await
            .is_ok()
    );
    let listed = app::outbox::connections::answers::execute_over_mcp(index, lead.clone(), serde_json::Map::new())
        .await
        .unwrap();
    let ids: Vec<u64> = listed["requirements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids, [open.id], "{listed}");
    let rest = app::registry::execute(index, lead.clone(), serde_json::Map::new())
        .await
        .unwrap();
    assert_eq!(rest["requirements"].as_array().unwrap().len(), 2);
}

#[laravel::test]
async fn search_and_palette_leave_out_artefacts_above_the_clearance_req_cls_02_10_3a4c(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    let member = join(&team).await;
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V2"
    })
    .await
    .unwrap();
    let sections = json!([{ "key": "1", "heading": "Ziel", "text": "Titel merken." }]);
    for (title, class) in [("Merkliste offen", None), ("Merkliste geheim", Some("V3"))] {
        let asked = Asked { class, service: None };
        create_classed(lead.id, space.id, title, &sections, &asked)
            .await
            .unwrap();
    }
    let titles = async |user: &User| {
        let mut titles: Vec<String> = app::registry::search::search(user, "Merkliste")
            .await
            .unwrap()
            .into_iter()
            .flat_map(|group| group.hits)
            .map(|hit| hit["title"].as_str().unwrap_or_default().to_owned())
            .collect();
        titles.sort();
        titles
    };
    assert_eq!(titles(&lead).await, ["Merkliste geheim", "Merkliste offen"]);
    assert_eq!(
        titles(&member).await,
        ["Merkliste offen"],
        "the palette and the search page share this"
    );
}

#[laravel::test]
async fn behind_the_mcp_door_a_v3_space_and_its_chat_are_hidden_until_the_door_is_cleared(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    let space = create!(Space {
        team_id: team.id,
        name: "Prüfungsamt",
        class: "V3"
    })
    .await
    .unwrap();
    let sections = json!([{ "key": "1", "heading": "Ziel", "text": "Titel merken." }]);
    let mcp = app::outbox::connections::answers::execute_over_mcp;
    let chat = app::registry::command("chat.timeline").unwrap();
    let spaces = app::registry::command("spaces.index").unwrap();
    let mut read = serde_json::Map::new();
    read.insert("space_id".to_owned(), json!(space.id));
    // The lead is cleared for V3; the door only for V2 (its default).
    assert!(app::registry::execute(chat, lead.clone(), read.clone()).await.is_ok());
    let refused = mcp(chat, lead.clone(), read.clone()).await.unwrap_err();
    assert_eq!(refused.status().as_u16(), 404, "{refused}");
    let listed = mcp(spaces, lead.clone(), serde_json::Map::new()).await.unwrap();
    assert_eq!(listed, json!([]), "the V3 space is no row behind the door");
    // A V2 requirement in a V2 space of the same team stays readable.
    let other = unit(Some(&team), "team-sub").await;
    let plain = create!(Space {
        team_id: other.id,
        name: "Offen",
        class: "V2"
    })
    .await
    .unwrap();
    let requirement = create_classed(lead.id, plain.id, "Offen", &sections, &Asked::default())
        .await
        .unwrap();
    let listed = mcp(spaces, lead.clone(), serde_json::Map::new()).await.unwrap();
    let names: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Offen"], "only the V2 space behind the door: {listed}");
    let secret = create_classed(
        lead.id,
        plain.id,
        "Geheim",
        &sections,
        &Asked {
            class: Some("V3"),
            service: None,
        },
    )
    .await
    .unwrap();
    let show = app::registry::command("requirements.show").unwrap();
    let input = |id: u64| {
        let mut input = serde_json::Map::new();
        input.insert("requirement_id".to_owned(), json!(id));
        input
    };
    assert!(mcp(show, lead.clone(), input(requirement.id)).await.is_ok());
    assert_eq!(
        mcp(show, lead.clone(), input(secret.id))
            .await
            .unwrap_err()
            .status()
            .as_u16(),
        404
    );
    // Cleared for V3, the door shows what the person may read.
    laravel::db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ('mcp-client', 'V3', now(), now())
         ON CONFLICT (kind) DO UPDATE SET cleared_up_to = 'V3'"
    )
    .statement()
    .await
    .unwrap();
    assert!(mcp(chat, lead.clone(), read).await.is_ok());
    assert!(mcp(show, lead.clone(), input(secret.id)).await.is_ok());
}

#[laravel::test]
async fn a_wiki_page_holds_nothing_above_v2_even_in_zone_v3(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    let space = create!(Space {
        team_id: team.id,
        name: "Wissen",
        class: "V2"
    })
    .await
    .unwrap();
    create!(app::bundles::gitlab_sync::models::GitLabGroupLink {
        org_unit_id: team.id,
        group_id: 11_u64,
        group_path: "ulb/team",
        level: "team"
    })
    .await
    .unwrap();
    let above = Asked {
        class: Some("V3"),
        service: None,
    };
    let refused = app::bundles::wiki::create_classed(lead.id, space.id, "Geheim", "Text.", &above)
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 422, "{refused}");
    assert!(refused.to_string().contains("nothing above V2"), "{refused}");
    let page = app::bundles::wiki::create_classed(lead.id, space.id, "Offen", "Text.", &Asked::default())
        .await
        .unwrap();
    let refused = app::references::classes::set_class(lead.id, &format!("WIKI-{}", page.id), "V3")
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 422);
    assert!(refused.to_string().contains("nothing above V2"), "{refused}");
}

#[laravel::test]
async fn everything_in_a_v3_space_is_v3_and_its_requester_is_held_behind_the_door(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    let requester = join(&root).await;
    let space = create!(Space {
        team_id: team.id,
        name: "Prüfungsamt",
        class: "V3"
    })
    .await
    .unwrap();
    // The default of a new artefact is at least its space's class.
    let sections = json!([{ "key": "1", "heading": "Ziel", "text": "Titel merken." }]);
    let made = create_classed(lead.id, space.id, "Akte", &sections, &Asked::default())
        .await
        .unwrap();
    assert_eq!(made.class.class, "V3");
    assert_eq!(made.class.default_class, "V3");
    // A wiki page holds nothing above V2: a V3 space has none.
    create!(app::bundles::gitlab_sync::models::GitLabGroupLink {
        org_unit_id: team.id,
        group_id: 12_u64,
        group_path: "ulb/amt",
        level: "team"
    })
    .await
    .unwrap();
    let refused = app::bundles::wiki::create_classed(lead.id, space.id, "Seite", "Text.", &Asked::default())
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 422, "{refused}");
    assert!(
        refused.to_string().contains("space: a V3 space"),
        "the space refuses, not the class: {refused}"
    );
    // The requester reads their own ticket, but not through a door cleared below the space.
    laravel::db::query!(
        "INSERT INTO ticket_desks (space_id, name, open, created_at, updated_at) VALUES ({space.id}, 'Geheimdesk', true, now(), now())"
    )
    .statement()
    .await
    .unwrap();
    let ticket = app::bundles::tickets::open_ticket(
        space.id,
        app::bundles::tickets::Requester::Account(requester.id),
        "Prüfungsdaten",
        "Matrikelnummer falsch.",
        app::bundles::tickets::Channel::Portal,
    )
    .await
    .unwrap();
    let show = app::registry::command("tickets.show").unwrap();
    let mut input = serde_json::Map::new();
    input.insert("ticket_id".to_owned(), json!(ticket.id));
    let direct = app::registry::execute(show, requester.clone(), input.clone())
        .await
        .unwrap();
    assert_eq!(direct["class"]["class"], "V3", "{direct}");
    let refused = app::outbox::connections::answers::execute_over_mcp(show, requester.clone(), input)
        .await
        .unwrap_err();
    assert_eq!(refused.status().as_u16(), 404, "{refused}");
    let mine = app::registry::command("tickets.mine").unwrap();
    let listed = app::outbox::connections::answers::execute_over_mcp(mine, requester.clone(), serde_json::Map::new())
        .await
        .unwrap();
    assert_eq!(listed["tickets"], json!([]), "{listed}");
}

/// Runs `name` for `user` with `input`, directly or over the MCP door.
async fn run(name: &str, user: &User, input: serde_json::Value, mcp: bool) -> laravel::Result<serde_json::Value> {
    let command = app::registry::command(name).unwrap();
    let input = input.as_object().cloned().unwrap_or_default();
    if mcp {
        app::outbox::connections::answers::execute_over_mcp(command, user.clone(), input).await
    } else {
        app::registry::execute(command, user.clone(), input).await
    }
}

#[laravel::test]
async fn a_space_raised_to_v3_makes_everything_in_it_v3(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    let writer = join(&team).await;
    give(&writer, &root, &team, app::bundles::requirements::WRITE).await;
    let requester = join(&root).await;
    let space = create!(Space {
        team_id: team.id,
        name: "Amt",
        class: "V2"
    })
    .await
    .unwrap();
    laravel::db::query!(
        "INSERT INTO ticket_desks (space_id, name, open, created_at, updated_at) VALUES ({space.id}, 'Geheimdesk', true, now(), now())"
    )
    .statement()
    .await
    .unwrap();
    let sections = json!([{ "key": "1", "heading": "Ziel", "text": "Titel merken." }]);
    let stored = create_classed(lead.id, space.id, "Akte", &sections, &Asked::default())
        .await
        .unwrap();
    let legacy = create_classed(lead.id, space.id, "Altakte", &sections, &Asked::default())
        .await
        .unwrap();
    // An artefact stored before classes existed has no class row.
    laravel::db::query!("DELETE FROM artifact_classes WHERE artifact_prefix = 'REQ' AND artifact_number = {legacy.id}")
        .statement()
        .await
        .unwrap();
    let ticket = app::bundles::tickets::open_ticket(
        space.id,
        app::bundles::tickets::Requester::Account(requester.id),
        "Pruefungsdaten",
        "Matrikelnummer falsch.",
        app::bundles::tickets::Channel::Portal,
    )
    .await
    .unwrap();
    assert!(
        show(writer.id, stored.id, None).await.is_ok(),
        "V2: the space's sight is enough"
    );
    run(
        "spaces.update",
        &lead,
        json!({ "space_id": space.id, "class": "V3" }),
        false,
    )
    .await
    .unwrap();
    for id in [stored.id, legacy.id] {
        assert_eq!(
            show(writer.id, id, None).await.unwrap_err().status().as_u16(),
            404,
            "everything in a V3 space needs the V3 clearance"
        );
        assert!(show(lead.id, id, None).await.is_ok());
    }
    // The requester reads their own ticket, but not behind a V2 door.
    let own = json!({ "ticket_id": ticket.id });
    assert!(run("tickets.show", &requester, own.clone(), false).await.is_ok());
    assert_eq!(
        run("tickets.show", &requester, own, true)
            .await
            .unwrap_err()
            .status()
            .as_u16(),
        404
    );
    let mine = run("tickets.mine", &requester, json!({}), true).await.unwrap();
    assert_eq!(mine["tickets"], json!([]), "{mine}");
    let found = run("search.index", &requester, json!({ "q": "Pruefungsdaten" }), true)
        .await
        .unwrap();
    assert!(!found.to_string().contains("Pruefungsdaten"), "{found}");
    let desks = run("tickets.desks.list", &requester, json!({}), true).await.unwrap();
    assert!(!desks.to_string().contains("Geheimdesk"), "{desks}");
    let desk_id: Option<i64> = laravel::db::query!("SELECT id FROM ticket_desks WHERE space_id = {space.id}")
        .scalar()
        .await
        .unwrap();
    let write = json!({ "desk_id": desk_id, "subject": "Neu", "body": "Text." });
    assert_eq!(
        run("tickets.store", &requester, write, true)
            .await
            .unwrap_err()
            .status()
            .as_u16(),
        404
    );
    // An intake into a V3 space stores V3 too.
    let intake = run(
        "requirements.intake.update",
        &lead,
        json!({ "space_id": space.id, "name": "Eingang", "open": true }),
        false,
    )
    .await
    .unwrap();
    let submitted = run(
        "requirements.submit",
        &requester,
        json!({ "intake_id": intake["id"], "title": "Wunsch", "sections": sections }),
        false,
    )
    .await
    .unwrap();
    let id = submitted["id"].as_u64().unwrap();
    assert_eq!(show(lead.id, id, None).await.unwrap().class.class, "V3");
}

#[laravel::test]
async fn a_space_with_wiki_pages_is_not_raised_to_v3(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    let space = create!(Space {
        team_id: team.id,
        name: "Wissen",
        class: "V2"
    })
    .await
    .unwrap();
    create!(app::bundles::gitlab_sync::models::GitLabGroupLink {
        org_unit_id: team.id,
        group_id: 13_u64,
        group_path: "ulb/wissen",
        level: "team"
    })
    .await
    .unwrap();
    app::bundles::wiki::create_classed(lead.id, space.id, "Seite", "Text.", &Asked::default())
        .await
        .unwrap();
    let refused = run(
        "spaces.update",
        &lead,
        json!({ "space_id": space.id, "class": "V3" }),
        false,
    )
    .await
    .unwrap_err();
    assert_eq!(refused.status().as_u16(), 422, "{refused}");
    assert!(refused.to_string().contains("no wiki pages"), "{refused}");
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
async fn nothing_above_v2_leaves_by_mail(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    let requester = join(&root).await;
    let space = create!(Space {
        team_id: team.id,
        name: "Amt",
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
    let mut tickets = Vec::new();
    for class in [None, Some("V3")] {
        let ticket = app::bundles::tickets::open_ticket_classed(
            space.id,
            app::bundles::tickets::Requester::Account(requester.id),
            "Anfrage",
            "Text.",
            app::bundles::tickets::Channel::Portal,
            &Asked { class, service: None },
        )
        .await
        .unwrap();
        tickets.push(ticket.id);
    }
    let sink = app::bundles::workflows::feedback_sink("TK").unwrap();
    for id in &tickets {
        (sink.run)(app::bundles::workflows::FeedbackCall {
            artifact: format!("TK-{id}"),
            text: "Erledigt.".to_owned(),
            actor_id: lead.id,
        })
        .await
        .unwrap();
    }
    let keys: Vec<String> = laravel::db::query!(
        "SELECT dedupe_key FROM outbox_entries WHERE dedupe_key LIKE 'ticket-feedback-%' ORDER BY id"
    )
    .select_as::<(String,)>()
    .await
    .unwrap()
    .into_iter()
    .map(|(key,)| key)
    .collect();
    let (first, last) = (tickets[0], tickets[1]);
    let answer: Option<i64> =
        laravel::db::query!("SELECT id FROM ticket_entries WHERE side = 'team' AND ticket_id = {first}")
            .scalar()
            .await
            .unwrap();
    assert_eq!(
        keys,
        [format!("ticket-feedback-{}", answer.unwrap())],
        "only the V2 ticket's answer is mailed"
    );
    // The V3 ticket still gets the answer in the platform.
    let answers: Option<i64> = laravel::db::query!(
        "SELECT count(*) FROM ticket_entries WHERE side = 'team' AND ticket_id IN ({first}, {last})"
    )
    .scalar()
    .await
    .unwrap();
    assert_eq!(answers, Some(2));
}
