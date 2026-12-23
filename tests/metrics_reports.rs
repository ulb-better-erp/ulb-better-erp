//! Bundle `metrics-reports`, slice #107 (KPI-01, KPI-02): the DORA metrics
//! of a service read from GitLab and shown to who may see them. GitLab is
//! the fake of `tests/fake_gitlab`, serving gitlab-sync's recorded
//! structure (team Web with projects 101 `ulb/it/web/portal` and 102
//! `ulb/it/web/tools/cli`, team Daten with 103 `ulb/it/data/catalog`) and
//! the bundle's recorded deliveries (`crates/bundles/metrics-reports/
//! recorded/delivery.json`), moved to the start the first read asks for.

use app::bundles::gitlab_sync::models::GitLabGroupLink;
use app::bundles::metrics_reports::KEY;
use app::bundles::metrics_reports::sync::run;
use app::bundles::metrics_reports::sync::{first_start, read, store_read};
use app::bundles::metrics_reports::{MetricsDeployment, MetricsIncident, MetricsProject, now_ms};
use app::bundles::software_catalog::{meta, store_source};
use app::models::User;
use app::org::{OrgUnit, OrgUnitMember};
use app::registry::Command;
use app::registry::{Call, CommandSpace, SpaceOf, set_switch};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_metrics_reports::KEEP_DAYS;
use ulb_bundle_metrics_reports::dora::{Deployment, Incident};
use ulb_bundle_metrics_reports::gitlab::{ProjectRead, ReadDeployment, ReadIncident};
use ulb_bundle_metrics_reports::{DAY_MS, grafana, iso8601};

mod admission;
mod doors;
mod fake_gitlab;

const CASSETTE: &str = "crates/bundles/metrics-reports/recorded/delivery.json";
const HOUR: i64 = 3_600_000;

/// The catalog of the tests: the portal (Web) with two projects and one
/// that no linked team holds, the data system (Daten, class V3), and a
/// system without owning team.
const CATALOG: &str = "apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: portal
  title: Portal
spec:
  owner: web
---
apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: portal-web
  annotations:
    gitlab.com/project-slug: ulb/it/web/portal
spec:
  type: website
  lifecycle: production
  owner: web
  system: portal
---
apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: portal-cli
  annotations:
    gitlab.com/project-slug: ulb/it/web/tools/cli
spec:
  type: tool
  lifecycle: production
  owner: web
  system: portal
---
apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: foreign
  annotations:
    gitlab.com/project-slug: other/department/secret
spec:
  type: service
  lifecycle: production
  owner: web
  system: portal
---
apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: data
  annotations:
    gitlab.com/project-slug: ulb/it/data/catalog
spec:
  owner: daten
---
apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: orphan
spec:
  owner: nobody
";

/// The fake with the recorded deliveries asked from the first start of
/// today (system time; the start is midnight UTC, so it is the same for
/// the whole day) and from those of the next two days: midnight may pass
/// between this call and the read, also for the test that travels a day.
fn with_gitlab() -> Application {
    let now = i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_millis(),
    )
    .expect("millis");
    let encode = |stamp: &str| stamp.replace(':', "%3A");
    let text = std::fs::read_to_string(CASSETTE).expect("cassette");
    let recorded: Value = serde_json::from_str(&text).expect("json");
    let after = recorded["after"].as_str().expect("after");
    // One file per call and day: tests run in parallel and may start in the same
    // millisecond, and a reader must never see another test's half-written file.
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let [today, tomorrow, after_it] = [now, now + DAY_MS, now + 2 * DAY_MS].map(|day| {
        let start = first_start(day);
        let path = std::env::temp_dir().join(format!("metrics-delivery-{}-{call}-{start}.json", std::process::id()));
        std::fs::write(&path, text.replace(&encode(after), &encode(&iso8601(start)))).expect("write");
        path.to_str().expect("path").to_owned()
    });
    fake_gitlab::fresh(&["healthy", &today, &tomorrow, &after_it])
}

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

async fn link(unit: &OrgUnit, group: u64, path: &str, level: &str) {
    create!(GitLabGroupLink {
        org_unit_id: unit.id,
        group_id: group,
        group_path: path,
        level: level
    })
    .await
    .expect("link");
}

async fn join(user: &User, unit: &OrgUnit) {
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await
    .expect("member");
}

