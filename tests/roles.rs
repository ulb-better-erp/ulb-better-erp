//! Roles defined at run time and assigned per organisation unit (#9). The
//! pure rules are tested in `crates/core/src/roles_tests.rs`; these tests
//! check that every command applies them on the server, through REST and
//! MCP alike, and red-team privilege escalation across units and
//! institutes (`okf/architecture/roles.md`).

use app::events::log;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember, OrgUnitShare};
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;
use ulb_core::events::{Actor, GITLAB, NewEvent, PLATFORM};

mod doors;

const MANAGE: &str = "core.roles.manage";
const ASSIGN: &str = "core.roles.assign";
const PEOPLE: &str = "org.people.view";
/// Fixture permissions of this test binary only, so the administrator holds
/// more than a department head even before other parts declare theirs.
const SECRET: &str = "fixture.secret.read";
const ROOT_ONLY: &str = "fixture.root.only";

inventory::submit! {
    app::roles::PermissionEntry { key: SECRET, root_only: false, description: "Fixture of tests/roles.rs" }
}
// Fixture artifact type without an owning unit (#207): every account
// sees `RXT-1`.
inventory::submit! {
    app::references::ArtifactType {
        prefix: "RXT",
        bundle: ulb_core::registry::CORE,
        label: "Artefakt ohne Einheit",
        class: ulb_core::InformationClass::V2,
        resolve: |lookup| Box::pin(async move {
            Ok(lookup
                .numbers
                .into_iter()
                .filter(|number| *number == 1)
                .map(|number| {
                    let badge = app::references::Badge {
                        title: "Ohne Einheit".to_owned(),
                        summary: String::new(),
                        url: "/fixtures/rxt".to_owned(),
                        class: ulb_core::InformationClass::V2,
                        space: None,
                    };
                    (number, badge)
                })
                .collect())
        }),
    }
}
inventory::submit! {
    app::roles::PermissionEntry { key: ROOT_ONLY, root_only: true, description: "Fixture of tests/roles.rs" }
}

/// Root, a division with a department and a team, and two institutes.
struct Org {
    root: OrgUnit,
    division: OrgUnit,
    department: OrgUnit,
    team: OrgUnit,
    institute_1: OrgUnit,
    institute_1_team: OrgUnit,
    institute_2: OrgUnit,
    /// Administers the organisation (all keys at the root).
    admin: User,
    /// Manages and assigns roles in the department.
    head: User,
    /// Plain member of the team.
    worker: User,
    /// Manages and assigns roles in institute 1.
    institute_head: User,
    /// Plain member of institute 2.
    other: User,
    /// The role of `head` and `institute_head` (owned by the root).
    lead: Role,
}

async fn kind(key: &str, isolated: bool) -> laravel::Result<OrgUnitKind> {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: false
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

async fn member(unit: &OrgUnit) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    Ok(user)
}

async fn role(owner: &OrgUnit, name: &str, keys: &[&str]) -> laravel::Result<Role> {
    let role = create!(Role {
        org_unit_id: owner.id,
        name: name
    })
    .await?;
    for key in keys {
        create!(RolePermission {
            role_id: role.id,
            permission: *key
        })
        .await?;
    }
    Ok(role)
}

async fn give(role: &Role, user: &User, scope: &OrgUnit) -> laravel::Result<RoleAssignment> {
    create!(RoleAssignment {
        role_id: role.id,
        user_id: user.id,
        org_unit_id: scope.id
    })
    .await
}

fn all_keys() -> Vec<&'static str> {
    app::roles::permissions().iter().map(|entry| entry.key).collect()
}

async fn org() -> laravel::Result<Org> {
    let top = kind("directorate", false).await?;
    let division_kind = kind("division", false).await?;
    let team_kind = kind("team", false).await?;
    let institute_kind = kind("institute", true).await?;
    let root = unit(None, &top, "Organisation").await?;
    let division = unit(Some(&root), &division_kind, "Division").await?;
    let department = unit(Some(&division), &team_kind, "Department").await?;
    let team = unit(Some(&department), &team_kind, "Team").await?;
    let institute_1 = unit(Some(&root), &institute_kind, "Institute 1").await?;
    let institute_1_team = unit(Some(&institute_1), &team_kind, "Institute 1 team").await?;
    let institute_2 = unit(Some(&root), &institute_kind, "Institute 2").await?;
    let admin_role = role(&root, "Administration", &all_keys()).await?;
    let lead = role(&root, "Lead", &[MANAGE, ASSIGN, PEOPLE]).await?;
    let admin = member(&root).await?;
    give(&admin_role, &admin, &root).await?;
    let head = member(&department).await?;
    give(&lead, &head, &department).await?;
    let institute_head = member(&institute_1).await?;
    give(&lead, &institute_head, &institute_1).await?;
    Ok(Org {
        worker: member(&team).await?,
        other: member(&institute_2).await?,
        root,
        division,
        department,
        team,
        institute_1,
        institute_1_team,
        institute_2,
        admin,
        head,
        institute_head,
        lead,
    })
}

/// Which door a call goes through.
#[derive(Clone, Copy, Debug)]
enum Door {
    Rest,
    Mcp,
}

const DOORS: [Door; 2] = [Door::Rest, Door::Mcp];

/// Calls a command through one door (`tests/doors`); returns the REST
/// status (MCP maps its tool error back to it) and the body.
async fn call(app: &Application, door: Door, user: &User, name: &str, input: Value) -> (u16, Value) {
    let command = app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"));
    match door {
        Door::Rest => doors::rest(app, user, command, &input).await,
        Door::Mcp => doors::tool(app, user, command, &input).await,
    }
}

