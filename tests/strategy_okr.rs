//! Bundle `strategy-okr`, slice #98 (STR-01, STR-03 to STR-06): strategy
//! and OKR per organisation unit, measures by the department head, the
//! release by the unit above. The chart of every test: the directorate
//! (root) with a division, a staff unit and an institute of its own; below
//! the division a department with a team, and a second department.

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

mod admission;
mod doors;

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

async fn unit(parent: &OrgUnit, name: &str) -> OrgUnit {
    create!(OrgUnit {
        parent_id: Some(parent.id),
        kind_id: parent.kind_id,
        name: name
    })
    .await
    .expect("unit")
}

async fn institute(parent: &OrgUnit, name: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: "institute",
        label: "Institut",
        isolated: true,
        owns_services: false
    })
    .await
    .expect("kind");
    create!(OrgUnit {
        parent_id: Some(parent.id),
        kind_id: kind.id,
        name: name
    })
    .await
    .expect("institute")
}

/// A new account, member of `unit`, with the role "Leitung" there if `head`.
async fn person(unit: &OrgUnit, head: bool) -> User {
    let user = User::factory().create().await.expect("account");
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await
    .expect("member");
    if head {
        app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, user.id, unit.id)
            .await
            .expect("role");
    }
    user
}

struct Org {
    root: OrgUnit,
    division: OrgUnit,
    staff: OrgUnit,
    department: OrgUnit,
    team: OrgUnit,
    director: User,
    division_head: User,
    staff_head: User,
    department_head: User,
    other_head: User,
    member: User,
    stranger: User,
}

async fn org() -> Org {
    let root = admission::root().await;
    let division = unit(&root, "Dezernat 1").await;
    let staff = unit(&root, "Stabsreferat Strategie").await;
    let department = unit(&division, "Abteilung 1.1").await;
    let team = unit(&department, "Team 1.1.1").await;
    let other = unit(&division, "Abteilung 1.2").await;
    let far = institute(&root, "Institut").await;
    Org {
        director: person(&root, true).await,
        division_head: person(&division, true).await,
        staff_head: person(&staff, true).await,
        department_head: person(&department, true).await,
        other_head: person(&other, true).await,
        member: person(&team, false).await,
        stranger: person(&far, true).await,
        root,
        division,
        staff,
        department,
        team,
    }
}

/// Both doors must answer a read alike.
async fn both(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    if rest.0 == 200 {
        assert_eq!(rest, mcp, "REST and MCP alike");
    } else {
        assert_eq!(rest.0, mcp.0, "REST and MCP alike: {rest:?} {mcp:?}");
    }
    rest
}

/// A write through REST, or through MCP when `mcp`.
async fn write(app: &Application, user: &User, name: &str, input: Value, mcp: bool) -> (u16, Value) {
    if mcp {
        doors::tool(app, user, command(name), &input).await
    } else {
        doors::rest(app, user, command(name), &input).await
    }
}

/// A refusal must look alike on both doors (nothing is written by either).
async fn refused_alike(app: &Application, user: &User, name: &str, input: Value) -> u16 {
    let rest = doors::rest(app, user, command(name), &input).await;
    let mcp = doors::tool(app, user, command(name), &input).await;
    assert_eq!(rest.0, mcp.0, "{name}: {rest:?} {mcp:?}");
    assert!(rest.0 >= 400, "{name} must be refused: {rest:?}");
    rest.0
}

async fn objective(app: &Application, user: &User, unit: &OrgUnit, title: &str, contributes_to: Option<u64>) -> u64 {
    let input = json!({ "unit_id": unit.id, "period": "2027", "title": title, "contributes_to": contributes_to });
    let (status, body) = write(app, user, "strategy_okr.objectives.store", input, false).await;
    assert_eq!(status, 201, "{body}");
    body["id"].as_u64().expect("id")
}

fn unit_of(overview: &Value, id: u64) -> Option<&Value> {
    overview["units"].as_array()?.iter().find(|unit| unit["id"] == id)
}

async fn overview(app: &Application, user: &User) -> Value {
    let (status, body) = both(app, user, "strategy_okr.index", &json!({ "period": "2027" })).await;
    assert_eq!(status, 200, "{body}");
    body
}