struct Org {
    web: OrgUnit,
    /// Member of the department with the role "Leitung" there.
    head: User,
    /// Member of team Web without a role.
    member: User,
}

/// Department IT linked to `ulb/it`, teams Web and Daten; the catalog with
/// its owning teams (Daten's service is V3).
async fn org() -> Org {
    let root = admission::root().await;
    let department = unit(&root, "IT").await;
    let web = unit(&department, "Web").await;
    let data = unit(&department, "Daten").await;
    link(&department, 10, "ulb/it", "department").await;
    link(&web, 11, "ulb/it/web", "team").await;
    link(&data, 12, "ulb/it/data", "team").await;
    let entities = ulb_bundle_software_catalog::read_file(CATALOG)
        .expect("catalog")
        .entities;
    store_source("demo:metrics", &entities).await.expect("catalog");
    for (reference, owner, class) in [
        ("system:default/portal", &web, "V2"),
        ("system:default/data", &data, "V3"),
    ] {
        let mut values = meta::values_of(reference).await.expect("meta");
        values.insert("owning_unit".to_owned(), json!(owner.id));
        values.insert("confidentiality_data".to_owned(), json!(class));
        meta::store(reference, &values).await.expect("meta");
    }
    let head = User::factory().create().await.expect("account");
    join(&head, &department).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, head.id, department.id)
        .await
        .expect("role");
    let member = User::factory().create().await.expect("account");
    join(&member, &web).await;
    Org { web, head, member }
}

/// Both doors, which must answer alike: the same status, and the same
/// body when it succeeds (an error has each door's envelope).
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

fn names(listing: &Value) -> Vec<String> {
    listing["services"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|service| service["name"].as_str().map(str::to_owned))
        .collect()
}

fn portal() -> Value {
    json!({ "namespace": "default", "name": "portal" })
}

#[laravel::test(app = with_gitlab)]
async fn a_read_takes_the_production_deliveries_of_the_services_linked_projects_req_kpi_01_1_ab94(_app: Application) {
    org().await;
    let report = read().await.expect("read");
    // 101 and 103 read, 102 refused by GitLab (no answer recorded), the
    // foreign project never asked for: it is no project of a linked team.
    assert_eq!((report.projects, report.deployments, report.incidents), (3, 3, 2));
    assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
    assert!(
        report.failed[0].starts_with("ulb/it/web/tools/cli: "),
        "{:?}",
        report.failed
    );
    let asked: Vec<String> = fake_gitlab::current().seen().into_iter().map(|seen| seen.key).collect();
    assert!(asked.iter().all(|key| !key.contains("secret")), "{asked:?}");
    assert!(
        asked.iter().all(|key| !key.contains("environment=staging")),
        "{asked:?}"
    );
    let deployments = MetricsDeployment::query()
        .order_by(MetricsDeployment::deployment_id)
        .get()
        .await
        .expect("rows");
    let stored: Vec<(u64, usize)> = deployments
        .iter()
        .map(|row| (row.deployment_id, row.merged_ms.0.len()))
        .collect();
    assert_eq!(stored, [(901, 1), (902, 1), (903, 0)]);
    assert_eq!(MetricsIncident::query().count().await.expect("count"), 2);
    // The next read of 101 starts after its last deployment; the refused
    // project keeps no start and says why.
    let portal = MetricsProject::first_where(MetricsProject::gitlab_project_id.eq(101_u64))
        .await
        .expect("query")
        .expect("row");
    assert_eq!(portal.deployed_after_ms, Some(deployments[2].finished_ms));
    assert_eq!(portal.problem, None);
    let cli = MetricsProject::first_where(MetricsProject::gitlab_project_id.eq(102_u64))
        .await
        .expect("query")
        .expect("row");
    assert_eq!((cli.deployed_after_ms, cli.read_at.is_some()), (None, false));
    assert!(cli.problem.is_some());
    // A second read stores nothing twice.
    read().await.expect("read again");
    assert_eq!(MetricsDeployment::query().count().await.expect("count"), 3);
}