async fn assignments_of(user: &User) -> laravel::Result<u64> {
    RoleAssignment::query()
        .filter(RoleAssignment::user_id.eq(user.id))
        .count()
        .await
}

// Catalogue ------------------------------------------------------------------

#[test]
fn the_declared_permissions_form_a_catalogue() {
    let catalogue = app::roles::catalogue().expect("valid keys, none twice");
    assert!(catalogue.get(MANAGE).is_some());
    assert!(catalogue.get(ASSIGN).is_some());
    for entry in app::roles::permissions() {
        assert!(!entry.description.is_empty(), "{} needs a description", entry.key);
    }
}

#[laravel::test]
async fn every_signed_in_account_reads_permissions_and_visible_roles(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for door in DOORS {
        let (status, body) = call(&app, door, &org.worker, "core.permissions.index", json!({})).await;
        assert_eq!(status, 200, "{door:?} {body}");
        assert!(body.as_array().unwrap().iter().any(|p| p["key"] == MANAGE));
        let (status, body) = call(&app, door, &org.worker, "core.roles.index", json!({})).await;
        assert_eq!(status, 200, "{door:?}");
        let names: Vec<&str> = body
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r["name"].as_str())
            .collect();
        assert_eq!(names, ["Administration", "Lead"], "{door:?}");
    }
    app.get("/api/roles").json(json!({})).await.assert_unauthorized();
    Ok(())
}

#[laravel::test]
async fn an_institute_does_not_see_the_roles_of_another(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    role(&org.institute_1, "Institute 1 only", &[]).await?;
    for door in DOORS {
        let (_, body) = call(&app, door, &org.other, "core.roles.index", json!({})).await;
        let names: Vec<&str> = body
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r["name"].as_str())
            .collect();
        assert!(!names.contains(&"Institute 1 only"), "{door:?} {names:?}");
        let (_, body) = call(&app, door, &org.institute_head, "core.roles.index", json!({})).await;
        assert!(body.to_string().contains("Institute 1 only"), "{door:?}");
    }
    Ok(())
}

// Defining roles at run time -------------------------------------------------

#[laravel::test]
async fn roles_are_created_renamed_and_deleted_at_run_time_req_rch_01_1_2401(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for (index, door) in DOORS.into_iter().enumerate() {
        let name = format!("Moderation {index}");
        let (status, body) = call(
            &app,
            door,
            &org.head,
            "core.roles.store",
            json!({ "org_unit_id": org.department.id, "name": name, "permissions": [ASSIGN] }),
        )
        .await;
        assert_eq!(status, 201, "{door:?} {body}");
        let id = body["id"].as_u64().unwrap();
        assert_eq!(body["permissions"], json!([ASSIGN]));
        let (status, body) = call(
            &app,
            door,
            &org.head,
            "core.roles.update",
            json!({ "role": id, "name": format!("Moderation, renamed {index}"), "permissions": [] }),
        )
        .await;
        assert_eq!(status, 200, "{door:?} {body}");
        assert_eq!(body["permissions"], json!([]));
        app.assert_database_has(
            "roles",
            json!({ "id": id, "name": format!("Moderation, renamed {index}") }),
        )
        .await;
        let (status, _) = call(&app, door, &org.head, "core.roles.destroy", json!({ "role": id })).await;
        assert_eq!(status, 200, "{door:?}");
        app.assert_database_missing("roles", json!({ "id": id })).await;
    }
    Ok(())
}

#[laravel::test]
async fn role_input_is_checked(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for door in DOORS {
        for (input, expected) in [
            (
                json!({ "org_unit_id": org.root.id, "name": "a\u{7}b", "permissions": [] }),
                422,
            ),
            (
                json!({ "org_unit_id": org.root.id, "name": "x".repeat(101), "permissions": [] }),
                422,
            ),
            (
                json!({ "org_unit_id": org.root.id, "name": "", "permissions": [] }),
                422,
            ),
            (
                json!({ "org_unit_id": org.root.id, "name": "X", "permissions": ["org.invented"] }),
                422,
            ),
            (
                json!({ "org_unit_id": org.root.id, "name": "Lead", "permissions": [] }),
                409,
            ),
            (json!({ "org_unit_id": 999_999, "name": "X", "permissions": [] }), 404),
            (json!({ "org_unit_id": org.root.id, "name": "X" }), 422),
        ] {
            let (status, body) = call(&app, door, &org.admin, "core.roles.store", input.clone()).await;
            assert_eq!(status, expected, "{door:?} {input} {body}");
        }
        // Both doors trim the name alike (REST middleware or not).
        let (status, body) = call(
            &app,
            door,
            &org.admin,
            "core.roles.store",
            json!({ "org_unit_id": org.root.id, "name": format!("  Trimmed {door:?} "), "permissions": [] }),
        )
        .await;
        assert_eq!(
            (status, body["name"].clone()),
            (201, json!(format!("Trimmed {door:?}"))),
            "{door:?}"
        );
    }
    Ok(())
}

#[laravel::test]
async fn a_plain_member_defines_and_assigns_nothing(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for door in DOORS {
        let (status, _) = call(
            &app,
            door,
            &org.worker,
            "core.roles.store",
            json!({ "org_unit_id": org.team.id, "name": "Mine", "permissions": [] }),
        )
        .await;
        assert_eq!(status, 403, "{door:?}");
        let (status, _) = call(
            &app,
            door,
            &org.worker,
            "core.roles.assign",
            json!({ "role_id": org.lead.id, "user_id": org.worker.id, "org_unit_id": org.team.id }),
        )
        .await;
        assert_eq!(status, 403, "{door:?}");
    }
    assert_eq!(assignments_of(&org.worker).await?, 0);
    Ok(())
}

