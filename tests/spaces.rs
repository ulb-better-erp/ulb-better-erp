//! Spaces (#10, BRD-05, CHT-08): one space per team with its services as
//! sections, slots that bundles fill, the spaces in the left navigation.
//! The pure rules are tested in `crates/core/src/space_tests.rs`; these
//! tests check that the commands (REST and MCP), the page and the shared
//! navigation prop apply them on the server. The fixture bundle
//! `demo-board` exists only in this test binary.

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{BundleEntry, Views, set_switch};
use app::spaces::{Space, SpaceSlot};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;
use ulb_core::space::Slot;

const BOARD: &str = "demo-board";

inventory::submit! {
    BundleEntry { key: BOARD, depends_on: &[], description: "Fixture of tests/spaces.rs" }
}
inventory::submit! {
    Views {
        bundle: BOARD,
        prefix: "/demo-board",
        routes: |route| {
            route.get("/spaces/{space_id}", async || "board");
        },
        params: &[],
    }
}
inventory::submit! {
    SpaceSlot { slot: Slot::Board, bundle: BOARD, path: "/demo-board/spaces/{space_id}" }
}

/// A central team, a department above it, and a team in an institute; a
/// manager and a plain member of the central team, a manager of the
/// department, a member of the institute team.
struct Org {
    department: OrgUnit,
    team: OrgUnit,
    institute_team: OrgUnit,
    head: User,
    lead: User,
    member: User,
    stranger: User,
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

/// A member of `unit`; with `manages` also the role "Leitung" for it (#9),
/// given the way the console's `org:join --manages` gives it.
async fn join(unit: &OrgUnit, manages: bool) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    if manages {
        app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, user.id, unit.id).await?;
    }
    Ok(user)
}

async fn org() -> laravel::Result<Org> {
    let top = kind("directorate", false, false).await?;
    let department_kind = kind("department", false, false).await?;
    let team_kind = kind("team", false, true).await?;
    let institute_kind = kind("institute", true, false).await?;
    let root = unit(None, &top, "Organisation").await?;
    let department = unit(Some(&root), &department_kind, "Department").await?;
    let team = unit(Some(&department), &team_kind, "Team Discovery").await?;
    let institute = unit(Some(&root), &institute_kind, "Institute").await?;
    let institute_team = unit(Some(&institute), &team_kind, "Institute team").await?;
    Ok(Org {
        head: join(&department, true).await?,
        lead: join(&team, true).await?,
        member: join(&team, false).await?,
        stranger: join(&institute_team, false).await?,
        department,
        team,
        institute_team,
    })
}

async fn space(team: &OrgUnit, name: &str, class: &str) -> laravel::Result<Space> {
    create!(Space {
        team_id: team.id,
        name: name,
        class: class
    })
    .await
}

// Owner and class ---------------------------------------------------------