/// Deliveries of 101 in the last weeks: one deployment every three days
/// (13), each shipping a merge request merged a day before; one incident
/// open for three hours.
async fn recent_deliveries() {
    let now = now_ms();
    let deployments = (0..13_u64)
        .map(|n| {
            let finished_at = now - i64::try_from(n).expect("n") * 3 * DAY_MS - HOUR;
            ReadDeployment {
                id: 50_000 + n,
                environment: "production".to_owned(),
                deployment: Deployment {
                    finished_at,
                    merged_at: vec![finished_at - 24 * HOUR],
                },
            }
        })
        .collect();
    let incidents = vec![ReadIncident {
        id: 60_000,
        incident: Incident {
            opened_at: now - 5 * DAY_MS,
            closed_at: Some(now - 5 * DAY_MS + 3 * HOUR),
        },
    }];
    let read = ProjectRead {
        deployments,
        incidents,
        more: false,
    };
    store_read(101, "ulb/it/web/portal", &read, now, now)
        .await
        .expect("store");
}

#[laravel::test(app = with_gitlab)]
async fn the_metrics_read_in_plain_words_with_what_they_rest_on_req_kpi_01_2_3b9f(app: Application) {
    let org = org().await;
    recent_deliveries().await;
    let (status, body) = both(&app, &org.head, "metrics_reports.show", &portal()).await;
    assert_eq!(status, 200, "{body}");
    let dora = &body["dora"];
    assert_eq!(dora["window_days"], 90);
    assert_eq!(dora["frequency"]["deployments"], 13);
    assert_eq!(dora["frequency"]["cadence"], json!({ "unit": "per_week", "count": 1 }));
    assert_eq!(
        dora["lead_time"]["span"],
        json!({ "unit": "hours_tenths", "value": 240 })
    );
    assert_eq!(dora["lead_time"]["count"], 13);
    assert_eq!(
        dora["change_failure"],
        json!({ "percent": 8, "incidents": 1, "deployments": 13 })
    );
    assert_eq!(
        dora["time_to_restore"]["span"],
        json!({ "unit": "hours_tenths", "value": 30 })
    );
    assert_eq!(body["service"]["title"], "Portal");
    assert_eq!(body["service"]["team"], "Web");
    // Read paths and the ones that are not read, by name only.
    let read: Vec<&str> = body["projects"]
        .as_array()
        .expect("projects")
        .iter()
        .filter_map(|p| p["path"].as_str())
        .collect();
    assert_eq!(read, ["ulb/it/web/portal"]);
    assert_eq!(
        body["unread"],
        json!(["other/department/secret", "ulb/it/web/tools/cli"])
    );
}

#[laravel::test(app = with_gitlab)]
async fn only_holders_of_the_view_key_on_the_owning_team_see_a_service_req_kpi_02_1_e9d6(app: Application) {
    let org = org().await;
    recent_deliveries().await;
    // The department head sees the portal; the data system is V3, which
    // zone N never shows, and the system without owning team is no service.
    let (status, listing) = both(&app, &org.head, "metrics_reports.index", &json!({})).await;
    assert_eq!((status, names(&listing)), (200, vec!["portal".to_owned()]), "{listing}");
    let data = json!({ "namespace": "default", "name": "data" });
    let missing = json!({ "namespace": "default", "name": "nothing" });
    let (hidden, hidden_body) = both(&app, &org.head, "metrics_reports.show", &data).await;
    let (unknown, unknown_body) = both(&app, &org.head, "metrics_reports.show", &missing).await;
    assert_eq!((hidden, &hidden_body), (unknown, &unknown_body));
    assert_eq!(hidden, 404);
    // A member of the team without the key: nothing, alike for every service.
    let (status, listing) = both(&app, &org.member, "metrics_reports.index", &json!({})).await;
    assert_eq!((status, listing), (200, json!({ "services": [] })));
    let (status, body) = both(&app, &org.member, "metrics_reports.show", &portal()).await;
    assert_eq!((status, body), (unknown, unknown_body));
    // With the key on the team, but without clearance for the class (V2),
    // still nothing: both conditions hold or none shows.
    app::roles::give_root_role(
        "Nur Kennzahlen",
        |entry| entry.key == "metrics_reports.view",
        org.member.id,
        org.web.id,
    )
    .await
    .expect("role");
    let (status, _) = both(&app, &org.member, "metrics_reports.show", &portal()).await;
    assert_eq!(status, 404);
    app::roles::give_root_role(
        "Kennzahlen und V2",
        |entry| entry.key == "metrics_reports.view" || entry.key == "data_access.read.v2",
        org.member.id,
        org.web.id,
    )
    .await
    .expect("role");
    let (status, _) = both(&app, &org.member, "metrics_reports.show", &portal()).await;
    assert_eq!(status, 200);
}