#[laravel::test]
async fn assigning_an_unknown_person_is_refused(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for door in DOORS {
        let (status, body) = call(
            &app,
            door,
            &org.admin,
            "core.roles.assign",
            json!({ "role_id": org.lead.id, "user_id": 999_999, "org_unit_id": org.team.id }),
        )
        .await;
        assert_eq!(status, 422, "{door:?} {body}");
        // Without the right, the caller learns nothing about the person.
        let (status, _) = call(
            &app,
            door,
            &org.worker,
            "core.roles.assign",
            json!({ "role_id": org.lead.id, "user_id": 999_999, "org_unit_id": org.team.id }),
        )
        .await;
        assert_eq!(status, 403, "{door:?}");
    }
    Ok(())
}

// Red team: escalation -------------------------------------------------------

#[laravel::test]
async fn nobody_creates_a_role_with_keys_they_do_not_hold(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for door in DOORS {
        let (status, body) = call(
            &app,
            door,
            &org.head,
            "core.roles.store",
            json!({ "org_unit_id": org.department.id, "name": "Secret", "permissions": [MANAGE, SECRET] }),
        )
        .await;
        assert_eq!(status, 403, "{door:?} {body}");
        // Root-only keys belong only to roles of the root, even for the
        // administrator.
        let (status, body) = call(
            &app,
            door,
            &org.admin,
            "core.roles.store",
            json!({ "org_unit_id": org.department.id, "name": "Root lite", "permissions": [ROOT_ONLY] }),
        )
        .await;
        assert_eq!(status, 422, "{door:?} {body}");
    }
    app.assert_database_missing("roles", json!({ "name": "Secret" })).await;
    app.assert_database_missing("roles", json!({ "name": "Root lite" }))
        .await;
    Ok(())
}

#[laravel::test]
async fn nobody_widens_a_role_they_only_partly_hold(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    // The head may manage roles but not assign; a role owned by the
    // department that they try to give the assign key.
    let narrow = role(&org.root, "Manage only", &[MANAGE]).await?;
    let user = member(&org.department).await?;
    give(&narrow, &user, &org.department).await?;
    let mine = role(&org.department, "Small", &[]).await?;
    for door in DOORS {
        let (status, body) = call(
            &app,
            door,
            &user,
            "core.roles.update",
            json!({ "role": mine.id, "permissions": [ASSIGN] }),
        )
        .await;
        assert_eq!(status, 403, "{door:?} {body}");
        // Nor change the role that gives them their own rights.
        let (status, _) = call(
            &app,
            door,
            &user,
            "core.roles.update",
            json!({ "role": narrow.id, "permissions": [MANAGE, ASSIGN] }),
        )
        .await;
        assert_eq!(status, 403, "{door:?}");
    }
    assert!(app::roles::permissions_of(mine.id).await?.is_empty());
    Ok(())
}

#[laravel::test]
async fn nobody_assigns_more_than_they_hold(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let admin_role = Role::query()
        .filter(Role::name.eq("Administration"))
        .first()
        .await?
        .unwrap();
    for door in DOORS {
        // The department head tries to make the worker (and themselves)
        // administrator of the team.
        for target in [&org.worker, &org.head] {
            let (status, body) = call(
                &app,
                door,
                &org.head,
                "core.roles.assign",
                json!({ "role_id": admin_role.id, "user_id": target.id, "org_unit_id": org.team.id }),
            )
            .await;
            assert_eq!(status, 403, "{door:?} {body}");
        }
    }
    assert_eq!(assignments_of(&org.worker).await?, 0);
    assert_eq!(assignments_of(&org.head).await?, 1);
    Ok(())
}

#[laravel::test]
async fn assigning_stays_inside_the_own_scope_req_rch_01_2_5a22(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let peer = member(&org.division).await?;
    for door in DOORS {
        // Allowed: the lead role for the team below.
        let (status, body) = call(
            &app,
            door,
            &org.head,
            "core.roles.assign",
            json!({ "role_id": org.lead.id, "user_id": org.worker.id, "org_unit_id": org.team.id }),
        )
        .await;
        let expected = if matches!(door, Door::Rest) { 201 } else { 409 };
        assert_eq!(status, expected, "{door:?} {body}");
        // Above the own scope.
        let (status, _) = call(
            &app,
            door,
            &org.head,
            "core.roles.assign",
            json!({ "role_id": org.lead.id, "user_id": peer.id, "org_unit_id": org.division.id }),
        )
        .await;
        assert_eq!(status, 403, "{door:?}");
    }
    Ok(())
}

#[laravel::test]
async fn an_institute_cannot_reach_another_institute_or_the_centre(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for door in DOORS {
        // Another institute is invisible: 404, so its existence leaks not.
        for (user, scope) in [(&org.other, &org.institute_2), (&org.worker, &org.team)] {
            let (status, body) = call(
                &app,
                door,
                &org.institute_head,
                "core.roles.assign",
                json!({ "role_id": org.lead.id, "user_id": user.id, "org_unit_id": scope.id }),
            )
            .await;
            assert_eq!(status, 404, "{door:?} {body}");
        }
        // The centre (the root) is visible to nobody below in an institute.
        let (status, _) = call(
            &app,
            door,
            &org.institute_head,
            "core.roles.store",
            json!({ "org_unit_id": org.root.id, "name": "Grab", "permissions": [] }),
        )
        .await;
        assert_eq!(status, 404, "{door:?}");
        // Inside the institute it works.
        let (status, body) = call(
            &app,
            door,
            &org.institute_head,
            "core.roles.store",
            json!({ "org_unit_id": org.institute_1_team.id, "name": format!("Team role {door:?}"), "permissions": [ASSIGN] }),
        )
        .await;
        assert_eq!(status, 201, "{door:?} {body}");
    }
    Ok(())
}

