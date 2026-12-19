//! Organisation units and institutes over REST (#7). Visibility rules are
//! decided in `okf/architecture/organisation.md`; the pure rules are tested
//! in `crates/core/src/org_tests.rs`, these tests check that every endpoint
//! applies them on the server. Every endpoint is a registry command (#119),
//! so the last section proves that MCP applies the same checks.

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember, OrgUnitShare};
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

mod doors;

/// A two-tier organisation: a central part and two institutes, with one
/// user in the root, one in a central team and one in each institute.
struct Org {
    team_kind: OrgUnitKind,
    institute_kind: OrgUnitKind,
    root: OrgUnit,
    team: OrgUnit,
    institute_1: OrgUnit,
    institute_1_team: OrgUnit,
    institute_2: OrgUnit,
    director: User,
    central: User,
    member_1: User,
    member_2: User,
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

async fn join(unit: &OrgUnit, manages: bool) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    if manages {
        create!(RoleAssignment {
            role_id: lead_role().await?.id,
            user_id: user.id,
            org_unit_id: unit.id
        })
        .await?;
    }
    Ok(user)
}

/// The role "Lead" with every declared key, owned by the root (#9); the
/// tests of #7 used a manager flag instead.
async fn lead_role() -> laravel::Result<Role> {
    if let Some(role) = Role::query().filter(Role::name.eq("Lead")).first().await? {
        return Ok(role);
    }
    let root = OrgUnit::query()
        .filter(OrgUnit::parent_id.is_null())
        .first()
        .await?
        .expect("a root unit");
    let role = create!(Role {
        org_unit_id: root.id,
        name: "Lead"
    })
    .await?;
    for entry in app::roles::permissions() {
        create!(RolePermission {
            role_id: role.id,
            permission: entry.key
        })
        .await?;
    }
    Ok(role)
}

/// A member who leads the unit: the role "Lead" for it.
async fn member(unit: &OrgUnit) -> laravel::Result<User> {
    join(unit, true).await
}

async fn org() -> laravel::Result<Org> {
    let top = kind("directorate", false, false).await?;
    let team_kind = kind("team", false, true).await?;
    let institute_kind = kind("institute", true, false).await?;
    let root = unit(None, &top, "Organisation").await?;
    let team = unit(Some(&root), &team_kind, "Team A").await?;
    let institute_1 = unit(Some(&root), &institute_kind, "Institute 1").await?;
    let institute_1_team = unit(Some(&institute_1), &team_kind, "Institute 1 team").await?;
    let institute_2 = unit(Some(&root), &institute_kind, "Institute 2").await?;
    Ok(Org {
        director: member(&root).await?,
        central: member(&team).await?,
        member_1: member(&institute_1).await?,
        member_2: member(&institute_2).await?,
        team_kind,
        institute_kind,
        root,
        team,
        institute_1,
        institute_1_team,
        institute_2,
    })
}

// Reading ----------------------------------------------------------------

#[laravel::test]
async fn guests_get_nothing(app: Application) -> laravel::Result<()> {
    app.get("/api/org/units").json(json!({})).await.assert_unauthorized();
    app.get("/api/org/kinds").json(json!({})).await.assert_unauthorized();
    Ok(())
}

#[laravel::test]
async fn every_signed_in_user_reads_the_organisation_chart_req_str_02_1_7bd3(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    app.get("/api/org/units")
        .acting_as(&org.member_1)
        .await
        .assert_ok()
        .assert_json_count(5);
    app.get("/api/org/kinds")
        .acting_as(&org.member_1)
        .await
        .assert_ok()
        .assert_json_count(3);
    app.get(format!("/api/org/units/{}", org.institute_2.id))
        .acting_as(&org.member_1)
        .await
        .assert_ok()
        .assert_json_fragment(json!({ "name": "Institute 2" }));
    Ok(())
}

// Creating ---------------------------------------------------------------