#[laravel::test(app = with_gitlab)]
async fn the_page_shows_the_first_service_and_refuses_a_hidden_one_req_kpi_02_1_e9d6(app: Application) {
    let org = org().await;
    recent_deliveries().await;
    app.get("/service-metrics")
        .acting_as(&org.head)
        .await
        .assert_ok()
        .assert_inertia()
        .component("metrics/Index")
        .equals("services.0.name", "portal")
        .equals("metrics.service.name", "portal")
        .equals("metrics.dora.frequency.deployments", 13);
    app.get("/service-metrics?service=default/data")
        .acting_as(&org.head)
        .await
        .assert_not_found();
    app.get("/service-metrics?service=default/portal")
        .acting_as(&org.member)
        .await
        .assert_not_found();
    app.get("/service-metrics?service=portal")
        .acting_as(&org.head)
        .await
        .assert_not_found();
    let response = app.get("/service-metrics").acting_as(&org.member).await;
    let page = response.assert_ok().assert_inertia();
    assert_eq!(page.prop("metrics").cloned(), Some(Value::Null));
    app.get("/service-metrics").await.assert_redirect();
}

/// A Grafana that answers every instant query for the portal and refuses
/// once `refuse` is set.
struct FakeGrafana {
    refuse: std::sync::atomic::AtomicBool,
    seen: std::sync::Mutex<Vec<String>>,
}

impl grafana::Transport for FakeGrafana {
    fn get(&self, path: &str) -> impl std::future::Future<Output = Result<(u16, Value), String>> + Send {
        self.seen.lock().expect("seen").push(path.to_owned());
        let value = if path.contains("probe_success") {
            "0.9961"
        } else {
            "1.2"
        };
        let answer = if self.refuse.load(std::sync::atomic::Ordering::SeqCst) {
            (403, json!({}))
        } else {
            (
                200,
                json!({ "status": "success", "data": { "resultType": "vector", "result": [{ "metric": {}, "value": [1, value] }] } }),
            )
        };
        std::future::ready(Ok(answer))
    }
}

fn grafana_settings() -> grafana::Settings {
    grafana::check(
        grafana::Raw {
            url: Some("https://grafana.example.test"),
            token_file: Some("/run/secrets/grafana"),
            datasource: Some("prom"),
            availability: Some("avg_over_time(probe_success{service=\"$service\"}[90d])"),
            response_time: Some("latency_seconds{service=\"$service\"}"),
        },
        true,
    )
    .expect("settings")
    .expect("configured")
}

#[laravel::test(app = with_gitlab)]
async fn grafanas_availability_and_response_time_show_beside_dora_req_kpi_01_3_1bc1(app: Application) {
    let org = org().await;
    // Not configured: no Grafana, nothing to read.
    assert!(matches!(app::bundles::metrics_reports::grafana::connect(), Ok(None)));
    let (_, before) = both(&app, &org.head, "metrics_reports.show", &portal()).await;
    assert_eq!(before["health"], Value::Null);
    let fake = FakeGrafana {
        refuse: std::sync::atomic::AtomicBool::new(false),
        seen: std::sync::Mutex::new(Vec::new()),
    };
    link_grafana().await;
    let report = app::bundles::metrics_reports::grafana::read(&fake, &grafana_settings())
        .await
        .expect("read");
    // Both services with an owning team are linked; the portal is asked by
    // its name, the data system (V3) is held: no transfer above the
    // clearance (V2) and never V3 in zone N (#369).
    assert_eq!((report.services, report.held, report.failed.len()), (1, 1, 0));
    let seen = fake.seen.lock().expect("seen").clone();
    assert!(
        seen.iter().any(|path| path.contains("service%3D%22portal%22")),
        "{seen:?}"
    );
    assert!(
        !seen.iter().any(|path| path.contains("service%3D%22data%22")),
        "{seen:?}"
    );
    let (status, body) = both(&app, &org.head, "metrics_reports.show", &portal()).await;
    assert_eq!(status, 200);
    assert_eq!(body["health"]["availability_permille"], 996);
    assert_eq!(body["health"]["response_ms"], 1200);
    assert_eq!(body["health"]["problem"], Value::Null);
    // A refusal keeps the last values and says why.
    fake.refuse.store(true, std::sync::atomic::Ordering::SeqCst);
    let report = app::bundles::metrics_reports::grafana::read(&fake, &grafana_settings())
        .await
        .expect("read");
    assert_eq!(report.failed.len(), 1);
    let (_, body) = both(&app, &org.head, "metrics_reports.show", &portal()).await;
    assert_eq!(body["health"]["availability_permille"], 996);
    assert_eq!(body["health"]["problem"], "Grafana refused the token (403)");
}