// req: STR-01.1, STR-03.1
#[laravel::test]
async fn the_strategy_breaks_down_into_objectives_with_key_results_per_unit(app: Application) {
    let org = org().await;
    // The directorate sets the strategy, the division and the department
    // contribute to the objective above them.
    let strategy = objective(&app, &org.director, &org.root, "Offene Wissenschaft stärken", None).await;
    let division = objective(
        &app,
        &org.division_head,
        &org.division,
        "Daten offen bereitstellen",
        Some(strategy),
    )
    .await;
    let department = objective(
        &app,
        &org.department_head,
        &org.department,
        "Katalog als Linked Data",
        Some(division),
    )
    .await;
    let input =
        json!({ "objective_id": department, "title": "Datensätze als RDF", "unit": "%", "baseline": 0, "target": 80 });
    let (status, body) = write(
        &app,
        &org.department_head,
        "strategy_okr.key_results.store",
        input,
        true,
    )
    .await;
    assert_eq!(status, 201, "{body}");
    let result = body["key_results"][0]["id"].as_u64().expect("key result");
    // A check-in of the value reached.
    let input = json!({ "key_result_id": result, "current": 20 });
    let (status, body) = write(
        &app,
        &org.department_head,
        "strategy_okr.key_results.update",
        input,
        false,
    )
    .await;
    assert_eq!(
        (status, body["key_results"][0]["progress"].clone()),
        (200, json!(25)),
        "{body}"
    );
    assert_eq!(body["progress"], 25);
    // The objective's progress is the mean of its key results.
    let second = json!({ "objective_id": department, "title": "Zweites Ergebnis", "baseline": 0, "target": 10 });
    let (status, body) = write(
        &app,
        &org.department_head,
        "strategy_okr.key_results.store",
        second,
        false,
    )
    .await;
    assert_eq!((status, body["progress"].clone()), (201, json!(12)), "{body}");
    // Everyone of the organisation reads the whole breakdown, a team member too.
    let read = overview(&app, &org.member).await;
    assert_eq!(read["label"], "2027");
    let shown = unit_of(&read, org.department.id).expect("department");
    assert_eq!(
        shown["objectives"][0]["contributes_to"]["reference"],
        format!("OKR-{division}")
    );
    assert_eq!(shown["objectives"][0]["key_results"][0]["current"], 20.0);
    assert_eq!(shown["may_write"], false);
    assert_eq!(
        unit_of(&read, org.root.id).expect("root")["release"]["state"],
        "strategy"
    );
    // Units are in the order of the chart: the root first, the team's department below its division.
    let order: Vec<u64> = read["units"]
        .as_array()
        .expect("units")
        .iter()
        .filter_map(|unit| unit["id"].as_u64())
        .collect();
    assert_eq!(order, [org.root.id, org.division.id, org.department.id]);
    // Another institute does not see the units, nor through the badges.
    let far = overview(&app, &org.stranger).await;
    assert!(unit_of(&far, org.department.id).is_none());
    let ids = json!({ "ids": format!("OKR-{department}") });
    let (_, badges) = both(&app, &org.stranger, "references.resolve", &ids).await;
    assert!(!badges.to_string().contains("Linked Data"), "{badges}");
    let (_, badges) = both(&app, &org.member, "references.resolve", &ids).await;
    assert!(badges.to_string().contains("Katalog als Linked Data"), "{badges}");
}