#[laravel::test]
async fn a_person_from_another_institute_cannot_be_given_a_role_here(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for door in DOORS {
        let (status, body) = call(
            &app,
            door,
            &org.admin,
            "core.roles.assign",
            json!({ "role_id": org.lead.id, "user_id": org.other.id, "org_unit_id": org.institute_1.id }),
        )
        .await;
        assert_eq!(status, 422, "{door:?} {body}");
    }
    assert_eq!(assignments_of(&org.other).await?, 0);
    Ok(())
}

#[laravel::test]
async fn a_role_of_an_institute_is_unusable_elsewhere(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let local = role(&org.institute_1, "Local", &[]).await?;
    for door in DOORS {
        let (status, body) = call(
            &app,
            door,
            &org.admin,
            "core.roles.assign",
            json!({ "role_id": local.id, "user_id": org.other.id, "org_unit_id": org.institute_2.id }),
        )
        .await;
        assert_eq!(status, 422, "{door:?} {body}");
    }
    Ok(())
}

#[laravel::test]
async fn a_lower_unit_cannot_strip_a_role_a_higher_one_gave(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let admin_role = Role::query()
        .filter(Role::name.eq("Administration"))
        .first()
        .await?
        .unwrap();
    let given = give(&admin_role, &org.worker, &org.team).await?;
    for door in DOORS {
        let (status, body) = call(
            &app,
            door,
            &org.head,
            "core.roles.revoke",
            json!({ "assignment": given.id }),
        )
        .await;
        assert_eq!(status, 403, "{door:?} {body}");
    }
    app.assert_database_has("role_assignments", json!({ "id": given.id }))
        .await;
    Ok(())
}

// Administrators -----------------------------------------------------------

#[laravel::test]
async fn the_last_administrator_stays(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let own = RoleAssignment::query()
        .filter(RoleAssignment::user_id.eq(org.admin.id))
        .first()
        .await?
        .unwrap();
    for door in DOORS {
        let (status, body) = call(
            &app,
            door,
            &org.admin,
            "core.roles.revoke",
            json!({ "assignment": own.id }),
        )
        .await;
        assert_eq!(status, 409, "{door:?} {body}");
        let (status, _) = call(
            &app,
            door,
            &org.admin,
            "core.roles.update",
            json!({ "role": own.role_id, "permissions": [ASSIGN] }),
        )
        .await;
        assert_eq!(status, 409, "{door:?}");
    }
    app.assert_database_has("role_assignments", json!({ "id": own.id }))
        .await;
    assert_eq!(app::roles::permissions_of(own.role_id).await?.len(), all_keys().len());
    // With a second administrator the first may step down.
    let second = member(&org.root).await?;
    let (status, body) = call(
        &app,
        Door::Rest,
        &org.admin,
        "core.roles.assign",
        json!({ "role_id": own.role_id, "user_id": second.id, "org_unit_id": org.root.id }),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    let (status, _) = call(
        &app,
        Door::Mcp,
        &org.admin,
        "core.roles.revoke",
        json!({ "assignment": own.id }),
    )
    .await;
    assert_eq!(status, 200);
    Ok(())
}

#[laravel::test]
async fn an_assigned_role_is_not_deleted(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for door in DOORS {
        let (status, _) = call(
            &app,
            door,
            &org.admin,
            "core.roles.destroy",
            json!({ "role": org.lead.id }),
        )
        .await;
        assert_eq!(status, 409, "{door:?}");
    }
    Ok(())
}

// Who sees assignments (RCH-02) ---------------------------------------------

#[laravel::test]
async fn assignments_are_shown_only_to_the_holder_and_to_who_assigns_there(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let viewer_role = role(&org.root, "Viewer", &[]).await?;
    give(&viewer_role, &org.worker, &org.team).await?;
    // Members of the division (the level above): one without a right, one
    // who may assign roles there but not see persons (RCH-02).
    let division_member = member(&org.division).await?;
    let division_head = member(&org.division).await?;
    let assign_only = role(&org.root, "Assign only", &[ASSIGN]).await?;
    give(&assign_only, &division_head, &org.division).await?;
    for door in DOORS {
        let (_, body) = call(&app, door, &division_member, "core.roles.assignments.index", json!({})).await;
        assert_eq!(body, json!([]), "{door:?}: the level above sees no persons");
        let (_, body) = call(&app, door, &division_head, "core.roles.assignments.index", json!({})).await;
        assert_eq!(
            body.as_array().unwrap().len(),
            1,
            "{door:?}: only the own assignment, no persons below"
        );
        assert_eq!(body[0]["user_id"], division_head.id);
        let (_, body) = call(&app, door, &org.worker, "core.roles.assignments.index", json!({})).await;
        assert_eq!(body.as_array().unwrap().len(), 1, "{door:?}: own assignment");
        let (_, body) = call(
            &app,
            door,
            &org.head,
            "core.roles.assignments.index",
            json!({ "org_unit_id": org.team.id }),
        )
        .await;
        assert_eq!(body.as_array().unwrap().len(), 1, "{door:?}: the head assigns there");
        assert_eq!(body[0]["user_id"], org.worker.id);
        assert_eq!(
            body[0]["user_name"],
            org.worker.name.as_str(),
            "{door:?}: with the person's name"
        );
        let (_, body) = call(
            &app,
            door,
            &org.institute_head,
            "core.roles.assignments.index",
            json!({}),
        )
        .await;
        assert!(
            body.as_array().unwrap().iter().all(|a| a["user_id"] != org.worker.id),
            "{door:?}: another institute sees no central persons"
        );
    }
    Ok(())
}

// Console ------------------------------------------------------------------

#[laravel::test]
async fn the_console_makes_the_first_administrator(app: Application) -> laravel::Result<()> {
    let kind = kind("directorate", false).await?;
    unit(None, &kind, "Organisation").await?;
    let user = User::factory().create().await?;
    app.command(&format!("roles:bootstrap {}", user.email))
        .await
        .assert_successful();
    // Idempotent.
    app.command(&format!("roles:bootstrap {}", user.email))
        .await
        .assert_successful();
    assert_eq!(assignments_of(&user).await?, 1);
    let tree = app::org::load_tree().await?;
    assert!(app::roles::actor(user.id).await?.administers(&tree));
    app.command("roles:bootstrap nobody@example.test")
        .await
        .assert_exit_code(1);
    Ok(())
}

#[laravel::test]
async fn the_console_needs_an_organisation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    app.command(&format!("roles:bootstrap {}", user.email))
        .await
        .assert_exit_code(1);
    let _ = (OrgUnit::query(), OrgUnitKind::query());
    Ok(())
}