#[laravel::test]
async fn the_top_creates_units_anywhere(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    app.post("/api/org/units")
        .acting_as(&org.director)
        .json(json!({ "parent_id": org.institute_2.id, "kind_id": org.team_kind.id, "name": "Institute 2 team" }))
        .await
        .assert_created()
        .assert_json_fragment(json!({ "name": "Institute 2 team" }));
    app.assert_database_has(
        "org_units",
        json!({ "parent_id": org.institute_2.id, "name": "Institute 2 team" }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn an_institute_creates_units_only_inside_itself(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let body = |parent: u64| json!({ "parent_id": parent, "kind_id": org.team_kind.id, "name": "New team" });
    app.post("/api/org/units")
        .acting_as(&org.member_1)
        .json(body(org.institute_1.id))
        .await
        .assert_created();
    app.post("/api/org/units")
        .acting_as(&org.member_1)
        .json(body(org.institute_2.id))
        .await
        .assert_forbidden();
    app.post("/api/org/units")
        .acting_as(&org.member_1)
        .json(body(org.root.id))
        .await
        .assert_forbidden();
    app.post("/api/org/units")
        .acting_as(&org.central)
        .json(body(org.institute_1.id))
        .await
        .assert_forbidden();
    app.assert_database_count("org_units", 6).await;
    Ok(())
}

#[laravel::test]
async fn a_user_without_a_unit_edits_nothing(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let stranger = User::factory().create().await?;
    app.post("/api/org/units")
        .acting_as(&stranger)
        .json(json!({ "parent_id": org.team.id, "kind_id": org.team_kind.id, "name": "X" }))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn creating_validates_the_input(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    app.post("/api/org/units")
        .acting_as(&org.director)
        .json(json!({ "parent_id": org.root.id, "kind_id": 999_999, "name": "" }))
        .await
        .assert_invalid(&["kind_id", "name"]);
    app.post("/api/org/units")
        .acting_as(&org.director)
        .json(json!({ "parent_id": 999_999, "kind_id": org.team_kind.id, "name": "X" }))
        .await
        .assert_invalid(&["parent_id"]);
    Ok(())
}

#[laravel::test]
async fn plain_members_see_but_do_not_edit(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let plain = join(&org.institute_1, false).await?;
    let newcomer = User::factory().create().await?;
    app.post("/api/org/units")
        .acting_as(&plain)
        .json(json!({ "parent_id": org.institute_1.id, "kind_id": org.team_kind.id, "name": "X" }))
        .await
        .assert_forbidden();
    app.post(format!("/api/org/units/{}/members", org.institute_1.id))
        .acting_as(&plain)
        .json(json!({ "user_id": newcomer.id }))
        .await
        .assert_forbidden();
    app.post("/api/org/shares")
        .acting_as(&plain)
        .json(json!({ "from_unit_id": org.institute_1.id, "to_unit_id": org.institute_2.id }))
        .await
        .assert_forbidden();
    // Persons of other units need org.people.view, even below (RCH-02).
    app.get(format!("/api/org/units/{}/members", org.institute_1_team.id))
        .acting_as(&plain)
        .await
        .assert_not_found();
    app.get(format!("/api/org/units/{}/members", org.institute_1.id))
        .acting_as(&plain)
        .await
        .assert_ok();
    Ok(())
}

/// Security audit 2026-12-09: without `org.members.manage` an unknown
/// account id answers like a known one, so account ids cannot be probed
/// through the member commands (as `core.roles.assign` already does).
#[laravel::test]
async fn member_commands_do_not_reveal_whether_an_account_exists(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let plain = join(&org.institute_1, false).await?;
    let known = User::factory().create().await?;
    let unknown = known.id + 10_000;
    let members = format!("/api/org/units/{}/members", org.institute_1.id);
    for user_id in [known.id, unknown] {
        app.post(&members)
            .acting_as(&plain)
            .json(json!({ "user_id": user_id }))
            .await
            .assert_forbidden();
        app.delete(format!("{members}/{user_id}"))
            .acting_as(&plain)
            .await
            .assert_forbidden();
    }
    Ok(())
}

#[laravel::test]
async fn membership_gives_sight_never_rights(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let newcomer = User::factory().create().await?;
    // A `manages` field from the #7 API is ignored: rights come from roles.
    app.post(format!("/api/org/units/{}/members", org.institute_1_team.id))
        .acting_as(&org.member_1)
        .json(json!({ "user_id": newcomer.id, "manages": true }))
        .await
        .assert_created();
    app.post("/api/org/units")
        .acting_as(&newcomer)
        .json(json!({ "parent_id": org.institute_1_team.id, "kind_id": org.team_kind.id, "name": "X" }))
        .await
        .assert_forbidden();
    app.post(format!("/api/org/units/{}/members", org.institute_1_team.id))
        .acting_as(&newcomer)
        .json(json!({ "user_id": org.member_2.id }))
        .await
        .assert_forbidden();
    Ok(())
}

// Changing ---------------------------------------------------------------

#[laravel::test]
async fn units_are_renamed_and_moved_inside_the_managed_subtree(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    app.patch(format!("/api/org/units/{}", org.institute_1_team.id))
        .acting_as(&org.member_1)
        .json(json!({ "name": "Renamed" }))
        .await
        .assert_ok();
    app.assert_database_has(
        "org_units",
        json!({ "id": org.institute_1_team.id, "name": "Renamed", "parent_id": org.institute_1.id }),
    )
    .await;

    // Moving out of the institute needs the right on the target too.
    app.patch(format!("/api/org/units/{}", org.institute_1_team.id))
        .acting_as(&org.member_1)
        .json(json!({ "parent_id": org.institute_2.id }))
        .await
        .assert_forbidden();
    app.patch(format!("/api/org/units/{}", org.institute_1_team.id))
        .acting_as(&org.director)
        .json(json!({ "parent_id": org.institute_2.id }))
        .await
        .assert_ok();
    app.assert_database_has(
        "org_units",
        json!({ "id": org.institute_1_team.id, "parent_id": org.institute_2.id }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn a_move_never_breaks_the_tree(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    app.patch(format!("/api/org/units/{}", org.institute_1.id))
        .acting_as(&org.director)
        .json(json!({ "parent_id": org.institute_1_team.id }))
        .await
        .assert_unprocessable();
    app.patch(format!("/api/org/units/{}", org.root.id))
        .acting_as(&org.director)
        .json(json!({ "parent_id": org.team.id }))
        .await
        .assert_unprocessable();
    app.assert_database_has(
        "org_units",
        json!({ "id": org.institute_1.id, "parent_id": org.root.id }),
    )
    .await;
    Ok(())
}

#[laravel::test]
async fn foreign_units_cannot_be_changed(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    app.patch(format!("/api/org/units/{}", org.institute_2.id))
        .acting_as(&org.member_1)
        .json(json!({ "name": "Taken over" }))
        .await
        .assert_forbidden();
    app.delete(format!("/api/org/units/{}", org.institute_2.id))
        .acting_as(&org.member_1)
        .json(json!({}))
        .await
        .assert_forbidden();
    app.assert_database_has("org_units", json!({ "id": org.institute_2.id, "name": "Institute 2" }))
        .await;
    Ok(())
}

#[laravel::test]
async fn only_empty_leaves_are_deleted(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let url = |unit: &OrgUnit| format!("/api/org/units/{}", unit.id);
    app.delete(url(&org.institute_1))
        .acting_as(&org.director)
        .json(json!({}))
        .await
        .assert_status(409);
    app.delete(url(&org.team))
        .acting_as(&org.director)
        .json(json!({}))
        .await
        .assert_status(409);
    app.delete(url(&org.root))
        .acting_as(&org.director)
        .json(json!({}))
        .await
        .assert_unprocessable();
    create!(OrgUnitShare {
        from_unit_id: org.institute_1_team.id,
        to_unit_id: org.institute_2.id
    })
    .await?;
    app.delete(url(&org.institute_1_team))
        .acting_as(&org.member_1)
        .json(json!({}))
        .await
        .assert_status(409);
    OrgUnitShare::query().delete().await?;
    app.delete(url(&org.institute_1_team))
        .acting_as(&org.member_1)
        .json(json!({}))
        .await
        .assert_no_content();
    app.assert_database_missing("org_units", json!({ "id": org.institute_1_team.id }))
        .await;
    Ok(())
}

// Members and visibility ---------------------------------------------------

#[laravel::test]
async fn an_institute_sees_only_its_own_members_req_org_01_1_30ae(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let members = |unit: &OrgUnit| format!("/api/org/units/{}/members", unit.id);
    app.get(members(&org.institute_1))
        .acting_as(&org.member_1)
        .await
        .assert_ok()
        .assert_json_count(1);
    app.get(members(&org.institute_2))
        .acting_as(&org.member_1)
        .await
        .assert_not_found();
    app.get(members(&org.team))
        .acting_as(&org.member_1)
        .await
        .assert_not_found();
    app.get(members(&org.institute_1))
        .acting_as(&org.central)
        .await
        .assert_not_found();
    app.get(members(&org.institute_2))
        .acting_as(&org.director)
        .await
        .assert_ok()
        .assert_json_count(1);
    // The root's persons are not the team's business without the key.
    app.get(members(&org.root))
        .acting_as(&org.central)
        .await
        .assert_not_found();
    app.get(members(&org.root)).acting_as(&org.director).await.assert_ok();
    Ok(())
}

#[laravel::test]
async fn members_are_added_and_removed_decentrally_req_org_01_2_c94e(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let newcomer = User::factory().create().await?;
    let url = format!("/api/org/units/{}/members", org.institute_1_team.id);
    app.post(&url)
        .acting_as(&org.member_1)
        .json(json!({ "user_id": newcomer.id }))
        .await
        .assert_created();
    app.post(&url)
        .acting_as(&org.member_1)
        .json(json!({ "user_id": newcomer.id }))
        .await
        .assert_status(409);
    app.post(&url)
        .acting_as(&org.member_2)
        .json(json!({ "user_id": org.member_2.id }))
        .await
        .assert_forbidden();
    app.post(&url)
        .acting_as(&org.member_1)
        .json(json!({ "user_id": 999_999 }))
        .await
        .assert_invalid(&["user_id"]);
    app.assert_database_has(
        "org_unit_members",
        json!({ "org_unit_id": org.institute_1_team.id, "user_id": newcomer.id }),
    )
    .await;

    app.delete(format!("{url}/{}", newcomer.id))
        .acting_as(&org.member_1)
        .json(json!({}))
        .await
        .assert_no_content();
    app.assert_database_missing(
        "org_unit_members",
        json!({ "org_unit_id": org.institute_1_team.id, "user_id": newcomer.id }),
    )
    .await;
    app.delete(format!("{url}/{}", newcomer.id))
        .acting_as(&org.member_1)
        .json(json!({}))
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn a_release_opens_one_institute_to_another_until_revoked(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let members_2 = format!("/api/org/units/{}/members", org.institute_2.id);
    let release = json!({ "from_unit_id": org.institute_2.id, "to_unit_id": org.institute_1.id });

    app.post("/api/org/shares")
        .acting_as(&org.member_1)
        .json(release.clone())
        .await
        .assert_forbidden();
    let response = app
        .post("/api/org/shares")
        .acting_as(&org.member_2)
        .json(release.clone())
        .await;
    response.assert_created();
    let share_id = response.json()["id"].as_u64().expect("share id");

    app.get(&members_2)
        .acting_as(&org.member_1)
        .await
        .assert_ok()
        .assert_json_count(1);
    app.get(format!("/api/org/units/{}/members", org.institute_1.id))
        .acting_as(&org.member_2)
        .await
        .assert_not_found();
    app.get("/api/org/shares")
        .acting_as(&org.member_1)
        .await
        .assert_ok()
        .assert_json_count(1);
    app.get("/api/org/shares")
        .acting_as(&org.central)
        .await
        .assert_ok()
        .assert_json_count(0);

    app.delete(format!("/api/org/shares/{share_id}"))
        .acting_as(&org.member_1)
        .json(json!({}))
        .await
        .assert_forbidden();
    app.delete(format!("/api/org/shares/{share_id}"))
        .acting_as(&org.member_2)
        .json(json!({}))
        .await
        .assert_no_content();
    app.get(&members_2).acting_as(&org.member_1).await.assert_not_found();
    assert_eq!(OrgUnitShare::all().await?.len(), 0);
    Ok(())
}

// Levels -------------------------------------------------------------------

#[laravel::test]
async fn levels_are_data_and_only_the_top_adds_them_req_gen_01_2_5ace(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let level = json!({ "key": "working-group", "label": "Arbeitsgruppe", "isolated": false, "owns_services": true });
    app.post("/api/org/kinds")
        .acting_as(&org.member_1)
        .json(level.clone())
        .await
        .assert_forbidden();
    app.post("/api/org/kinds")
        .acting_as(&org.director)
        .json(level.clone())
        .await
        .assert_created();
    app.post("/api/org/kinds")
        .acting_as(&org.director)
        .json(level)
        .await
        .assert_invalid(&["key"]);
    app.post("/api/org/kinds")
        .acting_as(&org.director)
        .json(json!({ "key": "Bad Key", "label": "X", "isolated": false, "owns_services": false }))
        .await
        .assert_invalid(&["key"]);
    app.assert_database_has(
        "org_unit_kinds",
        json!({ "key": "working-group", "owns_services": true }),
    )
    .await;
    assert!(org.institute_kind.isolated);
    Ok(())
}

// Seed ---------------------------------------------------------------------

#[laravel::test]
async fn the_demo_seed_is_a_valid_two_tier_tree_and_runs_twice(app: Application) -> laravel::Result<()> {
    app.seed(app::org::organisation).await;
    app.seed(app::org::organisation).await;
    app.assert_database_count("org_units", 9).await;
    let tree = app::org::load_tree().await?;
    let institutes = OrgUnitKind::first_where(OrgUnitKind::key.eq("institute"))
        .await?
        .expect("institute level");
    assert!(institutes.isolated);
    let units = OrgUnit::all().await?;
    let id = |name: &str| {
        units
            .iter()
            .find(|unit| unit.name == name)
            .map(|unit| unit.id)
            .expect(name)
    };
    assert_eq!(tree.root(), Some(id("Direktion")));
    assert!(!tree.can_see(&[id("Team A.1")], id("Institut B")));
    assert!(tree.check_service_owner(id("Team 1.1.1")).is_ok());
    Ok(())
}

// Models round trip (okf/ops/testing.md: one repository test per model) ----

#[laravel::test]
async fn every_org_model_round_trips_through_postgres(_app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let kind = OrgUnitKind::find(org.team_kind.id).await?.expect("kind");
    assert_eq!(
        (kind.key.as_str(), kind.isolated, kind.owns_services),
        ("team", false, true)
    );
    assert_eq!(kind.created_at, org.team_kind.created_at);
    assert_eq!(kind.updated_at, org.team_kind.updated_at);

    let unit = OrgUnit::find(org.institute_1_team.id).await?.expect("unit");
    assert_eq!(
        (unit.parent_id, unit.kind_id, unit.name.as_str()),
        (Some(org.institute_1.id), org.team_kind.id, "Institute 1 team")
    );
    assert_eq!(unit.created_at, org.institute_1_team.created_at);
    assert_eq!(unit.updated_at, org.institute_1_team.updated_at);

    let membership = OrgUnitMember::first_where(OrgUnitMember::user_id.eq(org.member_1.id))
        .await?
        .expect("membership");
    assert_eq!(membership.org_unit_id, org.institute_1.id);
    assert!(membership.created_at <= membership.updated_at);

    let share = create!(OrgUnitShare {
        from_unit_id: org.institute_1.id,
        to_unit_id: org.institute_2.id
    })
    .await?;
    let loaded = OrgUnitShare::find(share.id).await?.expect("share");
    assert_eq!(
        (loaded.from_unit_id, loaded.to_unit_id),
        (org.institute_1.id, org.institute_2.id)
    );
    assert_eq!(
        (loaded.created_at, loaded.updated_at),
        (share.created_at, share.updated_at)
    );
    Ok(())
}

// Both doors (#119) ----------------------------------------------------------

/// A call of `command` through REST and one through MCP, each with its own
/// input (writes that succeed cannot run twice with the same input).
struct Twin {
    name: &'static str,
    rest: Value,
    mcp: Value,
    expected: u16,
}

fn twin(name: &'static str, input: Value, expected: u16) -> Twin {
    Twin {
        name,
        rest: input.clone(),
        mcp: input,
        expected,
    }
}

/// Every organisation command answers alike over REST and MCP: the same
/// status for reads, writes, `can_see` (404) and `can_manage` (403), and
/// the same body for reads. Every `org.*` command has at least one case.
#[laravel::test]
async fn rest_and_mcp_apply_the_same_checks(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let me = &org.member_1;
    let unit = |parent: u64, name: &str| json!({ "parent_id": parent, "kind_id": org.team_kind.id, "name": name });
    // A release member_1 must not see, and two of their own to delete.
    let foreign = create!(OrgUnitShare {
        from_unit_id: org.institute_2.id,
        to_unit_id: org.team.id
    })
    .await?;
    let own_1 = create!(OrgUnitShare {
        from_unit_id: org.institute_1.id,
        to_unit_id: org.root.id
    })
    .await?;
    let own_2 = create!(OrgUnitShare {
        from_unit_id: org.institute_1_team.id,
        to_unit_id: org.root.id
    })
    .await?;
    let leaving_1 = join(&org.institute_1, false).await?;
    let leaving_2 = join(&org.institute_1, false).await?;
    let joining_1 = User::factory().create().await?;
    let joining_2 = User::factory().create().await?;
    let kind = json!({ "key": "office", "label": "Office", "isolated": false, "owns_services": false });
    let cases = [
        twin("org.units.index", json!({}), 200),
        twin("org.kinds.index", json!({}), 200),
        twin("org.units.show", json!({ "org_unit": org.institute_2.id }), 200),
        twin("org.units.show", json!({ "org_unit": 999_999 }), 404),
        twin("org.members.index", json!({ "org_unit": org.institute_1.id }), 200),
        // can_see: another institute's members stay hidden.
        twin("org.members.index", json!({ "org_unit": org.institute_2.id }), 404),
        twin("org.shares.index", json!({}), 200),
        Twin {
            name: "org.units.store",
            rest: unit(org.institute_1.id, "New team"),
            mcp: unit(org.institute_1.id, "Newer team"),
            expected: 201,
        },
        // can_manage: no units outside the own institute.
        twin("org.units.store", unit(org.institute_2.id, "Foreign team"), 403),
        twin("org.units.store", json!({ "parent_id": org.institute_1.id }), 422),
        twin("org.kinds.store", kind, 403),
        twin(
            "org.units.update",
            json!({ "org_unit": org.institute_1_team.id, "name": "Renamed" }),
            200,
        ),
        twin(
            "org.units.update",
            json!({ "org_unit": org.institute_2.id, "name": "Mine" }),
            403,
        ),
        // A move below its own child would break the tree.
        twin(
            "org.units.update",
            json!({ "org_unit": org.institute_1.id, "parent_id": org.institute_1_team.id }),
            422,
        ),
        twin("org.units.destroy", json!({ "org_unit": org.institute_2.id }), 403),
        twin("org.units.destroy", json!({ "org_unit": org.institute_1.id }), 409),
        Twin {
            name: "org.members.store",
            rest: json!({ "org_unit": org.institute_1.id, "user_id": joining_1.id }),
            mcp: json!({ "org_unit": org.institute_1.id, "user_id": joining_2.id }),
            expected: 201,
        },
        twin(
            "org.members.store",
            json!({ "org_unit": org.institute_2.id, "user_id": joining_1.id }),
            403,
        ),
        Twin {
            name: "org.members.destroy",
            rest: json!({ "org_unit": org.institute_1.id, "user": leaving_1.id }),
            mcp: json!({ "org_unit": org.institute_1.id, "user": leaving_2.id }),
            expected: 204,
        },
        twin(
            "org.members.destroy",
            json!({ "org_unit": org.institute_2.id, "user": org.member_2.id }),
            403,
        ),
        Twin {
            name: "org.shares.store",
            rest: json!({ "from_unit_id": org.institute_1.id, "to_unit_id": org.institute_2.id }),
            mcp: json!({ "from_unit_id": org.institute_1.id, "to_unit_id": org.team.id }),
            expected: 201,
        },
        twin(
            "org.shares.store",
            json!({ "from_unit_id": org.institute_2.id, "to_unit_id": org.institute_1.id }),
            403,
        ),
        Twin {
            name: "org.shares.destroy",
            rest: json!({ "org_unit_share": own_1.id }),
            mcp: json!({ "org_unit_share": own_2.id }),
            expected: 204,
        },
        twin("org.shares.destroy", json!({ "org_unit_share": foreign.id }), 403),
    ];
    let mut covered = std::collections::BTreeSet::new();
    for case in cases {
        let name = case.name;
        let command = app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"));
        let (rest_status, rest_body) = doors::rest(&app, me, command, &case.rest).await;
        let (mcp_status, mcp_body) = doors::tool(&app, me, command, &case.mcp).await;
        assert_eq!(
            rest_status, case.expected,
            "{name} {} over REST: {rest_body}",
            case.rest
        );
        assert_eq!(mcp_status, case.expected, "{name} {} over MCP: {mcp_body}", case.mcp);
        if command.method == app::registry::Method::Get && case.expected < 300 {
            assert_eq!(rest_body, mcp_body, "{name} {}", case.rest);
        }
        if name == "org.shares.index" {
            let from: Vec<&Value> = rest_body
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| &s["from_unit_id"])
                .collect();
            assert!(
                !from.contains(&&json!(org.institute_2.id)),
                "can_see hides foreign releases: {rest_body}"
            );
        }
        covered.insert(name);
    }
    let all: std::collections::BTreeSet<&str> = app::registry::commands()
        .into_iter()
        .map(|command| command.name)
        .filter(|name| name.starts_with("org."))
        .collect();
    assert_eq!(covered, all, "every organisation command has a case on both doors");
    Ok(())
}

/// Both doors store the same text: REST trims strings and turns empty ones
/// into null in its input middleware; MCP input must be treated alike.
#[laravel::test]
async fn both_doors_trim_strings_alike(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let command = app::registry::command("org.units.store").expect("registered");
    let input = |name: &str| json!({ "parent_id": org.institute_1.id, "kind_id": org.team_kind.id, "name": name });
    let (status, body) = doors::rest(&app, &org.member_1, command, &input("  Rest team  ")).await;
    assert_eq!(status, 201, "{body}");
    let (status, body) = doors::tool(&app, &org.member_1, command, &input("  Mcp team  ")).await;
    assert_eq!(status, 201, "{body}");
    let names: Vec<String> = OrgUnit::all().await?.into_iter().map(|unit| unit.name).collect();
    assert!(names.contains(&"Rest team".to_owned()), "{names:?}");
    assert!(names.contains(&"Mcp team".to_owned()), "{names:?}");
    Ok(())
}