// req: STR-03.1
#[laravel::test]
async fn an_objective_contributes_only_upwards_and_only_its_units_head_writes_it(app: Application) {
    let org = org().await;
    let strategy = objective(&app, &org.director, &org.root, "Strategie", None).await;
    let department = objective(&app, &org.department_head, &org.department, "Abteilungsziel", None).await;
    // Downwards, sideways or into another period is refused alike on both doors.
    let downwards = json!({ "unit_id": org.division.id, "period": "2027", "title": "x", "contributes_to": department });
    assert_eq!(
        refused_alike(&app, &org.division_head, "strategy_okr.objectives.store", downwards).await,
        422
    );
    let sideways = json!({ "unit_id": org.team.id, "period": "2028", "title": "x", "contributes_to": strategy });
    assert_eq!(
        refused_alike(&app, &org.department_head, "strategy_okr.objectives.store", sideways).await,
        422
    );
    let sibling = json!({ "unit_id": org.division.id, "period": "2027", "title": "x", "contributes_to": 999_999 });
    assert_eq!(
        refused_alike(&app, &org.division_head, "strategy_okr.objectives.store", sibling).await,
        422
    );
    // A team member without the key, and the head of a sibling department, may not write.
    let input = json!({ "unit_id": org.department.id, "period": "2027", "title": "x" });
    assert_eq!(
        refused_alike(&app, &org.member, "strategy_okr.objectives.store", input.clone()).await,
        403
    );
    assert_eq!(
        refused_alike(&app, &org.other_head, "strategy_okr.objectives.store", input).await,
        403
    );
    let change = json!({ "objective_id": department, "title": "y" });
    assert_eq!(
        refused_alike(&app, &org.member, "strategy_okr.objectives.update", change).await,
        403
    );
    // Another institute does not learn that the objective exists.
    let change = json!({ "objective_id": department, "title": "y" });
    assert_eq!(
        refused_alike(&app, &org.stranger, "strategy_okr.objectives.update", change).await,
        404
    );
    let missing = json!({ "objective_id": 999_999, "title": "y" });
    assert_eq!(
        refused_alike(&app, &org.stranger, "strategy_okr.objectives.update", missing).await,
        404
    );
    // The division above writes the department's objectives too (measures arise between them, STR-03).
    let change = json!({ "objective_id": department, "title": "Gemeinsam geschärft", "contributes_to": strategy });
    let (status, body) = write(&app, &org.division_head, "strategy_okr.objectives.update", change, true).await;
    assert_eq!(
        (status, body["title"].clone()),
        (200, json!("Gemeinsam geschärft")),
        "{body}"
    );
    assert_eq!(body["contributes_to"]["id"], strategy);
    let clear = json!({ "objective_id": department, "contributes_to": null });
    let (status, body) = write(
        &app,
        &org.department_head,
        "strategy_okr.objectives.update",
        clear,
        false,
    )
    .await;
    assert_eq!((status, body["contributes_to"].clone()), (200, Value::Null), "{body}");
}

// req: STR-04.1
#[laravel::test]
async fn the_department_head_derives_measures_below_an_objective(app: Application) {
    let org = org().await;
    let department = objective(
        &app,
        &org.department_head,
        &org.department,
        "Katalog modernisieren",
        None,
    )
    .await;
    let input = json!({ "objective_id": department, "title": "Altdaten migrieren", "description": "Siehe WI-12" });
    let (status, body) = write(&app, &org.department_head, "strategy_okr.measures.store", input, true).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["measures"][0]["title"], "Altdaten migrieren");
    let measure = body["measures"][0]["id"].as_u64().expect("measure");
    // Not the team: measures come from the head breaking the work down.
    let input = json!({ "objective_id": department, "title": "Vom Team" });
    assert_eq!(
        refused_alike(&app, &org.member, "strategy_okr.measures.store", input).await,
        403
    );
    assert_eq!(
        refused_alike(
            &app,
            &org.member,
            "strategy_okr.measures.destroy",
            json!({ "measure_id": measure })
        )
        .await,
        403
    );
    let (status, body) = write(
        &app,
        &org.department_head,
        "strategy_okr.measures.destroy",
        json!({ "measure_id": measure }),
        false,
    )
    .await;
    assert_eq!((status, body["measures"].clone()), (200, json!([])), "{body}");
}

// req: STR-05.1
#[laravel::test]
async fn a_staff_unit_keeps_objectives_of_its_own(app: Application) {
    let org = org().await;
    let own = objective(&app, &org.staff_head, &org.staff, "Strategieprozess moderieren", None).await;
    let read = overview(&app, &org.member).await;
    let staff = unit_of(&read, org.staff.id).expect("staff unit");
    assert_eq!(staff["objectives"][0]["id"], own);
    assert_eq!(staff["objectives"][0]["contributes_to"], Value::Null);
    // Its own objectives are released by the directorate above it.
    assert_eq!(staff["release"]["state"], "pending");
    let release = json!({ "unit_id": org.staff.id, "period": "2027" });
    let (status, body) = write(&app, &org.director, "strategy_okr.releases.store", release, true).await;
    assert_eq!(status, 201, "{body}");
}