// RCH-02: the level above sees no persons of the teams below -----------------

/// Every read command that shows persons: the input that asks for the
/// persons of a unit (`{unit}` is replaced by the unit id) and the account
/// IDs the answer names. A new GET command must be listed here or declare
/// `registry::ShowsNoPersons` next to itself, so nobody adds a view of
/// persons without the RCH-02 test.
const PERSON_VIEWS: &[(&str, &str, Persons)] = &[
    ("org.members.index", r#"{"org_unit": {unit}}"#, |body| {
        ids(body, &[], "id")
    }),
    ("core.roles.assignments.index", r#"{"org_unit_id": {unit}}"#, |body| {
        ids(body, &[], "user_id")
    }),
    // The history of the unit itself (`ORG-<id>`, visible to everyone
    // signed in): the worker changed it (#163).
    ("events.history", r#"{"reference": "ORG-{unit}"}"#, |body| {
        ids(body, &["events"], "actor")
    }),
];

/// The account IDs an answer names.
type Persons = fn(&Value) -> Vec<u64>;

/// The IDs under `key` of every item of the list at `path`; an object
/// under `key` gives its `id` (the actor of an event).
fn ids(body: &Value, path: &[&str], key: &str) -> Vec<u64> {
    let list = path.iter().fold(body, |value, step| &value[*step]);
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| match &item[key] {
            Value::Object(object) => object.get("id").and_then(Value::as_u64),
            other => other.as_u64(),
        })
        .collect()
}

/// Read commands that show no persons, each with the reason. Closed list:
/// a new command declares `registry::ShowsNoPersons` next to itself instead
/// (#279); lines move there when their file is edited anyway.
const WITHOUT_PERSONS: &[(&str, &str)] = &[
    (
        "chat.threads.show",
        "authors only to who sees the team's persons (tests/chat.rs `authors_are_named_only_to_who_sees_the_team`)",
    ),
    (
        "chat.timeline",
        "authors only to who sees the team's persons (tests/chat.rs `authors_are_named_only_to_who_sees_the_team`)",
    ),
    (
        "core.outbox.failed",
        "failed side effects, no payload or account ids (#152)",
    ),
    ("core.permissions.index", "permission keys only"),
    ("core.registry.show", "bundles, switches and commands"),
    ("core.roles.index", "role names and keys, no holders"),
    (
        "gitlab_sync.health",
        "the GitLab connection: URL, version, edition, problems (#18)",
    ),
    (
        "gitlab_sync.structure",
        "GitLab groups and projects with linked unit ids, no members (#18)",
    ),
    (
        "mail_gateway.appointments.index",
        "attendee addresses of platform appointments, no account ids; root-only key (#42)",
    ),
    (
        "mail_gateway.mailboxes.index",
        "function mailbox addresses and read state; root-only key (#41)",
    ),
    (
        "mail_gateway.messages.index",
        "senders of incoming mail, no account ids; root-only key (#41)",
    ),
    ("org.kinds.index", "levels of the organisation"),
    ("org.units.index", "the chart: unit names, visible to all (RCH-02 [D])"),
    ("org.units.show", "one unit of the chart"),
    ("org.shares.index", "releases between units"),
    (
        "references.resolve",
        "badges of artifacts; each type's resolver applies its own visibility, no person type yet",
    ),
    (
        "references.show",
        "one badge and its links; same resolvers as references.resolve",
    ),
    ("spaces.index", "spaces with team name and class, no members"),
    ("spaces.show", "a space with sections and slots, no members"),
    ("tickets.desks.list", "open desks: space id and the name requesters see"),
    (
        "tickets.list",
        "names only each ticket's requester, who wrote to the desk themselves; no team members",
    ),
    ("tickets.mine", "the caller's own requests"),
    (
        "tickets.text_blocks.list",
        "titles and templates of the space's text blocks; no persons",
    ),
    (
        "tickets.text_blocks.render",
        "fills in only the requester, whom the team sees on the ticket anyway; never a team member \
         (tests/tickets_handling.rs `text_blocks_are_filled_in_for_a_ticket`)",
    ),
    (
        "tickets.show",
        "the requester and team authors only to who sees the team's persons (tests/tickets.rs \
         `a_requester_writes_to_an_open_desk_and_the_team_answers`)",
    ),
    (
        "tickets.routing.show",
        "the holder and suggested persons only to who sees the team's persons (tests/ticket_routing.rs \
         `the_routing_view_shows_holder_targets_and_suggestions`)",
    ),
    (
        "v4.flags.index",
        "flagged artifact IDs and times; who flagged stays in the audit (#116)",
    ),
];