/// Whatever holds a service's read (unlinked, a lowered clearance, a raised
/// class), its last values are never shown as current: the hold is its
/// problem until a read succeeds again (#369, final review).
#[laravel::test(app = with_gitlab)]
async fn values_read_before_a_hold_are_never_shown_as_current(app: Application) {
    let org = org().await;
    let fake = FakeGrafana {
        refuse: std::sync::atomic::AtomicBool::new(false),
        seen: std::sync::Mutex::new(Vec::new()),
    };
    link_grafana().await;
    app::bundles::metrics_reports::grafana::read(&fake, &grafana_settings())
        .await
        .expect("read");
    let (_, body) = both(&app, &org.head, "metrics_reports.show", &portal()).await;
    assert_eq!(body["health"]["problem"], Value::Null);
    let holds = ["unlinked", "clearance lowered"];
    for hold in holds {
        link_grafana().await;
        match hold {
            "unlinked" => laravel::db::query!(
                "DELETE FROM data_connection_links WHERE kind = 'grafana' AND service = 'system:default/portal'"
            )
            .statement()
            .await
            .expect("unlink"),
            _ => laravel::db::query!("UPDATE data_connections SET cleared_up_to = 'V1' WHERE kind = 'grafana'")
                .statement()
                .await
                .expect("lower"),
        };
        let report = app::bundles::metrics_reports::grafana::read(&fake, &grafana_settings())
            .await
            .expect("read");
        assert!(report.held >= 1, "{hold}: {report:?}");
        let (_, body) = both(&app, &org.head, "metrics_reports.show", &portal()).await;
        let problem = body["health"]["problem"].as_str().unwrap_or_default().to_owned();
        assert!(problem.starts_with("held:"), "{hold}: {body}");
        assert_eq!(body["health"]["availability_permille"], 996, "{hold}: last values stay");
    }
    // Linked and cleared again: the next read is current.
    link_grafana().await;
    app::bundles::metrics_reports::grafana::read(&fake, &grafana_settings())
        .await
        .expect("read");
    let (_, body) = both(&app, &org.head, "metrics_reports.show", &portal()).await;
    assert_eq!(body["health"]["problem"], Value::Null);
}

/// Clears `grafana` for V2 and links both services with an owning team to
/// it, as two holders of `data_access.connections.clear` would (#369).
async fn link_grafana() {
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ('grafana', 'V2', {now}, {now})
         ON CONFLICT (kind) DO UPDATE SET cleared_up_to = EXCLUDED.cleared_up_to"
    )
    .statement()
    .await
    .expect("clear");
    for service in ["system:default/portal", "system:default/data"] {
        laravel::db::query!(
            "INSERT INTO data_connection_links (kind, service, created_at, updated_at) VALUES ('grafana', {service}, {now}, {now})
             ON CONFLICT (kind, service) DO NOTHING"
        )
        .statement()
        .await
        .expect("link");
    }
}