// req: STR-06.1
#[laravel::test]
async fn the_division_releases_the_department_okr_and_a_change_takes_it_back(app: Application) {
    let org = org().await;
    let department = objective(&app, &org.department_head, &org.department, "Abteilungsziel", None).await;
    let input = json!({ "objective_id": department, "title": "Quote", "baseline": 10, "target": 50 });
    let (_, body) = write(
        &app,
        &org.department_head,
        "strategy_okr.key_results.store",
        input,
        false,
    )
    .await;
    let result = body["key_results"][0]["id"].as_u64().expect("key result");
    let release = json!({ "unit_id": org.department.id, "period": "2027" });
    // Not the department's own head, not a sibling, not a team member; the root's strategy needs none.
    assert_eq!(
        refused_alike(
            &app,
            &org.department_head,
            "strategy_okr.releases.store",
            release.clone()
        )
        .await,
        403
    );
    assert_eq!(
        refused_alike(&app, &org.other_head, "strategy_okr.releases.store", release.clone()).await,
        403
    );
    assert_eq!(
        refused_alike(&app, &org.member, "strategy_okr.releases.store", release.clone()).await,
        403
    );
    assert_eq!(
        refused_alike(&app, &org.stranger, "strategy_okr.releases.store", release.clone()).await,
        404
    );
    let strategy = json!({ "unit_id": org.root.id, "period": "2027" });
    assert_eq!(
        refused_alike(&app, &org.director, "strategy_okr.releases.store", strategy).await,
        422
    );
    let empty = json!({ "unit_id": org.team.id, "period": "2027" });
    assert_eq!(
        refused_alike(&app, &org.division_head, "strategy_okr.releases.store", empty).await,
        422
    );
    // The division sees "noch nicht freigegeben" and may release.
    let read = overview(&app, &org.division_head).await;
    let shown = unit_of(&read, org.department.id).expect("department");
    assert_eq!(
        (
            shown["release"]["state"].clone(),
            shown["release"]["may_release"].clone()
        ),
        (json!("pending"), json!(true))
    );
    let read = overview(&app, &org.department_head).await;
    assert_eq!(
        unit_of(&read, org.department.id).expect("department")["release"]["may_release"],
        false
    );
    let (status, body) = write(
        &app,
        &org.division_head,
        "strategy_okr.releases.store",
        release.clone(),
        false,
    )
    .await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        unit_of(&overview(&app, &org.member).await, org.department.id).expect("unit")["release"]["state"],
        "released"
    );
    let released = overview(&app, &org.member).await;
    assert_eq!(
        unit_of(&released, org.department.id).expect("unit")["release"]["released_on"],
        laravel::now().strftime("%Y-%m-%d").to_string()
    );
    // A check-in keeps the release; a change of the plan takes it back.
    let check_in = json!({ "key_result_id": result, "current": 30 });
    assert_eq!(
        write(
            &app,
            &org.department_head,
            "strategy_okr.key_results.update",
            check_in,
            false
        )
        .await
        .0,
        200
    );
    assert_eq!(
        unit_of(&overview(&app, &org.member).await, org.department.id).expect("unit")["release"]["state"],
        "released"
    );
    let change = json!({ "key_result_id": result, "target": 60 });
    assert_eq!(
        write(
            &app,
            &org.department_head,
            "strategy_okr.key_results.update",
            change,
            true
        )
        .await
        .0,
        200
    );
    assert_eq!(
        unit_of(&overview(&app, &org.member).await, org.department.id).expect("unit")["release"]["state"],
        "pending"
    );
    // Whoever wrote part of the set does not release it: the division head who changed an objective.
    let edit = json!({ "objective_id": department, "description": "Vom Dezernat ergänzt" });
    assert_eq!(
        write(&app, &org.division_head, "strategy_okr.objectives.update", edit, false)
            .await
            .0,
        200
    );
    assert_eq!(
        refused_alike(&app, &org.division_head, "strategy_okr.releases.store", release.clone()).await,
        403
    );
    // The directorate above the division still may.
    assert_eq!(
        write(&app, &org.director, "strategy_okr.releases.store", release, true)
            .await
            .0,
        201
    );
}