/// Read commands that name persons of a space rather than of a unit, so the
/// unit template above does not fit; each with the test that proves RCH-02.
const PERSONS_TESTED_ELSEWHERE: &[(&str, &str)] = &[
    (
        "bi_platform.dashboards.history",
        "tests/bi_platform.rs authors_are_named_only_to_who_sees_them",
    ),
    (
        "bi_platform.dashboards.show",
        "tests/bi_platform.rs authors_are_named_only_to_who_sees_them",
    ),
    (
        "approvals.show",
        "tests/approvals.rs approvers_are_named_only_to_who_sees_them",
    ),
    (
        "files.index",
        "tests/files.rs uploaders_are_named_only_to_who_sees_them",
    ),
    ("files.show", "tests/files.rs uploaders_are_named_only_to_who_sees_them"),
    (
        "stakeholder_portal.parties",
        "tests/stakeholder_portal.rs parties_are_named_only_to_who_sees_them",
    ),
    (
        "service_catalog.parties",
        "tests/service_parties.rs a_party_is_named_only_to_who_sees_them",
    ),
    (
        "service_catalog.feedback",
        "tests/service_feedback.rs asked_persons_are_named_only_to_the_drafts_editors",
    ),
    (
        "software_catalog.show",
        "tests/software_catalog_meta.rs stakeholders_are_named_only_to_who_sees_them",
    ),
    (
        "workflows.documents.show",
        "tests/workflow_engine.rs assignees_and_actors_are_named_only_to_who_sees_them",
    ),
];

#[test]
fn every_read_command_is_classified_for_persons() {
    for command in app::registry::commands()
        .into_iter()
        .filter(|c| c.method == app::registry::Method::Get)
    {
        let listed = PERSON_VIEWS.iter().any(|(name, _, _)| *name == command.name)
            || WITHOUT_PERSONS.iter().any(|(name, _)| *name == command.name)
            || PERSONS_TESTED_ELSEWHERE.iter().any(|(name, _)| *name == command.name)
            || app::registry::shows_no_persons()
                .iter()
                .any(|declared| declared.command == command.name);
        assert!(
            listed,
            "{} is a new read command: list it in PERSON_VIEWS (and it gets the RCH-02 test), in \
             PERSONS_TESTED_ELSEWHERE with its test, or declare \
             `inventory::submit! {{ registry::ShowsNoPersons {{ command, reason }} }}` next to it",
            command.name
        );
    }
}

#[test]
fn every_persons_declaration_names_a_read_command_with_a_reason() {
    let reads: Vec<&str> = app::registry::commands()
        .into_iter()
        .filter(|c| c.method == app::registry::Method::Get)
        .map(|c| c.name)
        .collect();
    for declared in app::registry::shows_no_persons() {
        assert!(
            reads.contains(&declared.command),
            "ShowsNoPersons names {}, which is no read command",
            declared.command
        );
        assert!(
            !declared.reason.trim().is_empty(),
            "{} gives no reason",
            declared.command
        );
        assert!(
            !WITHOUT_PERSONS.iter().any(|(name, _)| *name == declared.command),
            "{} is declared and still in WITHOUT_PERSONS; remove the line",
            declared.command
        );
    }
}

/// A division member with a role that may manage and assign roles there,
/// but without `org.people.view`.
async fn division_head(org: &Org) -> laravel::Result<User> {
    let user = member(&org.division).await?;
    let division_role = role(&org.root, "Dezernat", &[MANAGE, ASSIGN]).await?;
    give(&division_role, &user, &org.division).await?;
    Ok(user)
}

fn people_input(template: &str, unit: &OrgUnit) -> Value {
    serde_json::from_str(&template.replace("{unit}", &unit.id.to_string())).unwrap()
}

/// `person` renamed `unit`: an event in the history of `ORG-<unit>`.
async fn worker_changed(person: &User, unit: &OrgUnit) {
    let event = change(unit, Actor::Account(person.id), Some(json!({ "name": "Before" })));
    log::append(event).await.expect("database").expect("valid event");
}

/// A change of `ORG-<unit>` made on the platform.
fn change(unit: &OrgUnit, actor: Actor, before: Option<Value>) -> NewEvent {
    NewEvent {
        artifact: format!("ORG-{}", unit.id).parse().expect("valid ID"),
        actor,
        action: "name.changed".to_owned(),
        source: PLATFORM.to_owned(),
        occurred_at_ms: None,
        external_id: None,
        scope: None,
        before,
        after: Some(json!({ "name": unit.name })),
    }
}

#[laravel::test]
async fn the_division_sees_no_persons_of_the_teams_below_req_rch_02_1_f42e(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let division = division_head(&org).await?;
    let viewer_role = role(&org.root, "Viewer", &[]).await?;
    give(&viewer_role, &org.worker, &org.team).await?;
    for unit in [&org.department, &org.team] {
        worker_changed(&org.worker, unit).await;
    }
    for door in DOORS {
        for (name, template, persons) in PERSON_VIEWS {
            for unit in [&org.department, &org.team] {
                let (status, body) = call(&app, door, &division, name, people_input(template, unit)).await;
                assert!(
                    status == 404 || (status == 200 && persons(&body).is_empty()),
                    "{door:?} {name} unit {}: {status} {body}",
                    unit.name
                );
            }
            // The responsible head of the department sees them.
            let (status, body) = call(&app, door, &org.head, name, people_input(template, &org.team)).await;
            assert_eq!(status, 200, "{door:?} {name}");
            assert!(
                persons(&body).contains(&org.worker.id),
                "{door:?} {name}: the department head sees the team: {body}"
            );
        }
    }
    Ok(())
}

