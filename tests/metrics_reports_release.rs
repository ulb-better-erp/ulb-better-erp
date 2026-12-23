//! Bundle `metrics-reports`, slice #108 (KPI-02, KPI-04, KPI-05): the head
//! of a department releases the report of its services for a half year or
//! a year; the division above reads the released half years and years, the
//! directorate the released years only; nobody above can force a release.
//! The chart: directorate (root), division, department IT with team Web,
//! whose service "portal" is V2.

use app::bundles::software_catalog::{meta, store_source};
use app::models::User;
use app::org::{OrgUnit, OrgUnitMember};
use app::registry::Command;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

mod admission;
mod doors;

const CATALOG: &str = "apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: portal
  title: Portal
spec:
  owner: web
";

/// A service owned by the department IT itself: it belongs to the report of
/// the division above, so the report of IT leaves it out although its head sees it.
const OTHER: &str = "apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: intranet
  title: Intranet
spec:
  owner: apps
";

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

/// A new member of `unit`, with the role "Leitung" there if `head`.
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
    division: OrgUnit,
    department: OrgUnit,
    director: User,
    division_head: User,
    head: User,
    member: User,
}

async fn org() -> Org {
    let root = admission::root().await;
    let division = unit(&root, "Dezernat 1").await;
    let department = unit(&division, "IT").await;
    let web = unit(&department, "Web").await;
    let entities = ulb_bundle_software_catalog::read_file(CATALOG)
        .expect("catalog")
        .entities;
    store_source("demo:reports", &entities).await.expect("catalog");
    let mut values = meta::values_of("system:default/portal").await.expect("meta");
    values.insert("owning_unit".to_owned(), json!(web.id));
    values.insert("confidentiality_data".to_owned(), json!("V2"));
    meta::store("system:default/portal", &values).await.expect("meta");
    let others = ulb_bundle_software_catalog::read_file(OTHER).expect("catalog").entities;
    store_source("demo:reports-other", &others).await.expect("catalog");
    let mut values = meta::values_of("system:default/intranet").await.expect("meta");
    values.insert("owning_unit".to_owned(), json!(department.id));
    values.insert("confidentiality_data".to_owned(), json!("V2"));
    meta::store("system:default/intranet", &values).await.expect("meta");
    Org {
        director: person(&root, true).await,
        division_head: person(&division, true).await,
        head: person(&department, true).await,
        member: person(&web, false).await,
        division,
        department,
    }
}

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
async fn write(app: &Application, user: &User, input: Value, mcp: bool) -> (u16, Value) {
    let name = command("metrics_reports.reports.store");
    if mcp {
        doors::tool(app, user, name, &input).await
    } else {
        doors::rest(app, user, name, &input).await
    }
}

async fn refused_alike(app: &Application, user: &User, input: Value) -> u16 {
    let name = command("metrics_reports.reports.store");
    let rest = doors::rest(app, user, name, &input).await;
    let mcp = doors::tool(app, user, name, &input).await;
    assert_eq!(rest.0, mcp.0, "{rest:?} {mcp:?}");
    assert!(rest.0 >= 400, "must be refused: {rest:?}");
    rest.0
}

fn year() -> String {
    laravel::now().year().to_string()
}