#[laravel::test]
async fn bad_input_is_refused_alike_and_limits_hold(app: Application) {
    let org = org().await;
    for period in ["27", "2027-H3", "2027-q1"] {
        let input = json!({ "unit_id": org.department.id, "period": period, "title": "x" });
        assert_eq!(
            refused_alike(&app, &org.department_head, "strategy_okr.objectives.store", input).await,
            422
        );
    }
    let blank = json!({ "unit_id": org.department.id, "period": "2027", "title": "  " });
    assert_eq!(
        refused_alike(&app, &org.department_head, "strategy_okr.objectives.store", blank).await,
        422
    );
    let department = objective(&app, &org.department_head, &org.department, "Ziel", None).await;
    let same = json!({ "objective_id": department, "title": "KR", "baseline": 5, "target": 5 });
    assert_eq!(
        refused_alike(&app, &org.department_head, "strategy_okr.key_results.store", same).await,
        422
    );
    let huge = json!({ "objective_id": department, "title": "KR", "baseline": 0, "target": 1e13 });
    assert_eq!(
        refused_alike(&app, &org.department_head, "strategy_okr.key_results.store", huge).await,
        422
    );
    let long = json!({ "objective_id": department, "title": "KR", "unit": "e".repeat(41), "baseline": 0, "target": 1 });
    assert_eq!(
        refused_alike(&app, &org.department_head, "strategy_okr.key_results.store", long).await,
        422
    );
    let longest =
        json!({ "objective_id": department, "title": "KR", "unit": "e".repeat(40), "baseline": 0, "target": 1 });
    assert_eq!(
        write(
            &app,
            &org.department_head,
            "strategy_okr.key_results.store",
            longest,
            false
        )
        .await
        .0,
        201
    );
    for count in 1..ulb_bundle_strategy_okr::MAX_OBJECTIVES {
        objective(
            &app,
            &org.department_head,
            &org.department,
            &format!("Ziel {count}"),
            None,
        )
        .await;
    }
    let one_more = json!({ "unit_id": org.department.id, "period": "2027", "title": "zu viel" });
    assert_eq!(
        refused_alike(&app, &org.department_head, "strategy_okr.objectives.store", one_more).await,
        422
    );
    // Another period has room of its own.
    let next = json!({ "unit_id": org.department.id, "period": "2027-H1", "title": "Halbjahr" });
    assert_eq!(
        write(&app, &org.department_head, "strategy_okr.objectives.store", next, false)
            .await
            .0,
        201
    );
    // Deleting an objective leaves those that contributed to it standing.
    let below = objective(&app, &org.department_head, &org.team, "Teamziel", Some(department)).await;
    let (status, _) = write(
        &app,
        &org.department_head,
        "strategy_okr.objectives.destroy",
        json!({ "objective_id": department }),
        true,
    )
    .await;
    assert_eq!(status, 200);
    let read = overview(&app, &org.member).await;
    let team = unit_of(&read, org.team.id).expect("team");
    assert_eq!(
        (
            team["objectives"][0]["id"].clone(),
            team["objectives"][0]["contributes_to"].clone()
        ),
        (json!(below), Value::Null)
    );
}

#[laravel::test]
async fn the_page_shows_the_period_and_refuses_one_that_is_none(app: Application) {
    let org = org().await;
    objective(&app, &org.department_head, &org.department, "Seitenziel", None).await;
    app.get("/okr?period=2027-H1")
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .component("okr/Index")
        .equals("overview.label", "1. Halbjahr 2027");
    app.get("/okr").acting_as(&org.department_head).await.assert_ok();
    app.get("/okr?period=2027-H9")
        .acting_as(&org.member)
        .await
        .assert_status(422);
}