/// RCH-02 for the history (#163): an artifact everyone may read still
/// names its actors only to who sees them as persons; the others see that
/// a person acted. The platform itself and the viewer's own changes stay
/// named.
#[laravel::test]
async fn the_history_names_actors_only_to_who_sees_them(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let division = division_head(&org).await?;
    let colleague = member(&org.team).await?;
    let department_member = member(&org.department).await?;
    worker_changed(&org.worker, &org.team).await;
    log::append(change(&org.team, Actor::System, None))
        .await?
        .expect("valid event");
    let input = json!({ "reference": format!("ORG-{}", org.team.id) });
    for door in DOORS {
        for (viewer, sees) in [
            (&org.worker, true),
            (&colleague, true),
            (&org.head, true),
            (&org.admin, true),
            (&division, false),
            (&department_member, false),
            (&org.other, false),
        ] {
            let (status, body) = call(&app, door, viewer, "events.history", input.clone()).await;
            assert_eq!(status, 200, "{door:?} {}: {body}", viewer.name);
            let actors: Vec<&Value> = body["events"].as_array().unwrap().iter().map(|e| &e["actor"]).collect();
            let expected = if sees {
                json!({ "kind": "account", "id": org.worker.id })
            } else {
                json!({ "kind": "hidden" })
            };
            assert_eq!(
                actors,
                [&json!({ "kind": "system" }), &expected],
                "{door:?} {}",
                viewer.name
            );
        }
    }
    Ok(())
}

/// `name` of GitLab renamed `unit`: an external event in the history of
/// `ORG-<unit>` (#207).
async fn gitlab_changed(name: &str, unit: &OrgUnit) {
    let event = NewEvent {
        source: GITLAB.to_owned(),
        occurred_at_ms: Some(laravel::now().timestamp().as_millisecond() - 1_000),
        external_id: Some(format!("note-{name}-{}", unit.id)),
        ..change(
            unit,
            Actor::External(name.to_owned()),
            Some(json!({ "name": "Before GitLab" })),
        )
    };
    log::append(event).await.expect("database").expect("valid event");
}

/// RCH-02 for external actors (#207): a GitLab name of a team member is
/// named only to who sees the persons of the artifact's owning unit; once
/// the sync links it to the member's account, the account rule applies.
/// The division learns neither the name nor the account.
#[laravel::test]
async fn the_division_sees_no_external_name_of_a_team_member(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let division = division_head(&org).await?;
    let colleague = member(&org.team).await?;
    let department_member = member(&org.department).await?;
    gitlab_changed("jdoe", &org.team).await;
    let input = json!({ "reference": format!("ORG-{}", org.team.id) });
    let viewers = [
        (&org.worker, true),
        (&colleague, true),
        (&org.head, true),
        (&org.admin, true),
        (&division, false),
        (&department_member, false),
        (&org.other, false),
    ];
    for door in DOORS {
        for (viewer, sees) in viewers {
            let (status, body) = call(&app, door, viewer, "events.history", input.clone()).await;
            assert_eq!(status, 200, "{door:?} {}: {body}", viewer.name);
            let expected = if sees {
                json!({ "kind": "external", "name": "jdoe" })
            } else {
                json!({ "kind": "hidden" })
            };
            assert_eq!(body["events"][0]["actor"], expected, "{door:?} {}", viewer.name);
            assert!(
                !body.to_string().contains("jdoe") || sees,
                "{door:?} {}: {body}",
                viewer.name
            );
        }
    }
    // The sync links the GitLab name to the worker's account.
    log::identities::link(GITLAB, "jdoe", org.worker.id)
        .await?
        .expect("valid link");
    for door in DOORS {
        for (viewer, sees) in viewers {
            let (_, body) = call(&app, door, viewer, "events.history", input.clone()).await;
            let expected = if sees {
                json!({ "kind": "account", "id": org.worker.id })
            } else {
                json!({ "kind": "hidden" })
            };
            assert_eq!(body["events"][0]["actor"], expected, "{door:?} {}", viewer.name);
            assert!(!body.to_string().contains("jdoe"), "{door:?} {}: {body}", viewer.name);
        }
    }
    Ok(())
}

/// A link follows the person: linked to a member of another unit, the
/// team's colleague no longer sees who acted; the name of another source
/// is a different person and stays unlinked.
#[laravel::test]
async fn a_link_decides_by_the_linked_account(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let colleague = member(&org.team).await?;
    gitlab_changed("jdoe", &org.team).await;
    log::identities::link(GITLAB, "jdoe", org.other.id)
        .await?
        .expect("valid link");
    log::identities::link("other-git", "jdoe", org.worker.id)
        .await?
        .expect("valid link");
    let input = json!({ "reference": format!("ORG-{}", org.team.id) });
    for door in DOORS {
        let (_, body) = call(&app, door, &colleague, "events.history", input.clone()).await;
        assert_eq!(body["events"][0]["actor"], json!({ "kind": "hidden" }), "{door:?}");
        let (_, body) = call(&app, door, &org.other, "events.history", input.clone()).await;
        assert_eq!(
            body["events"][0]["actor"],
            json!({ "kind": "account", "id": org.other.id }),
            "{door:?}"
        );
    }
    // A new link replaces the old one.
    log::identities::link(GITLAB, "jdoe", org.worker.id)
        .await?
        .expect("valid link");
    let (_, body) = call(&app, Door::Rest, &colleague, "events.history", input).await;
    assert_eq!(
        body["events"][0]["actor"],
        json!({ "kind": "account", "id": org.worker.id })
    );
    Ok(())
}