/// The periods listed for `unit` as (period, state).
async fn periods(app: &Application, user: &User, unit: &OrgUnit) -> Vec<(String, String)> {
    let (status, body) = both(app, user, "metrics_reports.reports.index", &json!({})).await;
    assert_eq!(status, 200, "{body}");
    body["units"]
        .as_array()
        .expect("units")
        .iter()
        .filter(|listed| listed["id"] == unit.id)
        .flat_map(|listed| listed["periods"].as_array().cloned().unwrap_or_default())
        .map(|period| {
            (
                period["period"].as_str().unwrap_or_default().to_owned(),
                period["state"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

// req: KPI-05.1
#[laravel::test]
async fn only_the_department_head_releases_and_nobody_above_can_force_it_req_kpi_05_1_5c28(app: Application) {
    let org = org().await;
    let input = json!({ "unit_id": org.department.id, "period": year() });
    // Neither the division nor the directorate, though their role covers the department.
    for above in [&org.division_head, &org.director] {
        assert_eq!(refused_alike(&app, above, input.clone()).await, 403);
    }
    // A team member reads no reports: the unit is unknown to them.
    assert_eq!(refused_alike(&app, &org.member, input.clone()).await, 404);
    let next = json!({ "unit_id": org.department.id, "period": (laravel::now().year() + 1).to_string() });
    assert_eq!(refused_alike(&app, &org.head, next).await, 422);
    let bad = json!({ "unit_id": org.department.id, "period": "2027-Q1" });
    assert_eq!(refused_alike(&app, &org.head, bad).await, 422);
    let (status, body) = write(&app, &org.head, input.clone(), true).await;
    assert_eq!(status, 201, "{body}");
    // Only the services of the department's teams, not one the department owns itself.
    assert_eq!(body["services"].as_array().map(Vec::len), Some(1), "{body}");
    assert_eq!(body["services"][0]["name"], "portal");
    assert_eq!(body["unit"], "IT");
    assert!(body["services"][0]["dora"].is_object(), "{body}");
    // Released once per period.
    assert_eq!(write(&app, &org.head, input, false).await.0, 409);
    // The division head is no head of the department's report, the page offers no release.
    let (_, listing) = both(&app, &org.division_head, "metrics_reports.reports.index", &json!({})).await;
    let offered = listing.to_string();
    let department = listing["units"]
        .as_array()
        .and_then(|units| units.iter().find(|listed| listed["id"] == org.department.id))
        .cloned()
        .expect("department listed");
    assert!(!department.to_string().contains("\"may_release\":true"), "{department}");
    assert!(!offered.contains(&org.head.email), "no person named");
}

// req: KPI-04.1
#[laravel::test]
async fn each_level_reads_released_reports_at_its_rhythm_req_kpi_04_2_f509(app: Application) {
    let org = org().await;
    let (year, half) = (year(), format!("{}-H1", year()));
    // Before the release: the division sees "noch nicht freigegeben" for halves and the year, the
    // directorate only for the year; neither reads a report.
    let division = periods(&app, &org.division_head, &org.department).await;
    assert!(division.contains(&(half.clone(), "pending".to_owned())), "{division:?}");
    assert!(division.contains(&(year.clone(), "pending".to_owned())), "{division:?}");
    let top = periods(&app, &org.director, &org.department).await;
    assert!(top.iter().all(|(period, _)| !period.contains("-H")), "{top:?}");
    assert!(top.contains(&(year.clone(), "pending".to_owned())), "{top:?}");
    assert!(periods(&app, &org.member, &org.department).await.is_empty());

    let mut ids = Vec::new();
    for period in [&half, &year] {
        let (status, body) = write(
            &app,
            &org.head,
            json!({ "unit_id": org.department.id, "period": period }),
            false,
        )
        .await;
        assert_eq!(status, 201, "{body}");
        ids.push(body["id"].as_u64().expect("id"));
    }
    let (half_id, year_id) = (ids[0], ids[1]);
    assert!(
        periods(&app, &org.division_head, &org.department)
            .await
            .contains(&(half.clone(), "released".to_owned()))
    );
    // Each viewer is told its level, and the release day is today.
    let today = laravel::now().strftime("%Y-%m-%d").to_string();
    for (user, level) in [
        (&org.head, "head"),
        (&org.division_head, "above"),
        (&org.director, "top"),
    ] {
        let (_, body) = both(&app, user, "metrics_reports.reports.index", &json!({})).await;
        let unit = body["units"]
            .as_array()
            .and_then(|units| units.iter().find(|listed| listed["id"] == org.department.id))
            .cloned()
            .expect("department listed");
        assert_eq!(unit["level"], level, "{unit}");
        let released = unit["periods"]
            .as_array()
            .and_then(|periods| periods.iter().find(|listed| listed["period"] == year.as_str()))
            .cloned()
            .expect("year listed");
        assert_eq!(released["released_on"], today.as_str(), "{released}");
    }
    for (user, id, expected) in [
        (&org.head, half_id, 200),
        (&org.division_head, half_id, 200),
        (&org.division_head, year_id, 200),
        (&org.director, year_id, 200),
        (&org.director, half_id, 404),
        (&org.member, year_id, 404),
        (&org.member, 999_999, 404),
    ] {
        let (status, body) = both(&app, user, "metrics_reports.reports.show", &json!({ "report_id": id })).await;
        assert_eq!(status, expected, "{body}");
    }
    // A reader of the division's reports without clearance for the service's class reads no service.
    let reader = person(&org.division, false).await;
    app::roles::give_root_role(
        "Nur Berichte",
        |entry| entry.key == "metrics_reports.reports",
        reader.id,
        org.division.id,
    )
    .await
    .expect("role");
    let (status, body) = both(
        &app,
        &reader,
        "metrics_reports.reports.show",
        &json!({ "report_id": half_id }),
    )
    .await;
    assert_eq!((status, body["services"].clone()), (200, json!([])), "{body}");
}

#[laravel::test]
async fn the_reports_are_pages(app: Application) {
    let org = org().await;
    let (_, body) = write(
        &app,
        &org.head,
        json!({ "unit_id": org.department.id, "period": year() }),
        false,
    )
    .await;
    let id = body["id"].as_u64().expect("id");
    app.get("/service-metrics/reports")
        .acting_as(&org.division_head)
        .await
        .assert_ok()
        .assert_inertia()
        .component("metrics/Reports")
        .has("units");
    app.get(format!("/service-metrics/reports/{id}"))
        .acting_as(&org.director)
        .await
        .assert_ok()
        .assert_inertia()
        .component("metrics/Report")
        .equals("report.unit", "IT");
    app.get(format!("/service-metrics/reports/{id}"))
        .acting_as(&org.member)
        .await
        .assert_status(404);
}

/// CLS-01.3 in a released report: the service goes in and is read by its
/// KPI class (V2 here), though its data class is V3; with a V3 KPI class
/// it stays out (zone N shows no V3).
#[laravel::test]
async fn a_released_report_takes_a_service_by_its_kpi_class_req_cls_01_3_ef16(app: Application) {
    let org = org().await;
    let mut values = meta::values_of("system:default/portal").await.expect("meta");
    values.insert("confidentiality_data".to_owned(), json!("V3"));
    values.insert("confidentiality_kpi".to_owned(), json!("V2"));
    meta::store("system:default/portal", &values).await.expect("meta");
    let input = json!({ "unit_id": org.department.id, "period": year() });
    let (status, body) = write(&app, &org.head, input, false).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["services"][0]["name"], "portal", "{body}");

    values.insert("confidentiality_kpi".to_owned(), json!("V3"));
    meta::store("system:default/portal", &values).await.expect("meta");
    let half = json!({ "unit_id": org.department.id, "period": format!("{}-H1", year()) });
    let (status, body) = write(&app, &org.head, half, false).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["services"].as_array().map(Vec::len), Some(0), "{body}");
}

/// Flags "möglicherweise V4" through the public door, as `user`.
async fn flag(app: &Application, user: &User, unit: &OrgUnit) {
    let response = app
        .post("/api/v4-flags")
        .acting_as(user)
        .header("accept", "application/json")
        .json(json!({ "reference": format!("ORG-{}", unit.id) }))
        .await;
    assert_eq!(response.status().as_u16(), 201, "{}", response.text());
}

/// A unit flagged "möglicherweise V4" (#600): a released report leaves out
/// the services of a hidden team, and the report of a hidden unit answers
/// like one that does not exist, in the list, when read and when released.
#[laravel::test]
async fn a_flagged_unit_is_hidden_in_the_reports(app: Application) {
    let org = org().await;
    let (half, year) = (format!("{}-H1", year()), year());
    let (status, body) = write(
        &app,
        &org.head,
        json!({ "unit_id": org.department.id, "period": half }),
        false,
    )
    .await;
    assert_eq!(status, 201, "{body}");
    let report = json!({ "report_id": body["id"] });
    let web = OrgUnit::find(org.department.id).await.expect("db").expect("department");
    let team = OrgUnit::query()
        .filter(OrgUnit::parent_id.eq(web.id))
        .first()
        .await
        .expect("db")
        .expect("team Web");
    flag(&app, &org.head, &team).await;
    let (status, body) = both(&app, &org.head, "metrics_reports.reports.show", &report).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["services"],
        json!([]),
        "the hidden team's service is left out: {body}"
    );

    flag(&app, &org.head, &org.department).await;
    assert!(periods(&app, &org.head, &org.department).await.is_empty(), "not listed");
    let absent = json!({ "report_id": 999_999_999 });
    let (hidden, absent) = (
        both(&app, &org.head, "metrics_reports.reports.show", &report).await,
        both(&app, &org.head, "metrics_reports.reports.show", &absent).await,
    );
    assert_eq!(
        (hidden.0, &hidden.1),
        (absent.0, &absent.1),
        "read like an absent report"
    );
    let release = |unit: u64| json!({ "unit_id": unit, "period": year.clone() });
    let (hidden, absent) = (
        write(&app, &org.head, release(org.department.id), false).await,
        write(&app, &org.head, release(999_999_999), false).await,
    );
    assert_eq!(
        (hidden.0, &hidden.1),
        (absent.0, &absent.1),
        "released like an absent unit"
    );
    let (hidden, absent) = (
        write(&app, &org.head, release(org.department.id), true).await,
        write(&app, &org.head, release(999_999_999), true).await,
    );
    assert_eq!(hidden.0, absent.0, "MCP alike: {hidden:?} {absent:?}");
}