/// A Grafana on the loopback: it answers every instant query with one
/// value when the bearer token is its own, `302` once `redirect` is set,
/// and records each request's target.
struct GrafanaServer {
    url: String,
    token_file: String,
    redirect: std::sync::Arc<std::sync::atomic::AtomicBool>,
    seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

fn grafana_server() -> GrafanaServer {
    use std::io::{BufRead, BufReader, Write};
    let token = fake_gitlab::test_token();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("addr"));
    let redirect = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (thread_redirect, thread_seen, thread_token) = (redirect.clone(), seen.clone(), token.clone());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let target = line.split_whitespace().nth(1).unwrap_or_default().to_owned();
            let mut authorized = false;
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
                    break;
                }
                if let Some((name, value)) = header.split_once(':') {
                    authorized |=
                        name.eq_ignore_ascii_case("authorization") && value.trim() == format!("Bearer {thread_token}");
                }
            }
            thread_seen.lock().expect("seen").push(target);
            let body = json!({ "status": "success", "data": { "resultType": "vector", "result": [{ "metric": {}, "value": [1, "0.5"] }] } }).to_string();
            let head = if thread_redirect.load(std::sync::atomic::Ordering::SeqCst) {
                "HTTP/1.1 302 Found\r\nlocation: http://elsewhere.test/\r\n".to_owned()
            } else if authorized {
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n".to_owned()
            } else {
                "HTTP/1.1 401 Unauthorized\r\ncontent-type: application/json\r\n".to_owned()
            };
            let reply = format!(
                "{head}content-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    let token_file = std::env::temp_dir()
        .join(format!(
            "ulb-grafana-{}-{}",
            std::process::id(),
            url.rsplit(':').next().unwrap_or_default()
        ))
        .to_string_lossy()
        .into_owned();
    std::fs::write(&token_file, format!("{token}\n")).expect("token file");
    GrafanaServer {
        url,
        token_file,
        redirect,
        seen,
    }
}

static GRAFANA_SERVER: std::sync::OnceLock<GrafanaServer> = std::sync::OnceLock::new();

fn with_grafana() -> Application {
    let server = GRAFANA_SERVER.get_or_init(grafana_server);
    app::testing::configure()
        .with_env("GRAFANA_URL", &server.url)
        .with_env("GRAFANA_TOKEN_FILE", &server.token_file)
        .with_env("GRAFANA_DATASOURCE_UID", "prom")
        .with_env("GRAFANA_AVAILABILITY_QUERY", "probe_success{service=\"$service\"}")
        .with_env("GRAFANA_RESPONSE_TIME_QUERY", "latency_seconds{service=\"$service\"}")
        .create()
}

#[laravel::test(app = with_grafana)]
async fn the_hourly_grafana_read_waits_for_the_clearance_and_sends_the_token_req_kpi_03_1_6741(app: Application) {
    let server = GRAFANA_SERVER.get().expect("server");
    let org = org().await;
    // A new connection kind starts cleared for V1: nothing is asked.
    assert_eq!(app::bundles::metrics_reports::grafana::run().await.expect("run"), None);
    assert!(server.seen.lock().expect("seen").is_empty());
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ('grafana', 'V2', {now}, {now})"
    )
    .statement()
    .await
    .expect("clear");
    // Cleared, but no service linked yet: nothing is asked (#369).
    let report = app::bundles::metrics_reports::grafana::run()
        .await
        .expect("run")
        .expect("read");
    assert_eq!((report.services, report.held), (0, 2), "{report:?}");
    assert!(server.seen.lock().expect("seen").is_empty());
    link_grafana().await;
    let report = app::bundles::metrics_reports::grafana::run()
        .await
        .expect("run")
        .expect("read");
    // The data system (V3) stays held.
    assert_eq!(
        (report.services, report.held, report.failed),
        (1, 1, Vec::<String>::new())
    );
    assert!(
        server
            .seen
            .lock()
            .expect("seen")
            .iter()
            .all(|target| target.starts_with("/api/datasources/proxy/uid/prom/"))
    );
    let (_, body) = both(&app, &org.head, "metrics_reports.show", &portal()).await;
    assert_eq!(body["health"]["availability_permille"], 500);
    // A redirect is never followed: the token stays with this Grafana.
    server.redirect.store(true, std::sync::atomic::Ordering::SeqCst);
    let report = app::bundles::metrics_reports::grafana::run()
        .await
        .expect("run")
        .expect("read");
    server.redirect.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert!(
        report
            .failed
            .iter()
            .all(|failure| failure.contains("redirect (302) not followed")),
        "{report:?}"
    );
}

#[test]
fn the_first_read_starts_at_midnight_utc_keep_days_back() {
    let midnight = 20_000 * DAY_MS;
    assert_eq!(KEEP_DAYS, 400);
    assert_eq!(first_start(midnight), 19_600 * DAY_MS);
    assert_eq!(first_start(midnight + 13 * HOUR), 19_600 * DAY_MS);
    assert_eq!(first_start(midnight - 1), 19_599 * DAY_MS);
}