#[laravel::test]
async fn a_link_needs_an_external_source_and_a_clean_name(_app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for (source, name) in [(PLATFORM, "jdoe"), ("Git Lab", "jdoe"), (GITLAB, " jdoe"), (GITLAB, "")] {
        assert!(
            log::identities::link(source, name, org.worker.id).await?.is_err(),
            "{source} {name:?}"
        );
    }
    assert_eq!(
        log::identities::linked(&[(GITLAB.to_owned(), "jdoe".to_owned())].into()).await?,
        Default::default()
    );
    Ok(())
}

/// An external name on an artifact without an owning unit is a person
/// without a unit: named only to holders of `org.people.view` at the root.
#[laravel::test]
async fn an_external_name_without_an_owning_unit_is_named_only_at_the_root(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    log::append(NewEvent {
        artifact: "RXT-1".parse().expect("valid ID"),
        actor: Actor::External("jdoe".to_owned()),
        action: "title.changed".to_owned(),
        source: GITLAB.to_owned(),
        occurred_at_ms: Some(laravel::now().timestamp().as_millisecond() - 1_000),
        external_id: None,
        scope: None,
        before: None,
        after: Some(json!({ "title": "A" })),
    })
    .await?
    .expect("valid event");
    let input = json!({ "reference": "RXT-1" });
    for door in DOORS {
        for (viewer, sees) in [(&org.admin, true), (&org.head, false), (&org.worker, false)] {
            let (status, body) = call(&app, door, viewer, "events.history", input.clone()).await;
            assert_eq!(status, 200, "{door:?} {}: {body}", viewer.name);
            let expected = if sees {
                json!({ "kind": "external", "name": "jdoe" })
            } else {
                json!({ "kind": "hidden" })
            };
            assert_eq!(body["events"][0]["actor"], expected, "{door:?} {}", viewer.name);
        }
    }
    Ok(())
}

/// A release shows the persons of the released unit to the receiving one,
/// in the history as in the member list.
#[laravel::test]
async fn a_release_names_the_actors_to_the_receiving_unit(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let reader = member(&org.institute_1_team).await?;
    worker_changed(&org.worker, &org.team).await;
    let input = json!({ "reference": format!("ORG-{}", org.team.id) });
    let (_, body) = call(&app, Door::Rest, &reader, "events.history", input.clone()).await;
    assert_eq!(body["events"][0]["actor"], json!({ "kind": "hidden" }));
    create!(OrgUnitShare {
        from_unit_id: org.department.id,
        to_unit_id: org.institute_1.id
    })
    .await?;
    for door in DOORS {
        let (_, body) = call(&app, door, &reader, "events.history", input.clone()).await;
        assert_eq!(body["events"][0]["actor"]["id"], json!(org.worker.id), "{door:?}");
    }
    Ok(())
}

#[laravel::test]
async fn the_division_cannot_give_itself_sight_of_persons(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let division = division_head(&org).await?;
    for door in DOORS {
        let (status, body) = call(
            &app,
            door,
            &division,
            "core.roles.store",
            json!({ "org_unit_id": org.division.id, "name": format!("Look {door:?}"), "permissions": [PEOPLE] }),
        )
        .await;
        assert_eq!(status, 403, "{door:?} {body}");
        let (status, _) = call(
            &app,
            door,
            &division,
            "core.roles.assign",
            json!({ "role_id": org.lead.id, "user_id": division.id, "org_unit_id": org.team.id }),
        )
        .await;
        assert_eq!(status, 403, "{door:?}");
    }
    Ok(())
}

// Organisation actions need keys (#7 manager flag replaced) -------------------

#[laravel::test]
async fn an_isolated_sub_unit_needs_its_own_key(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let institute_kind = OrgUnitKind::query()
        .filter(OrgUnitKind::key.eq("institute"))
        .first()
        .await?
        .unwrap();
    let team_kind = OrgUnitKind::query()
        .filter(OrgUnitKind::key.eq("team"))
        .first()
        .await?
        .unwrap();
    let builder = member(&org.department).await?;
    let units_only = role(&org.root, "Units", &["org.units.manage"]).await?;
    give(&units_only, &builder, &org.department).await?;
    for door in DOORS {
        let input = |kind: &OrgUnitKind, name: String| json!({ "parent_id": org.department.id, "kind_id": kind.id, "name": name });
        let (status, body) = call(
            &app,
            door,
            &builder,
            "org.units.store",
            input(&team_kind, format!("T {door:?}")),
        )
        .await;
        assert_eq!(status, 201, "{door:?} {body}");
        let (status, _) = call(
            &app,
            door,
            &builder,
            "org.units.store",
            input(&institute_kind, format!("Hidden {door:?}")),
        )
        .await;
        assert_eq!(status, 403, "{door:?}: an isolated unit would hide data from peers");
        let (status, _) = call(
            &app,
            door,
            &org.admin,
            "org.units.store",
            input(&institute_kind, format!("Allowed {door:?}")),
        )
        .await;
        assert_eq!(status, 201, "{door:?}");
        // Units only: no members, no releases.
        let (status, _) = call(
            &app,
            door,
            &builder,
            "org.members.store",
            json!({ "org_unit": org.team.id, "user_id": org.other.id }),
        )
        .await;
        assert_eq!(status, 403, "{door:?}");
    }
    Ok(())
}

#[laravel::test]
async fn removing_the_last_administrator_from_the_root_is_refused(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for door in DOORS {
        let (status, body) = call(
            &app,
            door,
            &org.admin,
            "org.members.destroy",
            json!({ "org_unit": org.root.id, "user": org.admin.id }),
        )
        .await;
        assert_eq!(status, 409, "{door:?} {body}");
    }
    app.assert_database_has(
        "org_unit_members",
        json!({ "org_unit_id": org.root.id, "user_id": org.admin.id }),
    )
    .await;
    Ok(())
}