#[laravel::test]
async fn a_manager_creates_the_space_of_a_team(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    app.post("/api/spaces")
        .acting_as(&org.lead)
        .json(json!({ "team_id": org.team.id, "name": "  Discovery  " }))
        .await
        .assert_created()
        .assert_json_fragment(
            json!({ "name": "Discovery", "class": "V2", "sections": [], "slots": [{ "slot": "board" }] }),
        );
    app.assert_database_has(
        "spaces",
        json!({ "team_id": org.team.id, "name": "Discovery", "class": "V2" }),
    )
    .await;
    // The level above manages everything below (central editing, #7).
    app.post("/api/spaces")
        .acting_as(&org.head)
        .json(json!({ "team_id": org.institute_team.id, "name": "Institut", "class": "V1" }))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn plain_members_and_other_units_create_no_space(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for user in [&org.member, &org.stranger] {
        app.post("/api/spaces")
            .acting_as(user)
            .json(json!({ "team_id": org.team.id, "name": "Discovery" }))
            .await
            .assert_forbidden();
    }
    app.post("/api/spaces")
        .acting_as(&org.lead)
        .json(json!({ "team_id": 999_999, "name": "Nowhere" }))
        .await
        .assert_not_found();
    app.assert_database_count("spaces", 0).await;
    Ok(())
}

#[laravel::test]
async fn a_space_belongs_to_a_team_and_a_team_has_one(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    app.post("/api/spaces")
        .acting_as(&org.head)
        .json(json!({ "team_id": org.department.id, "name": "Department" }))
        .await
        .assert_unprocessable()
        .assert_see("does not own services");
    space(&org.team, "Discovery", "V2").await?;
    app.post("/api/spaces")
        .acting_as(&org.lead)
        .json(json!({ "team_id": org.team.id, "name": "Second" }))
        .await
        .assert_unprocessable()
        .assert_see("has a space already");
    Ok(())
}

#[laravel::test]
async fn zone_n_refuses_v3_and_v4_spaces(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    for class in ["V3", "V4"] {
        app.post("/api/spaces")
            .acting_as(&org.lead)
            .json(json!({ "team_id": org.team.id, "name": "Forschung", "class": class }))
            .await
            .assert_unprocessable()
            .assert_see("not allowed in zone N");
    }
    app.post("/api/spaces")
        .acting_as(&org.lead)
        .json(json!({ "team_id": org.team.id, "name": "Forschung", "class": "V9" }))
        .await
        .assert_unprocessable();
    app.assert_database_count("spaces", 0).await;
    Ok(())
}

#[laravel::test]
async fn the_class_is_raised_never_lowered(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let open = space(&org.team, "Discovery", "V1").await?;
    let path = format!("/api/spaces/{}", open.id);
    app.patch(&path)
        .acting_as(&org.lead)
        .json(json!({ "class": "V2", "name": "Discovery-Team" }))
        .await
        .assert_ok()
        .assert_json_fragment(json!({ "class": "V2", "name": "Discovery-Team" }));
    app.patch(&path)
        .acting_as(&org.lead)
        .json(json!({ "class": "V1" }))
        .await
        .assert_unprocessable()
        .assert_see("never lowered");
    app.patch(&path)
        .acting_as(&org.lead)
        .json(json!({ "class": "V3" }))
        .await
        .assert_unprocessable();
    app.patch(&path)
        .acting_as(&org.member)
        .json(json!({ "name": "Mine" }))
        .await
        .assert_forbidden();
    app.patch(&path)
        .acting_as(&org.stranger)
        .json(json!({ "name": "Mine" }))
        .await
        .assert_not_found();
    app.assert_database_has(
        "spaces",
        json!({ "id": open.id, "name": "Discovery-Team", "class": "V2" }),
    )
    .await;
    Ok(())
}

// Visibility --------------------------------------------------------------

#[laravel::test]
async fn members_see_their_teams_space_and_other_institutes_do_not(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let central = space(&org.team, "Discovery", "V2").await?;
    let institute = space(&org.institute_team, "Institutsraum", "V2").await?;
    app.get("/api/spaces")
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_json_count(1)
        .assert_json_fragment(json!({ "id": central.id, "team": { "id": org.team.id, "name": "Team Discovery" } }));
    app.get(format!("/api/spaces/{}", institute.id))
        .acting_as(&org.member)
        .await
        .assert_not_found();
    app.get(format!("/api/spaces/{}", central.id))
        .acting_as(&org.stranger)
        .await
        .assert_not_found();
    // Without any unit a user sees no space.
    let loner = User::factory().create().await?;
    app.get("/api/spaces")
        .acting_as(&loner)
        .await
        .assert_ok()
        .assert_json_count(0);
    Ok(())
}

#[laravel::test]
async fn guests_get_nothing(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let central = space(&org.team, "Discovery", "V2").await?;
    app.get("/api/spaces").json(json!({})).await.assert_unauthorized();
    app.get(format!("/spaces/{}", central.id))
        .await
        .assert_redirect_to("/login");
    Ok(())
}

// Navigation and page -----------------------------------------------------

#[laravel::test]
async fn the_navigation_lists_the_users_spaces_by_name(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let zeta = space(&org.team, "Zeta", "V2").await?;
    let other_team = unit(Some(&org.department), &kind("team-2", false, true).await?, "Team 2").await?;
    let alpha = space(&other_team, "alpha", "V1").await?;
    let institute = space(&org.institute_team, "Institutsraum", "V2").await?;
    app.get("/")
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .equals(
            "spaces",
            json!([
                { "id": alpha.id, "name": "alpha" },
                { "id": zeta.id, "name": "Zeta" },
            ]),
        );
    app.get("/")
        .acting_as(&org.stranger)
        .await
        .assert_inertia()
        .equals("spaces", json!([{ "id": institute.id, "name": "Institutsraum" }]));
    Ok(())
}

#[laravel::test]
async fn the_space_page_shows_sections_and_slots(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let central = space(&org.team, "Discovery", "V2").await?;
    app.post(format!("/api/spaces/{}/sections", central.id))
        .acting_as(&org.lead)
        .json(json!({ "name": "Katalog" }))
        .await
        .assert_created();
    app.get(format!("/spaces/{}", central.id))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .component("spaces/Show")
        .equals("space.name", "Discovery")
        .equals("space.class", "V2")
        .equals("space.sections.0.name", "Katalog")
        // Slot order puts the board first; real bundles add their slots after it.
        .equals(
            "space.slots",
            json!([
                { "slot": "board", "href": format!("/demo-board/spaces/{}", central.id) },
                // The wiki bundle (#35) fills its slot.
                { "slot": "wiki", "href": format!("/wiki/spaces/{}", central.id) },
                // The real files bundle fills its slot too (#33).
                { "slot": "files", "href": format!("/files/spaces/{}", central.id) },
                // So does the chat bundle (#30).
                { "slot": "chat", "href": format!("/chat/spaces/{}", central.id) },
            ]),
        );
    app.get(format!("/spaces/{}", central.id))
        .acting_as(&org.stranger)
        .await
        .assert_not_found();
    app.get("/spaces/abc").acting_as(&org.member).await.assert_not_found();
    Ok(())
}

// Slots -------------------------------------------------------------------

#[laravel::test]
async fn a_slot_of_a_switched_off_bundle_is_hidden(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let central = space(&org.team, "Discovery", "V2").await?;
    let other = space(&org.institute_team, "Institutsraum", "V2").await?;
    // Only the fixture's slot; the real chat bundle fills its own (#30).
    let slots = |space: &Space, user: &User| {
        let request = app.get(format!("/api/spaces/{}", space.id)).acting_as(user);
        async move {
            let all = request.await.assert_ok().json()["slots"].clone();
            Value::Array(
                all.as_array()
                    .into_iter()
                    .flatten()
                    .filter(|slot| slot["slot"] == "board")
                    .cloned()
                    .collect(),
            )
        }
    };
    assert_eq!(slots(&central, &org.member).await.as_array().map(Vec::len), Some(1));

    set_switch(BOARD, central.id, false).await?;
    assert_eq!(slots(&central, &org.member).await, json!([]));
    app.get(format!("/demo-board/spaces/{}", central.id))
        .acting_as(&org.member)
        .await
        .assert_not_found();
    // Another space keeps its slot.
    assert_eq!(slots(&other, &org.stranger).await.as_array().map(Vec::len), Some(1));

    set_switch(BOARD, central.id, true).await?;
    set_switch(BOARD, ulb_core::registry::INSTANCE, false).await?;
    assert_eq!(slots(&central, &org.member).await, json!([]));
    assert_eq!(slots(&other, &org.stranger).await, json!([]));
    Ok(())
}

#[test]
fn every_registered_slot_is_valid() {
    assert_eq!(app::spaces::check(), Ok(()));
}

// Sections ----------------------------------------------------------------

#[laravel::test]
async fn managers_keep_the_sections_of_a_space(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let central = space(&org.team, "Discovery", "V2").await?;
    let base = format!("/api/spaces/{}/sections", central.id);
    let katalog: Value = app
        .post(&base)
        .acting_as(&org.lead)
        .json(json!({ "name": " Katalog " }))
        .await
        .assert_created()
        .assert_json_fragment(json!({ "name": "Katalog" }))
        .json();
    let id = katalog["id"].as_u64().unwrap_or_default();
    app.post(&base)
        .acting_as(&org.lead)
        .json(json!({ "name": "katalog" }))
        .await
        .assert_unprocessable()
        .assert_see("section");
    app.post(&base)
        .acting_as(&org.member)
        .json(json!({ "name": "Fernleihe" }))
        .await
        .assert_forbidden();
    app.patch(format!("{base}/{id}"))
        .acting_as(&org.lead)
        .json(json!({ "name": "Discovery-Katalog" }))
        .await
        .assert_ok()
        .assert_json_fragment(json!({ "name": "Discovery-Katalog" }));
    app.delete(format!("{base}/{id}"))
        .acting_as(&org.lead)
        .await
        .assert_ok();
    app.assert_database_count("space_sections", 0).await;
    Ok(())
}

#[laravel::test]
async fn a_section_is_reached_only_through_its_own_space(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let central = space(&org.team, "Discovery", "V2").await?;
    let other_team = unit(Some(&org.department), &kind("team-2", false, true).await?, "Team 2").await?;
    let other = space(&other_team, "Andere", "V2").await?;
    let section: Value = app
        .post(format!("/api/spaces/{}/sections", central.id))
        .acting_as(&org.lead)
        .json(json!({ "name": "Katalog" }))
        .await
        .assert_created()
        .json();
    let id = section["id"].as_u64().unwrap_or_default();
    // The head manages both teams, but the section lies in the first space.
    app.delete(format!("/api/spaces/{}/sections/{id}", other.id))
        .acting_as(&org.head)
        .await
        .assert_not_found();
    app.assert_database_count("space_sections", 1).await;
    Ok(())
}

// Organisation ------------------------------------------------------------

#[laravel::test]
async fn a_team_with_a_space_is_not_deleted(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let other_team = unit(Some(&org.department), &kind("team-2", false, true).await?, "Team 2").await?;
    space(&other_team, "Andere", "V2").await?;
    app.delete(format!("/api/org/units/{}", other_team.id))
        .acting_as(&org.head)
        .await
        .assert_status(409);
    Ok(())
}

// MCP ---------------------------------------------------------------------

#[laravel::test]
async fn mcp_answers_like_rest(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let central = space(&org.team, "Discovery", "V2").await?;
    let rest = app
        .get(format!("/api/spaces/{}", central.id))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .json();
    let call = |user: &User, arguments: Value| {
        app.post("/mcp")
            .acting_as(user)
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2026-07-28")
            .header("mcp-method", "tools/call")
            .header("mcp-name", "spaces.show")
            .json(json!({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {
                    "name": "spaces.show", "arguments": arguments,
                    "_meta": {
                        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                        "io.modelcontextprotocol/clientCapabilities": {},
                    },
                },
            }))
    };
    let body = call(&org.member, json!({ "space_id": central.id }))
        .await
        .assert_ok()
        .json();
    assert_eq!(body["result"]["structuredContent"], rest);
    let hidden = call(&org.stranger, json!({ "space_id": central.id }))
        .await
        .assert_ok()
        .json();
    assert_eq!(hidden["result"]["isError"], true);
    assert_eq!(hidden["result"]["structuredContent"]["status"], 404);
    Ok(())
}

// Console -----------------------------------------------------------------

#[laravel::test]
async fn operators_make_a_manager_and_a_space_from_the_console(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let user = User::factory().create().await?;
    app.command_args(["org:join", &user.email, "Team Discovery", "--manages"])
        .await
        .assert_successful();
    app.assert_database_has(
        "org_unit_members",
        json!({ "org_unit_id": org.team.id, "user_id": user.id }),
    )
    .await;
    app.assert_database_has(
        "role_assignments",
        json!({ "org_unit_id": org.team.id, "user_id": user.id }),
    )
    .await;
    app.command_args(["space:create", "Discovery", "--team", &org.team.id.to_string()])
        .await
        .assert_successful();
    app.assert_database_has("spaces", json!({ "team_id": org.team.id, "class": "V2" }))
        .await;
    // The core's rules hold on the console too.
    app.command_args(["space:create", "Zweiter", "--team", "Team Discovery"])
        .await
        .assert_failed();
    // `--keep`: a setup step accepts the space the team has already.
    app.command_args(["space:create", "Zweiter", "--team", "Team Discovery", "--keep"])
        .await
        .assert_successful()
        .assert_error_output_contains("keeps its space");
    app.assert_database_missing("spaces", json!({ "name": "Zweiter" }))
        .await;
    app.command_args(["space:create", "Forschung", "--team", "Institute team", "--class", "V3"])
        .await
        .assert_failed();
    app.command_args(["org:join", "nobody@example.test", "Team Discovery"])
        .await
        .assert_failed();
    app.command_args(["org:join", &user.email, "No such unit"])
        .await
        .assert_failed();
    Ok(())
}

/// REST and MCP refuse alike for every spaces command: a hidden space is
/// `404`, a visible space the caller does not manage is `403` on writes.
#[laravel::test]
async fn every_spaces_command_refuses_alike_on_both_doors(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let central = space(&org.team, "Discovery", "V2").await?;
    let section: Value = app
        .post(format!("/api/spaces/{}/sections", central.id))
        .acting_as(&org.lead)
        .json(json!({ "name": "Katalog" }))
        .await
        .assert_created()
        .json();
    let (s, x) = (central.id, section["id"].as_u64().unwrap_or_default());
    let cases: [(&str, Value, u16, u16); 6] = [
        ("spaces.show", json!({ "space_id": s }), 404, 200),
        ("spaces.store", json!({ "team_id": org.team.id, "name": "N" }), 403, 403),
        ("spaces.update", json!({ "space_id": s, "name": "N" }), 404, 403),
        ("spaces.sections.store", json!({ "space_id": s, "name": "N" }), 404, 403),
        (
            "spaces.sections.update",
            json!({ "space_id": s, "section_id": x, "name": "N" }),
            404,
            403,
        ),
        (
            "spaces.sections.destroy",
            json!({ "space_id": s, "section_id": x }),
            404,
            403,
        ),
    ];
    let names: Vec<&str> = app::registry::commands()
        .iter()
        .map(|command| command.name)
        .filter(|name| name.starts_with("spaces.") && *name != "spaces.index")
        .collect();
    let mut covered: Vec<&str> = cases.iter().map(|case| case.0).collect();
    covered.sort_unstable();
    assert_eq!(names, covered, "every spaces command needs a case here");
    for (name, input, stranger, member) in cases {
        let command = app::registry::command(name).expect("registered");
        for (user, expected) in [(&org.stranger, stranger), (&org.member, member)] {
            let rest = rest_status(&app, user, command, &input).await;
            let mcp = mcp_status(&app, user, name, &input).await;
            assert_eq!((rest, mcp), (expected, expected), "{name}");
        }
    }
    app.assert_database_has("space_sections", json!({ "id": x, "name": "Katalog" }))
        .await;
    Ok(())
}

async fn rest_status(app: &Application, user: &User, command: &app::registry::Command, input: &Value) -> u16 {
    use app::registry::Method;
    let mut rest = input.as_object().cloned().unwrap_or_default();
    let path =
        ulb_core::registry::path_params(command.path)
            .into_iter()
            .fold(command.path.to_owned(), |path, param| {
                let value = rest.remove(param).map(|value| value.to_string()).unwrap_or_default();
                path.replace(&format!("{{{param}}}"), &value)
            });
    let request = match command.method {
        Method::Get => app.get(path),
        Method::Delete => app.delete(path),
        Method::Post => app.post(path),
        Method::Put => app.put(path),
        Method::Patch => app.patch(path),
    };
    let request = request.acting_as(user).header("accept", "application/json");
    let response = if command.method.reads_query() {
        request.await
    } else {
        request.json(Value::Object(rest)).await
    };
    response.status().as_u16()
}

async fn mcp_status(app: &Application, user: &User, name: &str, arguments: &Value) -> u16 {
    let body: Value = app
        .post("/mcp")
        .acting_as(user)
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2026-07-28")
        .header("mcp-method", "tools/call")
        .header("mcp-name", name)
        .json(json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {
                "name": name, "arguments": arguments,
                "_meta": {
                    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                    "io.modelcontextprotocol/clientCapabilities": {},
                },
            },
        }))
        .await
        .assert_ok()
        .json();
    if body["result"]["isError"] == true {
        u16::try_from(
            body["result"]["structuredContent"]["status"]
                .as_u64()
                .unwrap_or_default(),
        )
        .unwrap_or_default()
    } else {
        200
    }
}