/// Deployments and incidents of a project no service names, around the
/// edge of what a read keeps.
async fn old_and_new_rows(now: i64) {
    let edge = now - KEEP_DAYS * DAY_MS;
    let deployment = |id: u64, finished_at: i64| ReadDeployment {
        id,
        environment: "production".to_owned(),
        deployment: Deployment {
            finished_at,
            merged_at: Vec::new(),
        },
    };
    let incident = |id: u64, opened_at: i64, closed_at: Option<i64>| ReadIncident {
        id,
        incident: Incident { opened_at, closed_at },
    };
    let read = ProjectRead {
        deployments: vec![deployment(71, edge - DAY_MS), deployment(72, edge + DAY_MS)],
        incidents: vec![
            incident(81, edge - 2 * DAY_MS, Some(edge - DAY_MS)),
            incident(82, edge - 2 * DAY_MS, None),
            incident(83, edge - 2 * DAY_MS, Some(edge + DAY_MS)),
            incident(84, edge + DAY_MS, Some(edge + 2 * DAY_MS)),
        ],
        more: false,
    };
    store_read(999, "elsewhere/kept", &read, now, now).await.expect("store");
}

#[laravel::test(app = with_gitlab)]
async fn a_read_forgets_what_finished_before_the_kept_days_req_kpi_01_1_ab94(_app: Application) {
    org().await;
    old_and_new_rows(now_ms()).await;
    read().await.expect("read");
    let deployments: Vec<u64> = MetricsDeployment::query()
        .filter(MetricsDeployment::gitlab_project_id.eq(999_u64))
        .order_by(MetricsDeployment::deployment_id)
        .get()
        .await
        .expect("rows")
        .into_iter()
        .map(|row| row.deployment_id)
        .collect();
    assert_eq!(deployments, [72]);
    // An incident goes once it was opened and closed before the edge; one
    // still open, or closed after it, still counts for time to restore.
    let incidents: Vec<u64> = MetricsIncident::query()
        .filter(MetricsIncident::gitlab_project_id.eq(999_u64))
        .order_by(MetricsIncident::incident_id)
        .get()
        .await
        .expect("rows")
        .into_iter()
        .map(|row| row.incident_id)
        .collect();
    assert_eq!(incidents, [82, 83, 84]);
}

/// Midnight UTC between the start of the application and the read moves the
/// first start by a day: the CI run of 2026-12-23 00:00 failed on it.
#[laravel::test(app = with_gitlab)]
async fn the_recorded_deliveries_answer_a_read_after_midnight_too_req_kpi_01_1_ab94(app: Application) {
    org().await;
    app.travel(24.hours());
    let report = read().await.expect("read");
    assert_eq!(report.deployments, 3, "{:?}", report.failed);
}

async fn clear_gitlab(up_to: &str) {
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ('gitlab', {up_to}, {now}, {now})
         ON CONFLICT (kind) DO UPDATE SET cleared_up_to = EXCLUDED.cleared_up_to"
    )
    .statement()
    .await
    .expect("clear");
}

#[laravel::test(app = with_gitlab)]
async fn the_hourly_read_runs_only_cleared_configured_and_switched_on_req_kpi_01_1_ab94(_app: Application) {
    org().await;
    // Held while GitLab is cleared below the class of the work items (V2).
    clear_gitlab("V1").await;
    assert!(run().await.expect("run").is_none());
    assert!(fake_gitlab::current().seen().is_empty(), "nothing asked while held");
    clear_gitlab("V2").await;
    let report = run().await.expect("run").expect("admitted").expect("read");
    assert_eq!((report.projects, report.deployments), (3, 3));
    set_switch(KEY, 0, false).await.expect("off");
    MetricsDeployment::query().delete().await.expect("delete");
    assert!(run().await.expect("run").is_none(), "the bundle is off");
    assert_eq!(MetricsDeployment::query().count().await.expect("count"), 0);
    set_switch(KEY, 0, true).await.expect("on");
    assert!(run().await.expect("run").is_some());
}

#[laravel::test]
async fn the_hourly_read_waits_for_gitlab_to_be_configured_req_kpi_01_1_ab94(_app: Application) {
    org().await;
    clear_gitlab("V2").await;
    assert!(run().await.expect("run").is_none());
}

