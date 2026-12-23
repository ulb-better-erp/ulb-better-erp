//! Power that hangs on a role itself, not on one of its keys (#993): an
//! approval rule names the role whose holders approve. "Nobody hands out
//! more than they hold" compares keys and does not see it, so giving or
//! taking such a role needs `core.roles.assign` at the unit that set the
//! power up (`app::roles::PowerByRole`).

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry;
use app::spaces::Space;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

/// The tables of the roles themselves: a role's keys and who holds it.
const OWN_TABLES: [&str; 2] = ["role_assignments", "role_permissions"];

struct Org {
    admin: User,
    lead: User,
    member: User,
    other_lead: User,
    root: OrgUnit,
    team: OrgUnit,
    other_team: OrgUnit,
    space: Space,
}

async fn unit(parent: Option<&OrgUnit>, kind: &OrgUnitKind, name: &str) -> OrgUnit {
    create!(OrgUnit {
        parent_id: parent.map(|parent| parent.id),
        kind_id: kind.id,
        name: name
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

async fn lead_of(unit: &OrgUnit) -> User {
    let user = join(unit).await;
    let not_root_only = |entry: &app::roles::PermissionEntry| !entry.root_only;
    app::roles::give_root_role(app::roles::LEAD, not_root_only, user.id, unit.id)
        .await
        .unwrap();
    user
}

async fn org() -> Org {
    let kind = create!(OrgUnitKind {
        key: "ebene",
        label: "Ebene",
        isolated: false,
        owns_services: true
    })
    .await
    .unwrap();
    let root = unit(None, &kind, "Organisation").await;
    let department = unit(Some(&root), &kind, "Abteilung").await;
    let team = unit(Some(&department), &kind, "Team A").await;
    let other_team = unit(Some(&department), &kind, "Team B").await;
    let admin = join(&root).await;
    app::roles::give_root_role(app::roles::ADMINISTRATION, |_| true, admin.id, root.id)
        .await
        .unwrap();
    let space = create!(Space {
        team_id: team.id,
        name: "Raum A",
        class: "V2"
    })
    .await
    .unwrap();
    Org {
        lead: lead_of(&team).await,
        member: join(&team).await,
        other_lead: lead_of(&other_team).await,
        admin,
        root,
        team,
        other_team,
        space,
    }
}

async fn call(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let command = registry::command(name).unwrap_or_else(|| panic!("no command {name}"));
    doors::rest(app, user, command, input).await
}

async fn role(app: &Application, org: &Org, name: &str) -> u64 {
    let input = json!({ "org_unit_id": org.root.id, "name": name, "permissions": ["org.people.view"] });
    let (status, role) = call(app, &org.admin, "core.roles.store", &input).await;
    assert_eq!(status, 201, "{role}");
    role["id"].as_u64().unwrap()
}

async fn assign(app: &Application, by: &User, role: u64, to: &User, unit: &OrgUnit) -> (u16, Value) {
    let input = json!({ "role_id": role, "user_id": to.id, "org_unit_id": unit.id });
    call(app, by, "core.roles.assign", &input).await
}

/// Every table that names a role, besides the roles' own, declares where
/// its power is set up; a new one without a declaration would be handed
/// out by every local lead again.
#[laravel::test]
async fn every_table_that_names_a_role_declares_its_power(_app: Application) {
    let tables: String = db::transaction(async |tx| {
        tx.query(
            "SELECT string_agg(DISTINCT table_name::text, ',') FROM information_schema.columns \
             WHERE table_schema = current_schema() AND column_name LIKE '%role_id'",
        )
        .scalar::<String>()
        .await
    })
    .await
    .unwrap()
    .unwrap_or_default();
    let declared = app::roles::power_tables();
    let missing: Vec<&str> = tables
        .split(',')
        .filter(|table| !table.is_empty() && !OWN_TABLES.contains(table) && !declared.contains(table))
        .collect();
    assert!(tables.contains("approval_rules"), "the scan finds no table: {tables}");
    assert!(
        missing.is_empty(),
        "tables {missing:?} name a role: declare `PowerByRole` next to their code (#993)"
    );
}

/// A rule of every space is the root's: the lead of a team gives its role
/// to nobody, not to themselves and not to a member, and takes it from
/// nobody; the administration does both.
#[laravel::test]
async fn the_role_of_a_rule_of_every_space_is_given_and_taken_from_the_root(app: Application) {
    let org = org().await;
    let approving = role(&app, &org, "Datenschutz").await;
    let plain = role(&app, &org, "Mitarbeit").await;
    let rule = json!({ "role_id": approving, "artifact_type": "TK" });
    assert_eq!(call(&app, &org.admin, "approvals.rules.store", &rule).await.0, 201);

    for to in [&org.lead, &org.member] {
        let (status, body) = assign(&app, &org.lead, approving, to, &org.team).await;
        assert_eq!(status, 403, "{body}");
        // The same lead gives a role no rule names, as before.
        let (status, body) = assign(&app, &org.lead, plain, to, &org.team).await;
        assert_eq!(status, 201, "{body}");
    }
    let (status, given) = assign(&app, &org.admin, approving, &org.member, &org.team).await;
    assert_eq!(status, 201, "{given}");
    let taken = json!({ "assignment": given["id"] });
    let (status, body) = call(&app, &org.lead, "core.roles.revoke", &taken).await;
    assert_eq!(status, 403, "{body}");
    let (status, body) = call(&app, &org.admin, "core.roles.revoke", &taken).await;
    assert_eq!(status, 200, "{body}");
}

/// A rule of one space is its team's: that team's lead gives the role
/// there, and the rule changes nothing for the lead of another team.
#[laravel::test]
async fn the_role_of_a_rule_of_a_space_is_given_by_that_team(app: Application) {
    let org = org().await;
    let approving = role(&app, &org, "Fachprüfung").await;
    let rule = json!({ "role_id": approving, "artifact_type": "TK", "space": org.space.id });
    let (status, body) = call(&app, &org.admin, "approvals.rules.store", &rule).await;
    assert_eq!(status, 201, "{body}");

    let (status, body) = assign(&app, &org.lead, approving, &org.member, &org.team).await;
    assert_eq!(status, 201, "{body}");
    let (status, body) = assign(&app, &org.other_lead, approving, &org.other_lead, &org.other_team).await;
    assert_eq!(status, 201, "the rule of another team's space: {body}");
    // From above the team the role reaches the space: the administration
    // gives it there, the lead of the other team does not reach it at all.
    let department = OrgUnit::find(org.team.parent_id.unwrap()).await.unwrap().unwrap();
    let (status, body) = assign(&app, &org.admin, approving, &org.admin, &department).await;
    assert_eq!(status, 201, "{body}");
    let (status, body) = assign(&app, &org.other_lead, approving, &org.other_lead, &department).await;
    assert_ne!(status, 201, "{body}");
}

/// A rule of a space in an isolated institute: who gives its role from
/// above must stand above the institute. A lead who holds the scope only
/// through a neighbouring unit of the same domain does not see the
/// institute and appoints nobody for it.
#[laravel::test]
async fn the_role_of_a_rule_in_an_institute_is_not_given_from_beside_it(app: Application) {
    let org = org().await;
    let isolated = create!(OrgUnitKind {
        key: "institut",
        label: "Institut",
        isolated: true,
        owns_services: true
    })
    .await
    .unwrap();
    let institute = unit(Some(&org.team), &isolated, "Institut").await;
    let space = create!(Space {
        team_id: institute.id,
        name: "Raum Institut",
        class: "V2"
    })
    .await
    .unwrap();
    let approving = role(&app, &org, "Gutachten").await;
    let plain = role(&app, &org, "Mitarbeit").await;
    let rule = json!({ "role_id": approving, "artifact_type": "TK", "space": space.id });
    let (status, body) = call(&app, &org.admin, "approvals.rules.store", &rule).await;
    assert_eq!(status, 201, "{body}");

    // A member of team B who leads team A: the same domain, so the lead
    // holds there, but the institute below team A is out of their sight.
    let beside = join(&org.other_team).await;
    let not_root_only = |entry: &app::roles::PermissionEntry| !entry.root_only;
    app::roles::give_root_role(app::roles::LEAD, not_root_only, beside.id, org.team.id)
        .await
        .unwrap();
    let (status, body) = assign(&app, &beside, plain, &org.member, &org.team).await;
    assert_eq!(status, 201, "{body}");
    let (status, body) = assign(&app, &beside, approving, &org.member, &org.team).await;
    assert_eq!(status, 403, "{body}");
    // The lead who belongs to team A stands above the institute.
    let (status, body) = assign(&app, &org.lead, approving, &org.member, &org.team).await;
    assert_eq!(status, 201, "{body}");
}
