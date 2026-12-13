//! Bundle `approvals` (#44): every command of the bundle answers alike
//! through REST and MCP, writes included. Each write runs once per door on
//! its own data, so both doors must succeed; refusals are compared answer
//! for answer. Rights and rules per command are tested in
//! `tests/approvals.rs`.

mod doors;

use app::bundles::tickets::Ticket;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry;
use app::roles::Role;
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

const COMMANDS: [&str; 7] = [
    "approvals.approve",
    "approvals.methods.index",
    "approvals.methods.update",
    "approvals.rules.destroy",
    "approvals.rules.index",
    "approvals.rules.store",
    "approvals.show",
];

struct Org {
    admin: User,
    lead: User,
    member: User,
    leitung: u64,
    spaces: [u64; 2],
    tickets: [String; 2],
}

async fn unit(parent: Option<&OrgUnit>, key: &str, owns_services: bool) -> laravel::Result<OrgUnit> {
    let kind = create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: false,
        owns_services: owns_services
    })
    .await?;
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: key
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

async fn space(team: &OrgUnit, name: &str) -> laravel::Result<(u64, String)> {
    let space = create!(Space {
        team_id: team.id,
        name: name,
        class: "V2"
    })
    .await?;
    let ticket = create!(Ticket {
        space_id: space.id,
        requester_id: None,
        requester_email: Some("leser@example.org".to_owned()),
        subject: "Bitte freigeben",
        channel: "mail",
        status: "new"
    })
    .await?;
    Ok((space.id, format!("TK-{}", ticket.id)))
}

async fn org() -> laravel::Result<Org> {
    let root = unit(None, "directorate", false).await?;
    let team = unit(Some(&root), "team", true).await?;
    let other_team = unit(Some(&team), "subteam", true).await?;
    let admin = join(&root).await?;
    app::roles::give_root_role(app::roles::ADMINISTRATION, |_| true, admin.id, root.id).await?;
    let lead = join(&team).await?;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id).await?;
    let leitung = Role::first_where(Role::name.eq(app::roles::LEAD))
        .await?
        .or_abort(500)?
        .id;
    let (first, first_ticket) = space(&team, "Discovery").await?;
    let (second, second_ticket) = space(&other_team, "Katalog").await?;
    Ok(Org {
        member: join(&team).await?,
        admin,
        lead,
        leitung,
        spaces: [first, second],
        tickets: [first_ticket, second_ticket],
    })
}

/// The answer through REST (`door` 0) or MCP (`door` 1).
async fn call(app: &Application, door: usize, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let command = registry::command(name).unwrap_or_else(|| panic!("no command {name}"));
    if door == 0 {
        doors::rest(app, user, command, input).await
    } else {
        doors::tool(app, user, command, input).await
    }
}

#[laravel::test]
async fn every_command_answers_alike_through_rest_and_mcp(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let mut called = Vec::new();
    for door in 0..2 {
        let mut run = async |user: &User, name: &str, input: Value| {
            called.push(name.to_owned());
            call(&app, door, user, name, &input).await
        };
        let space = org.spaces[door];
        let (status, rule) = run(
            &org.admin,
            "approvals.rules.store",
            json!({ "role_id": org.leitung, "space": space }),
        )
        .await;
        assert_eq!(status, 201, "door {door}: {rule}");
        let (status, other) = run(
            &org.admin,
            "approvals.rules.store",
            json!({ "role_id": org.leitung, "artifact_type": "TK", "space": space }),
        )
        .await;
        assert_eq!(status, 201, "door {door}: {other}");
        let (status, body) = run(&org.member, "approvals.rules.index", json!({})).await;
        assert_eq!(status, 200, "door {door}: {body}");
        let (status, body) = run(&org.admin, "approvals.rules.destroy", json!({ "rule_id": other["id"] })).await;
        assert_eq!(status, 200, "door {door}: {body}");
        let method = ["daci", "raci"][door];
        let (status, body) = run(
            &org.admin,
            "approvals.methods.update",
            json!({ "artifact_type": "TK", "method": method }),
        )
        .await;
        assert_eq!((status, &body["method"]), (200, &json!(method)), "door {door}: {body}");
        let (status, body) = run(&org.member, "approvals.methods.index", json!({})).await;
        assert_eq!(status, 200, "door {door}: {body}");
        let artifact = &org.tickets[door];
        let (status, body) = run(&org.member, "approvals.show", json!({ "artifact": artifact })).await;
        assert_eq!((status, &body["approved"]), (200, &json!(false)), "door {door}: {body}");
        let (status, body) = run(&org.lead, "approvals.approve", json!({ "artifact": artifact })).await;
        assert_eq!((status, &body["approved"]), (200, &json!(true)), "door {door}: {body}");
    }
    called.sort();
    called.dedup();
    let mut all = COMMANDS.map(str::to_owned).to_vec();
    all.sort();
    assert_eq!(called, all, "every command ran on both doors");

    // Refusals answer alike: a member may not add rules or approve, a rule
    // exists already, an approved ticket has nothing left.
    for (user, name, input) in [
        (
            &org.member,
            "approvals.rules.store",
            json!({ "role_id": org.leitung, "space": org.spaces[0] }),
        ),
        (
            &org.admin,
            "approvals.rules.store",
            json!({ "role_id": org.leitung, "space": org.spaces[0] }),
        ),
        (&org.admin, "approvals.rules.store", json!({ "role_id": org.leitung })),
        (&org.member, "approvals.approve", json!({ "artifact": org.tickets[0] })),
        (&org.lead, "approvals.approve", json!({ "artifact": org.tickets[0] })),
        (&org.member, "approvals.show", json!({ "artifact": "TK-0" })),
        (&org.member, "approvals.rules.destroy", json!({ "rule_id": 999_999 })),
        (
            &org.member,
            "approvals.methods.update",
            json!({ "artifact_type": "TK", "method": "daci" }),
        ),
        (
            &org.admin,
            "approvals.methods.update",
            json!({ "artifact_type": "ORG", "method": "daci" }),
        ),
        (
            &org.admin,
            "approvals.rules.store",
            json!({ "role_id": org.leitung, "space": org.spaces[1], "part": "boss" }),
        ),
    ] {
        let (status, body) = call(&app, 0, user, name, &input).await;
        assert!(status >= 400, "{name}: {body}");
        let (mcp_status, mcp_body) = call(&app, 1, user, name, &input).await;
        assert_eq!(
            (status, &body["message"]),
            (mcp_status, &mcp_body["message"]),
            "{name} {input}"
        );
    }
    Ok(())
}

#[test]
fn the_list_names_every_command_of_the_bundle() {
    let mut registered: Vec<&str> = registry::commands()
        .iter()
        .filter(|command| command.bundle == "approvals")
        .map(|command| command.name)
        .collect();
    registered.sort_unstable();
    let mut listed = COMMANDS.to_vec();
    listed.sort_unstable();
    assert_eq!(registered, listed, "a new command joins COMMANDS and the parity test");
}