#[laravel::test(app = with_gitlab)]
async fn the_space_of_a_service_is_the_instance_and_an_unknown_one_is_404_req_kpi_02_1_e9d6(_app: Application) {
    let org = org().await;
    let space = inventory::iter::<CommandSpace>
        .into_iter()
        .find(|entry| entry.command == "metrics_reports.show")
        .map(|entry| entry.space);
    let Some(SpaceOf::Object(space_of)) = space else {
        panic!("metrics_reports.show finds its space from the service");
    };
    for (namespace, name, expected) in [
        ("default", "portal", None),
        ("default", "nothing", Some(404)),
        ("other", "portal", Some(404)),
        ("default", "", Some(404)),
    ] {
        let call = Call {
            user: org.head.clone(),
            input: json!({ "namespace": namespace, "name": name })
                .as_object()
                .cloned()
                .unwrap_or_default(),
        };
        let answer = space_of(&call).await;
        let status = answer.as_ref().err().map(|error| error.status().as_u16());
        assert_eq!(status, expected, "{namespace}/{name}");
        if expected.is_none() {
            assert_eq!(answer.ok().flatten(), None, "services lie in no space");
        }
    }
}

#[laravel::test(app = with_gitlab)]
async fn the_hourly_job_stores_what_the_read_brings_req_kpi_01_1_ab94(_app: Application) {
    org().await;
    app::bundles::metrics_reports::sync::ReadDeliveries
        .dispatch_sync()
        .await
        .expect("job");
    assert_eq!(MetricsDeployment::query().count().await.expect("count"), 3);
}

/// Sets the classes of `reference`: data and, when given, KPIs (CLS-01).
async fn classes_of(reference: &str, data: &str, kpi: Option<&str>) {
    let mut values = meta::values_of(reference).await.expect("meta");
    values.insert("confidentiality_data".to_owned(), json!(data));
    match kpi {
        Some(kpi) => values.insert("confidentiality_kpi".to_owned(), json!(kpi)),
        None => values.remove("confidentiality_kpi"),
    };
    meta::store(reference, &values).await.expect("meta");
}

/// CLS-01.3: the KPI class decides who sees a service's metrics, on every
/// door; the data class no longer does. A V3 data class with a V2 KPI
/// class shows the metrics to who is cleared for V2; a V3 KPI class hides
/// them like a missing service (zone N never shows V3).
#[laravel::test(app = with_gitlab)]
async fn the_kpi_class_decides_who_sees_a_services_metrics_req_cls_01_3_ef16(app: Application) {
    let org = org().await;
    recent_deliveries().await;
    app::roles::give_root_role(
        "Kennzahlen und V2",
        |entry| entry.key == "metrics_reports.view" || entry.key == "data_access.read.v2",
        org.member.id,
        org.web.id,
    )
    .await
    .expect("role");
    classes_of("system:default/portal", "V3", Some("V2")).await;
    let (status, listing) = both(&app, &org.member, "metrics_reports.index", &json!({})).await;
    assert_eq!((status, names(&listing)), (200, vec!["portal".to_owned()]), "{listing}");
    let (status, _) = both(&app, &org.member, "metrics_reports.show", &portal()).await;
    assert_eq!(status, 200, "V2 KPIs of a service with V3 data");
    app.get("/service-metrics?service=default/portal")
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("metrics.service.name", "portal");

    classes_of("system:default/portal", "V2", Some("V3")).await;
    let missing = json!({ "namespace": "default", "name": "nothing" });
    let (unknown, unknown_body) = both(&app, &org.member, "metrics_reports.show", &missing).await;
    let (status, body) = both(&app, &org.member, "metrics_reports.show", &portal()).await;
    assert_eq!(
        (status, body),
        (unknown, unknown_body),
        "V3 KPIs hidden like a missing service"
    );
    let (status, listing) = both(&app, &org.member, "metrics_reports.index", &json!({})).await;
    assert_eq!((status, listing), (200, json!({ "services": [] })));
    let (status, listing) = both(&app, &org.head, "metrics_reports.index", &json!({})).await;
    assert_eq!(
        (status, names(&listing)),
        (200, Vec::<String>::new()),
        "also for the department head"
    );

    // Stored before the KPI class: the data class decides (CLS-01.2).
    classes_of("system:default/portal", "V3", None).await;
    let (status, _) = both(&app, &org.member, "metrics_reports.show", &portal()).await;
    assert_eq!(status, 404);
    classes_of("system:default/portal", "V2", None).await;
    let (status, _) = both(&app, &org.member, "metrics_reports.show", &portal()).await;
    assert_eq!(status, 200);
}
