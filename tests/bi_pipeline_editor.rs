//! Bundle `bi-platform`, slice #422 (PIPE-01, PIPE-02, PIPE-07): what the
//! node editor needs from the server. The draft check answers file and spec
//! without saving and with exactly the rights of an import (E1, E3, E5),
//! saving on a `base` version loses no change (E4), and the pages show and
//! offer only what the viewer may see (E2).

mod bi_fixture;
mod doors;

use app::bundles::bi_platform::deploy::DEPLOY;
use app::bundles::bi_platform::pipelines::{AUTHOR, PYTHON, VIEW};
use app::bundles::software_catalog::store_source;
use app::models::User;
use bi_fixture::{Org, call, command, org, person, service};
use laravel::db;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_bi_platform::pipeline::sample::sample;
use ulb_bundle_bi_platform::pipeline::{self, Kind, MAX_BYTES, MAX_NODES, Spec};
use ulb_core::zone::data_access::{READ_V2, READ_V3};

const DRAFT: &str = "bi_platform.pipelines.draft";
const IMPORT: &str = "bi_platform.pipelines.import";
const SHOW: &str = "bi_platform.pipelines.show";

// --- Fixtures ----------------------------------------------------------------

/// A source node reading exactly the catalog service `name` through the
/// command that shows it (#604).
fn source(name: &str) -> String {
    format!(
        "@source(api=\"/api/catalog/component/default/{name}\", services=[\"component:default/{name}\"])\n\
         def bronze_{name}(): ...\n\n\n"
    )
}

/// A valid pipeline: one source per service and one gold node over all.
fn file(key: &str, title: &str, services: &[&str]) -> String {
    let sources: String = services.iter().map(|name| source(name)).collect();
    let inputs: Vec<String> = services.iter().map(|name| format!("bronze_{name}")).collect();
    let tables: Vec<String> = inputs.iter().map(|input| format!("{{{input}}}")).collect();
    format!(
        "\"\"\"A test pipeline.\"\"\"\n\nfrom ulb_pipelines import pipeline, source, sql\n\n\
         pipeline(key=\"{key}\", title=\"{title}\", schedule=None)\n\n\n\
         {sources}@sql(layer=\"gold\")\ndef gold_{key}({}):\n    \"\"\"Rows.\"\"\"\n    return \"\"\"\n        \
         SELECT count(*) AS n FROM {}\n        \"\"\"\n",
        inputs.join(", "),
        tables.join(", ")
    )
}

/// [`file`] over `open` with a Python node.
fn python_file(key: &str) -> String {
    file(key, "Python", &["open"]).replace("source, sql", "python, source, sql")
        + "\n\n@python(layer=\"gold\")\ndef gold_rows(bronze_open):\n    return list(bronze_open)\n"
}

/// The JSON form of the valid file `text`.
fn spec_of(text: &str) -> Value {
    serde_json::to_value(pipeline::parse(text).expect("a valid file")).unwrap()
}

/// Services `open` (V1), `closed` (V2) and `secret` (V3), in the catalog
/// and with their class. The first two belong to different teams.
async fn services(org: &Org) {
    let yaml: Vec<String> = ["secret", "open", "closed"]
        .iter()
        .map(|name| {
            format!(
                "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: {name}\n\
                 spec:\n  type: service\n  lifecycle: production\n  owner: group:default/web\n"
            )
        })
        .collect();
    let read = ulb_bundle_software_catalog::read_file(&yaml.join("---\n")).unwrap();
    assert_eq!(read.entities.len(), 3, "{:?}", read.problems);
    store_source("demo", &read.entities).await.unwrap();
    let [a, b] = &org.teams;
    for (name, class, owner) in [("open", "V1", a), ("closed", "V2", b), ("secret", "V3", a)] {
        service(&format!("component:default/{name}"), class, owner).await;
    }
}

/// A member of the root holding `keys` there.
async fn holder(org: &Org, keys: &[&str]) -> User {
    person(&org.root, keys, &org.root, &org.root).await
}

async fn draft(app: &Application, user: &User, input: &Value) -> (u16, Value) {
    call(app, user, DRAFT, input).await
}

/// The answer of a draft that is refused: `200`, no file, no spec and at
/// least one problem, each with a line and a reason.
fn problems(answer: &(u16, Value), what: &str) -> Vec<(u64, String)> {
    let (status, body) = answer;
    assert_eq!(*status, 200, "{what}: {body}");
    assert_eq!((&body["file"], &body["spec"]), (&Value::Null, &Value::Null), "{what}");
    let found: Vec<(u64, String)> = body["problems"]
        .as_array()
        .unwrap_or_else(|| panic!("{what}: no problems in {body}"))
        .iter()
        .map(|problem| {
            let reason = problem["reason"].as_str().expect("a reason").to_owned();
            (problem["line"].as_u64().expect("a line"), reason)
        })
        .collect();
    assert!(!found.is_empty(), "{what}: neither a result nor a problem");
    assert!(found.iter().all(|(_, reason)| !reason.is_empty()), "{what}: {found:?}");
    found
}

#[derive(Debug, Clone, Copy)]
enum Door {
    Rest,
    Mcp,
}

const DOORS: [Door; 2] = [Door::Rest, Door::Mcp];

/// Imports `text`, based on version `base` when given, on one door.
async fn save(app: &Application, user: &User, door: Door, text: &str, base: Option<Value>) -> (u16, Value) {
    let mut input = json!({ "file": text });
    if let Some(base) = base {
        input["base"] = base;
    }
    match door {
        Door::Rest => doors::rest(app, user, command(IMPORT), &input).await,
        Door::Mcp => doors::tool(app, user, command(IMPORT), &input).await,
    }
}

/// Imports `text` without a base and expects success.
async fn plant(app: &Application, user: &User, text: &str) {
    let (status, body) = save(app, user, Door::Rest, text, None).await;
    assert_eq!(status, 201, "{body}");
}

/// Version and title of pipeline `key` as `user` sees them.
async fn latest(app: &Application, user: &User, key: &str) -> (i64, String) {
    let (status, body) = call(app, user, SHOW, &json!({ "key": key })).await;
    assert_eq!(status, 200, "{key}: {body}");
    (
        body["version"].as_i64().unwrap(),
        body["title"].as_str().unwrap().to_owned(),
    )
}

/// The rows `(day, state, channel, tickets)` the pipeline runner writes to
/// `gold_v2.opac_tickets_per_day` from the demo fixtures for the deployed
/// pipelines `list`, in a transaction that is rolled back.
async fn gold_rows(list: &Value) -> Vec<(String, String, String, i64)> {
    use laravel::db::sqlx::Connection as _;
    let path = std::env::temp_dir().join(format!("ulb-editor-{}.json", std::process::id()));
    std::fs::write(&path, list.to_string()).unwrap();
    let out = std::process::Command::new("python3")
        .args(["-I", "-B", "bi/dags/ulb_plan.py", path.to_str().unwrap()])
        .args(["--plain", "--fixtures", "bi/pipelines/fixtures/opac_tickets"])
        .output()
        .expect("python3 runs");
    std::fs::remove_file(&path).unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let plan = String::from_utf8(out.stdout).unwrap();
    let database: String = db::query!("SELECT current_database()").scalar().await.unwrap().unwrap();
    let config = laravel::config();
    let laravel::config::database::Source::Url(url) = &config.database.connections[&config.database.default].source
    else {
        panic!("the test database is configured by URL");
    };
    let options: db::sqlx::postgres::PgConnectOptions = url.parse().unwrap();
    let mut session = db::sqlx::postgres::PgConnection::connect_with(&options.database(&database))
        .await
        .unwrap();
    let mut tx = session.begin().await.unwrap();
    db::sqlx::raw_sql(db::sqlx::AssertSqlSafe(plan))
        .execute(&mut *tx)
        .await
        .expect("the plan runs");
    let rows = db::sqlx::query_as(
        "SELECT day::text, state, channel, ticket_count FROM gold_v2.opac_tickets_per_day ORDER BY day, state, channel",
    )
    .fetch_all(&mut *tx)
    .await
    .expect("the gold table of class V2");
    tx.rollback().await.unwrap();
    rows
}

/// How many pipelines and versions are stored, hidden ones included.
async fn stored() -> (i64, i64) {
    let pipelines: Option<i64> = db::query!("SELECT count(*) FROM bi_pipelines").scalar().await.unwrap();
    let versions: Option<i64> = db::query!("SELECT count(*) FROM bi_pipeline_versions")
        .scalar()
        .await
        .unwrap();
    (pipelines.unwrap(), versions.unwrap())
}

// --- The draft check ---------------------------------------------------------

/// The demo pipeline goes from file to nodes and back without a change, and
/// both ways answer the same; nothing is saved.
#[laravel::test]
async fn a_draft_turns_the_demo_file_into_nodes_and_back(app: Application) {
    let org = org().await;
    service("component:default/opac", "V1", &org.teams[0]).await;
    let author = holder(&org, &[AUTHOR]).await;
    let text = std::fs::read_to_string("bi/pipelines/opac_tickets.py")
        .unwrap()
        .replace("\"/api/tickets\"", "\"/api/catalog/component/default/opac\"");
    let (status, from_file) = draft(&app, &author, &json!({ "file": text })).await;
    assert_eq!(status, 200, "{from_file}");
    assert_eq!(
        from_file,
        json!({ "file": text, "spec": spec_of(&text), "problems": [] })
    );
    let (status, from_spec) = draft(&app, &author, &json!({ "spec": from_file["spec"] })).await;
    assert_eq!(status, 200, "{from_spec}");
    assert_eq!(from_spec, from_file, "file and spec are one draft");

    // Code typed by hand comes back in the canonical form.
    let typed = text.replace("title=\"OPAC tickets per day\"", "title='OPAC tickets per day'");
    assert_ne!(typed, text);
    let (_, canonical) = draft(&app, &author, &json!({ "file": typed })).await;
    assert_eq!(canonical, from_file);
    assert_eq!(stored().await, (0, 0), "a draft check never saves");
}

/// A pipeline of nodes alone fills a layer: the editor sends only the
/// nodes, the file the platform writes from them is saved, deployed by a
/// second person and run, and the gold table holds the rows of the demo.
#[laravel::test]
async fn a_pipeline_of_nodes_fills_the_gold_layer_req_pipe_06_3_6712(app: Application) {
    let org = org().await;
    service("component:default/opac", "V2", &org.teams[0]).await;
    let author = holder(&org, &[AUTHOR, READ_V2]).await;
    let second = holder(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let nodes = spec_of(&std::fs::read_to_string("bi/pipelines/opac_tickets.py").unwrap());
    let (status, drafted) = draft(&app, &author, &json!({ "spec": nodes })).await;
    assert_eq!(status, 200, "{drafted}");
    let file = drafted["file"].as_str().expect("a file written from the nodes");
    let (status, saved) = save(&app, &author, Door::Rest, file, Some(json!(0))).await;
    assert_eq!(status, 201, "{saved}");
    let deploy = json!({ "key": "opac_tickets", "version": 1 });
    let (status, body) = doors::rest(&app, &second, command("bi_platform.pipelines.deploy"), &deploy).await;
    assert_eq!(status, 201, "{body}");
    let (status, body) = call(&app, &second, "bi_platform.pipelines.deployed", &json!({})).await;
    assert_eq!(status, 200, "{body}");
    let expected = [
        ("2026-12-14", "closed", "portal", 1),
        ("2026-12-14", "open", "mail", 2),
        ("2026-12-15", "open", "portal", 1),
    ];
    let expected: Vec<(String, String, String, i64)> = expected
        .iter()
        .map(|(day, state, channel, count)| ((*day).to_owned(), (*state).to_owned(), (*channel).to_owned(), *count))
        .collect();
    assert_eq!(gold_rows(&body["pipelines"]).await, expected);
}

/// The router takes a path with and without a slash at its end; both keep
/// the spaces and empty texts of a spec.
#[laravel::test]
async fn every_path_form_of_the_draft_keeps_a_spec_as_sent(app: Application) {
    let org = org().await;
    services(&org).await;
    let author = holder(&org, &[AUTHOR]).await;
    let text = file("forms", "Formen", &["open"]);
    let mut spec = pipeline::parse(&text).unwrap();
    spec.nodes[0].doc = String::new();
    if let Kind::Sql { sql, .. } = &mut spec.nodes[1].kind {
        sql.push_str("  ");
    }
    let expected = json!({ "file": pipeline::write(&spec), "spec": spec, "problems": [] });
    let path = command(DRAFT).path;
    for form in [path.to_owned(), format!("{path}/")] {
        let response = app
            .post(form.clone())
            .acting_as(&author)
            .json(json!({ "spec": spec }))
            .await;
        assert_eq!(response.status().as_u16(), 200, "{form}: {}", response.text());
        assert_eq!(response.json(), expected, "{form}");
    }
    for form in ["/mcp", "/mcp/"] {
        let params = json!({ "name": DRAFT, "arguments": { "spec": spec } });
        let response = app
            .post(form)
            .acting_as(&author)
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", doors::MODERN)
            .header("mcp-method", "tools/call")
            .header("mcp-name", DRAFT)
            .json(doors::mcp_request(1, "tools/call", params))
            .await;
        assert_eq!(response.status().as_u16(), 200, "{form}: {}", response.text());
        assert_eq!(response.json()["result"]["structuredContent"], expected, "{form}");
    }
}

/// A source path that names no source of the platform, or data of a
/// service the node does not name, is a problem of the draft in the words
/// the import refuses it with (#604); a right that is missing comes first.
#[laravel::test]
async fn a_draft_names_an_unbound_source_as_the_import_does(app: Application) {
    let org = org().await;
    services(&org).await;
    let author = holder(&org, &[AUTHOR]).await;
    let good = file("bound", "Quelle", &["open"]);
    for path in ["/api/unknown", "/api/catalog/component/default/closed"] {
        let text = good.replace("/api/catalog/component/default/open", path);
        assert_ne!(text, good);
        let (status, refused) = save(&app, &author, Door::Rest, &text, None).await;
        assert_eq!(status, 422, "{path}: {refused}");
        for input in [json!({ "file": text }), json!({ "spec": spec_of(&text) })] {
            let found = problems(&draft(&app, &author, &input).await, path);
            let reasons: Vec<String> = found.into_iter().map(|(_, reason)| reason).collect();
            assert_eq!(refused["message"], json!(reasons.join("\n")), "{input}");
        }
        let hidden = text.replace("component:default/open", "component:default/secret");
        assert_eq!(draft(&app, &author, &json!({ "file": hidden })).await.0, 403, "{path}");
    }
}

/// The generated pipeline of `seed` with each source bound to a service of
/// its own (#604).
fn bound(seed: u64) -> Spec {
    let mut spec = sample(seed);
    for (index, node) in spec.nodes.iter_mut().enumerate() {
        if let Kind::Source { api, services } = &mut node.kind {
            *api = format!("/api/catalog/component/default/s{index}");
            *services = vec![format!("component:default/s{index}")];
        }
    }
    spec
}

/// Every shape the format knows (Python nodes, inputs of other pipelines,
/// no schedule, nodes without a description) survives both directions: the
/// input middleware neither trims a text nor turns an empty one into null.
#[laravel::test]
async fn generated_drafts_survive_both_directions(app: Application) {
    let org = org().await;
    for index in 0..13 {
        service(&format!("component:default/s{index}"), "V1", &org.teams[0]).await;
    }
    let author = holder(&org, &[AUTHOR, PYTHON]).await;
    let specs: Vec<Spec> = (0..12).map(bound).collect();
    assert!(
        specs
            .iter()
            .flat_map(|spec| &spec.nodes)
            .any(|node| node.doc.is_empty()),
        "a node without a description is among them"
    );
    assert!(
        specs
            .iter()
            .flat_map(|spec| &spec.nodes)
            .any(|node| matches!(&node.kind, Kind::Sql { sql, .. } if sql.trim() != sql)),
        "a query with spaces at its end is among them"
    );
    for spec in specs {
        let expected = json!({ "file": pipeline::write(&spec), "spec": spec, "problems": [] });
        for input in [json!({ "spec": spec }), json!({ "file": pipeline::write(&spec) })] {
            let (status, body) = draft(&app, &author, &input).await;
            assert_eq!(status, 200, "{body}");
            assert_eq!(body, expected, "{input}");
        }
    }
}

#[laravel::test]
async fn a_draft_takes_exactly_one_of_file_and_spec(app: Application) {
    let org = org().await;
    services(&org).await;
    let author = holder(&org, &[AUTHOR]).await;
    let text = file("single", "Eins", &["open"]);
    for (what, input) in [
        ("none", json!({})),
        ("both", json!({ "file": text, "spec": spec_of(&text) })),
        ("a list as spec", json!({ "spec": [spec_of(&text)] })),
        ("a text as spec", json!({ "spec": text })),
        ("an object as file", json!({ "file": spec_of(&text) })),
    ] {
        let (status, body) = draft(&app, &author, &input).await;
        assert_eq!(status, 422, "{what}: {body}");
    }
}

/// A problem in the code names its line, one in a spec its node; both are
/// answers, not errors, so the editor keeps the draft.
#[laravel::test]
async fn a_draft_with_problems_names_the_line_or_the_node(app: Application) {
    let org = org().await;
    services(&org).await;
    let author = holder(&org, &[AUTHOR]).await;
    let text = file("broken", "Kaputt", &["open"]);
    let wrong = text.replace("@source(", "@load(");
    let line = 1 + wrong.lines().position(|line| line.starts_with("@load(")).unwrap() as u64;
    let found = problems(&draft(&app, &author, &json!({ "file": wrong })).await, "code");
    assert!(
        found.iter().any(|(at, reason)| *at == line && reason.contains("@load")),
        "expected line {line}: {found:?}"
    );

    let mut spec = spec_of(&text);
    spec["nodes"][1]["sql"] = json!("SELECT count(*) AS n FROM {bronze_gone}");
    let found = problems(&draft(&app, &author, &json!({ "spec": spec })).await, "nodes");
    assert!(
        found
            .iter()
            .any(|(_, reason)| reason.contains("gold_broken") && reason.contains("bronze_gone")),
        "{found:?}"
    );
}

/// Specs that are no pipeline, or that no file can hold (E5).
fn malformed() -> Vec<(&'static str, Value)> {
    let good = spec_of(&file("odd", "Seltsam", &["open"]));
    let with = |pointer: &str, value: Value| {
        let mut spec = good.clone();
        *spec.pointer_mut(pointer).unwrap_or_else(|| panic!("no {pointer}")) = value;
        spec
    };
    let without = |pointer: &str, field: &str| {
        let mut spec = good.clone();
        let object = spec.pointer_mut(pointer).and_then(Value::as_object_mut).unwrap();
        object.remove(field).unwrap_or_else(|| panic!("no {field}"));
        spec
    };
    let mut nested = json!([]);
    for _ in 0..60 {
        nested = json!([nested]);
    }
    vec![
        ("empty", json!({})),
        ("no nodes field", without("", "nodes")),
        ("no key", without("", "key")),
        ("node without a name", without("/nodes/0", "name")),
        ("node without a kind", without("/nodes/0", "kind")),
        ("sql without its query", without("/nodes/1", "sql")),
        ("nodes is a text", with("/nodes", json!("x"))),
        ("nodes nested deeply", with("/nodes", nested)),
        ("no node at all", with("/nodes", json!([]))),
        ("a node is null", with("/nodes/0", Value::Null)),
        ("key is a number", with("/key", json!(7))),
        ("key is a path", with("/key", json!("../x"))),
        ("another format", with("/format", json!("ulb-pipeline/9"))),
        ("unknown schedule", with("/schedule", json!("@monthly"))),
        ("unknown kind", with("/nodes/0/kind", json!("shell"))),
        ("unknown layer", with("/nodes/1/layer", json!("platinum"))),
        ("layer against the name", with("/nodes/1/layer", json!("silver"))),
        ("sql writes bronze", with("/nodes/1/layer", json!("bronze"))),
        ("NUL in the title", with("/title", json!("a\u{0}b"))),
        ("line break in the title", with("/title", json!("a\nb"))),
        (
            "escape character in a text",
            with("/nodes/0/doc", json!("a\u{1b}[31mb")),
        ),
        (
            "closing quotes in a text",
            with("/doc", json!("a\"\"\"\nimport os\n\"\"\"b")),
        ),
        ("code in the api", with("/nodes/0/api", json!("/api/x\")\nimport os"))),
        (
            "code in a service",
            with("/nodes/0/services", json!(["x\"])\nimport os"])),
        ),
        (
            "code in a name",
            with("/nodes/0/name", json!("bronze_a(): ...\nimport os")),
        ),
        (
            "carriage return in the query",
            with("/nodes/1/sql", json!("SELECT 1\r, 2 FROM {bronze_open}")),
        ),
        (
            "line separator in the query",
            with("/nodes/1/sql", json!("SELECT 1\u{2028}, 2 FROM {bronze_open}")),
        ),
        (
            "closing quotes in the query",
            with("/nodes/1/sql", json!("SELECT 1 FROM {bronze_open}\"\"\"\nimport os")),
        ),
    ]
}

#[laravel::test]
async fn a_malformed_spec_is_a_problem_and_never_an_error(app: Application) {
    let org = org().await;
    services(&org).await;
    // A person of their own for each spec: a draft counts towards the write limit (#237).
    for (what, spec) in malformed() {
        let author = holder(&org, &[AUTHOR, PYTHON]).await;
        problems(&draft(&app, &author, &json!({ "spec": spec })).await, what);
    }
    // What is no spec at all belongs to no line.
    let author = holder(&org, &[AUTHOR, PYTHON]).await;
    for (what, spec) in malformed().into_iter().take(6) {
        let found = problems(&draft(&app, &author, &json!({ "spec": spec })).await, what);
        assert!(found.iter().all(|(line, _)| *line == 0), "{what}: {found:?}");
    }
}

/// A pipeline of `count` source nodes named `<prefix><n>`, more than a file
/// may hold.
fn crowded(count: usize, prefix: &str) -> Value {
    let mut spec = spec_of(&file("crowd", "Viele", &["open"]));
    let node = spec["nodes"][0].clone();
    let nodes = (0..count)
        .map(|index| {
            let mut node = node.clone();
            node["name"] = json!(format!("{prefix}{index}"));
            node
        })
        .collect();
    spec["nodes"] = Value::Array(nodes);
    spec
}

/// The size limit of a file counts for a spec and for the file written from
/// it, on both doors.
#[laravel::test]
async fn a_spec_larger_than_a_file_may_be_is_refused(app: Application) {
    let org = org().await;
    services(&org).await;
    let author = holder(&org, &[AUTHOR]).await;
    let small = spec_of(&file("large", "Groß", &["open"]));
    let mut long_text = small.clone();
    long_text["doc"] = json!("x".repeat(MAX_BYTES + 1));
    // Small as JSON, but each short line gains eight spaces in the file.
    let mut many_lines = small.clone();
    many_lines["nodes"][1]["sql"] = json!(format!("SELECT\n{}1\nFROM {{bronze_open}}", "1,\n".repeat(30_000)));
    assert!(many_lines.to_string().len() < MAX_BYTES, "the JSON is within the limit");
    for (what, spec) in [
        ("a long text", long_text),
        ("many short lines", many_lines),
        ("one node too many", crowded(MAX_NODES + 1, "bronze_n")),
    ] {
        problems(&draft(&app, &author, &json!({ "spec": spec })).await, what);
    }
    // The largest number of nodes itself is allowed.
    let (status, body) = draft(&app, &author, &json!({ "spec": crowded(MAX_NODES, "bronze_n") })).await;
    assert_eq!((status, &body["problems"]), (200, &json!([])));
    let code = file("large", &"x".repeat(MAX_BYTES), &["open"]);
    let (status, body) = draft(&app, &author, &json!({ "file": code })).await;
    assert!(
        status == 422 || (status == 200 && body["file"].is_null() && body["problems"][0].is_object()),
        "{status}"
    );
}

/// Too many nodes (E5) are refused by their number, before any check of the
/// single nodes: the search for a cycle grows with the square of their
/// number (10000 nodes took 15 s), and an answer with a problem per node
/// would be larger than the request. A longer list than a valid pipeline has
/// nodes shows that the nodes were checked.
#[laravel::test]
async fn a_huge_spec_is_refused_by_its_size_alone(app: Application) {
    let org = org().await;
    services(&org).await;
    let author = holder(&org, &[AUTHOR]).await;
    for count in [2_000, 100_000] {
        let response = app
            .post(command(DRAFT).path)
            .acting_as(&author)
            .json(json!({ "spec": crowded(count, "falsch") }))
            .await;
        let status = response.status().as_u16();
        assert!([200, 413, 422].contains(&status), "{count} nodes: {status}");
        if status == 200 {
            let found = problems(&(status, response.json()), "many nodes");
            assert!(found.len() <= MAX_NODES, "{count} nodes: {} problems", found.len());
        }
    }
}

/// The files of the rights table with their names.
fn table_files() -> [(&'static str, String); 7] {
    [
        ("v1", file("t_open", "Offen", &["open"])),
        ("v2", file("t_closed", "Zu", &["closed"])),
        ("v3", file("t_secret", "Geheim", &["secret"])),
        ("v1 and v2", file("t_mixed", "Beide", &["open", "closed"])),
        // Not in the catalog: counts as V2 of the root (#370).
        ("unknown", file("t_unknown", "Unbekannt", &["nowhere"])),
        ("python", python_file("t_python")),
        (
            "broken",
            file("t_broken", "Kaputt", &["closed"]).replace("SELECT", "DELETE"),
        ),
    ]
}

/// The spec of a table file; the broken one keeps its forbidden query.
fn table_spec(text: &str) -> Value {
    let mut spec = spec_of(&text.replace("DELETE", "SELECT"));
    if text.contains("DELETE") {
        let sql = spec["nodes"][1]["sql"].as_str().unwrap().replace("SELECT", "DELETE");
        spec["nodes"][1]["sql"] = json!(sql);
    }
    spec
}

/// Draft check (file and spec) and import of every table file as `user`:
/// allowed, refused and forbidden alike. Returns the statuses of the import.
async fn same_rights(app: &Application, user: &User, who: &str) -> Vec<u16> {
    let mut answers = Vec::new();
    for (what, text) in table_files() {
        let from_file = draft(app, user, &json!({ "file": text })).await;
        let from_spec = draft(app, user, &json!({ "spec": table_spec(&text) })).await;
        let (saved, body) = save(app, user, Door::Rest, &text, None).await;
        for (form, answer) in [("file", from_file), ("spec", from_spec)] {
            let context = format!("{who}, {what} as {form}: draft {}, import {saved} {body}", answer.1);
            match saved {
                201 => assert_eq!((answer.0, &answer.1["problems"]), (200, &json!([])), "{context}"),
                422 => drop(problems(&answer, &context)),
                _ => {
                    assert_eq!(answer.0, saved, "{context}");
                    let shown = answer.1.to_string();
                    assert!(!shown.contains("SELECT"), "a refusal carries no draft: {shown}");
                }
            }
        }
        answers.push(saved);
    }
    answers
}

/// E1: whoever may not save a draft may not check it either, and the check
/// refuses nothing an import takes, for every person and every file.
#[laravel::test]
async fn the_draft_check_has_exactly_the_rights_of_an_import(app: Application) {
    let org = org().await;
    services(&org).await;
    let forbidden = [403; 7];
    for (who, keys, expected) in [
        ("nobody", &[][..], forbidden),
        ("viewer", &[VIEW, READ_V2], forbidden),
        ("deployer", &[DEPLOY, READ_V2], forbidden),
        ("python without author", &[PYTHON, READ_V2], forbidden),
        ("author", &[AUTHOR], [201, 403, 403, 403, 403, 403, 422]),
        ("python author", &[AUTHOR, PYTHON], [201, 403, 403, 403, 403, 201, 422]),
        ("V2 author", &[AUTHOR, READ_V2], [201, 201, 403, 201, 201, 403, 422]),
        // V3 data never enters the warehouse of zone N (P2). Mixed, closed
        // and unknown are visible to a V3 clearance.
        ("V3 author", &[AUTHOR, READ_V3], [201, 201, 403, 201, 201, 403, 422]),
    ] {
        let user = holder(&org, keys).await;
        assert_eq!(same_rights(&app, &user, who).await, expected, "{who}");
    }
    let [team, _] = &org.teams;
    let elsewhere = person(&org.root, &[AUTHOR], team, &org.root).await;
    assert_eq!(same_rights(&app, &elsewhere, "author on a team").await, forbidden);
}

/// E3: the key of a pipeline the author may not see answers exactly like a
/// free one, so the check tells nobody that the pipeline exists.
#[laravel::test]
async fn a_hidden_key_answers_like_a_free_one(app: Application) {
    let org = org().await;
    services(&org).await;
    let owner = holder(&org, &[AUTHOR, READ_V2]).await;
    plant(&app, &owner, &file("hidden", "Verborgen", &["closed"])).await;
    let author = holder(&org, &[AUTHOR]).await;
    let (status, _) = call(&app, &author, SHOW, &json!({ "key": "hidden" })).await;
    assert_eq!(status, 404, "hidden from the author");
    let (hidden, free) = (file("hidden", "Meine", &["open"]), file("vacant", "Meine", &["open"]));
    for (taken, unused) in [
        (json!({ "file": hidden }), json!({ "file": free })),
        (json!({ "spec": spec_of(&hidden) }), json!({ "spec": spec_of(&free) })),
        (
            json!({ "file": hidden.replace("SELECT", "DELETE") }),
            json!({ "file": free.replace("SELECT", "DELETE") }),
        ),
    ] {
        let (taken, unused) = (draft(&app, &author, &taken).await, draft(&app, &author, &unused).await);
        assert_eq!(taken.0, 200, "{}", taken.1);
        assert_eq!(taken.1.to_string().replace("hidden", "vacant"), unused.1.to_string());
    }
}

// --- Saving on a base version ------------------------------------------------

/// E4: a save based on another version than the latest changes nothing, not
/// even the title, on both doors.
#[laravel::test]
async fn a_save_on_an_old_base_is_refused_and_changes_nothing(app: Application) {
    let org = org().await;
    services(&org).await;
    let author = holder(&org, &[AUTHOR]).await;
    for (door, key) in [(Door::Rest, "rest_key"), (Door::Mcp, "mcp_key")] {
        let titled = |title: &str| file(key, title, &["open"]);
        let before = stored().await;
        let (status, body) = save(&app, &author, door, &titled("Zu früh"), Some(json!(1))).await;
        assert_eq!(status, 409, "{door:?}, a version of nothing: {body}");
        assert_eq!(stored().await, before, "{door:?}: no pipeline without a version");

        for base in [0, 1] {
            let title = format!("Fassung {}", base + 1);
            let (status, body) = save(&app, &author, door, &titled(&title), Some(json!(base))).await;
            assert_eq!(
                (status, body["version"].as_i64()),
                (201, Some(base + 1)),
                "{door:?}: {body}"
            );
        }
        for base in [0, 1, 3, 99] {
            let (status, body) = save(&app, &author, door, &titled("Verloren"), Some(json!(base))).await;
            assert_eq!(status, 409, "{door:?}, base {base}: {body}");
            assert_eq!(
                latest(&app, &author, key).await,
                (2, "Fassung 2".to_owned()),
                "{door:?}"
            );
        }
        let (status, body) = save(&app, &author, door, &titled("Ohne Basis"), None).await;
        assert_eq!((status, body["version"].as_i64()), (201, Some(3)), "{door:?}: {body}");
        for base in [json!(-1), json!(1.5), json!("neu")] {
            let (status, body) = save(&app, &author, door, &titled("Falsch"), Some(base)).await;
            assert_eq!(status, 422, "{door:?}: {body}");
        }
        assert_eq!(latest(&app, &author, key).await, (3, "Ohne Basis".to_owned()));
    }
}

/// A base tells no more about a hidden pipeline than an import without one.
#[laravel::test]
async fn a_base_tells_nothing_about_a_hidden_pipeline(app: Application) {
    let org = org().await;
    services(&org).await;
    let owner = holder(&org, &[AUTHOR, READ_V2]).await;
    plant(&app, &owner, &file("hidden", "Verborgen", &["closed"])).await;
    let author = holder(&org, &[AUTHOR]).await;
    let text = file("hidden", "Gekapert", &["open"]);
    for door in DOORS {
        let without = save(&app, &author, door, &text, None).await;
        assert_eq!(without.0, 404, "{door:?}: {}", without.1);
        for base in [0, 1, 7] {
            let with = save(&app, &author, door, &text, Some(json!(base))).await;
            assert_eq!(with, without, "{door:?}, base {base}");
        }
    }
    assert_eq!(latest(&app, &owner, "hidden").await, (1, "Verborgen".to_owned()));
}

/// Of four saves at once with the same base one wins; the others are told,
/// and the pipeline carries the winner's title.
async fn one_winner(app: &Application, author: &User, door: Door, key: &str, base: i64) {
    let texts: Vec<String> = (0..4)
        .map(|n| file(key, &format!("Zugleich {base}-{n}"), &["open"]))
        .collect();
    let saves = texts
        .iter()
        .map(|text| save(app, author, door, text, Some(json!(base))));
    let answers = app::testing::at_once(saves).await;
    let mut statuses: Vec<u16> = answers.iter().map(|(status, _)| *status).collect();
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409, 409, 409], "{door:?}, base {base}: {answers:?}");
    let winner = answers.iter().position(|(status, _)| *status == 201).unwrap();
    assert_eq!(
        latest(app, author, key).await,
        (base + 1, format!("Zugleich {base}-{winner}")),
        "{door:?}, base {base}: a refused save leaves no title behind"
    );
}

#[laravel::test]
async fn of_saves_at_once_with_one_base_exactly_one_wins(app: Application) {
    let org = org().await;
    services(&org).await;
    let author = holder(&org, &[AUTHOR]).await;
    for (door, key) in [(Door::Rest, "rest_race"), (Door::Mcp, "mcp_race")] {
        for base in 0..3 {
            one_winner(&app, &author, door, key, base).await;
        }
    }
    assert_eq!(stored().await, (2, 6));
}

// --- The pages ---------------------------------------------------------------

/// The editor's prop `name` on `path`, which must open for `user`.
async fn editor(app: &Application, user: &User, path: &str, name: &str) -> Value {
    let response = app.get(path).acting_as(user).await;
    let page = response.assert_ok().assert_inertia();
    let page = page.component("bi/PipelineEditor");
    page.prop(name)
        .cloned()
        .unwrap_or_else(|| panic!("{path}: no prop `{name}`"))
}

/// The page shows the latest version and says what the viewer may do.
#[laravel::test]
async fn the_editor_page_shows_the_latest_version_and_the_rights(app: Application) {
    let org = org().await;
    services(&org).await;
    let author = holder(&org, &[AUTHOR]).await;
    plant(&app, &author, &file("shown", "Alt", &["open"])).await;
    plant(&app, &author, &file("shown", "Neu", &["open"])).await;
    let (_, exported) = call(
        &app,
        &author,
        "bi_platform.pipelines.export",
        &json!({ "key": "shown" }),
    )
    .await;
    let mut expected = json!({
        "key": "shown", "title": "Neu", "version": 2,
        "spec": exported["spec"], "file": exported["file"], "gitLinked": false,
    });
    let path = "/bi/pipelines/shown";
    let python = holder(&org, &[AUTHOR, PYTHON]).await;
    let viewer = holder(&org, &[VIEW]).await;
    let deployer = holder(&org, &[DEPLOY]).await;
    for (who, user, may_author, may_python) in [
        ("author", &author, true, false),
        ("python author", &python, true, true),
        ("viewer", &viewer, false, false),
        ("deployer", &deployer, false, false),
    ] {
        assert_eq!(editor(&app, user, path, "pipeline").await, expected, "{who}");
        assert_eq!(editor(&app, user, path, "mayAuthor").await, json!(may_author), "{who}");
        assert_eq!(editor(&app, user, path, "mayPython").await, json!(may_python), "{who}");
    }
    db::query!("UPDATE bi_pipelines SET git_path = 'shown.py' WHERE key = 'shown'")
        .statement()
        .await
        .unwrap();
    expected["gitLinked"] = json!(true);
    assert_eq!(editor(&app, &author, path, "pipeline").await, expected);
}

/// Hidden, missing and forbidden pipelines answer the same `404`; a new
/// pipeline needs the author key.
#[laravel::test]
async fn the_editor_pages_open_only_for_who_may_see_them(app: Application) {
    let org = org().await;
    services(&org).await;
    let owner = holder(&org, &[AUTHOR, READ_V2]).await;
    plant(&app, &owner, &file("open_one", "Offen", &["open"])).await;
    plant(&app, &owner, &file("hidden", "Verborgen", &["closed"])).await;
    // An older version keeps a pipeline hidden (every version counts).
    plant(&app, &owner, &file("former", "Alt", &["closed"])).await;
    plant(&app, &owner, &file("former", "Neu", &["open"])).await;
    let author = holder(&org, &[AUTHOR]).await;
    let viewer = holder(&org, &[VIEW]).await;
    let nobody = holder(&org, &[]).await;
    for (user, key, status) in [
        (&author, "open_one", 200),
        (&viewer, "open_one", 200),
        (&nobody, "open_one", 404),
        (&author, "hidden", 404),
        (&author, "former", 404),
        (&author, "missing", 404),
        (&nobody, "missing", 404),
        (&author, "Kein-Schluessel", 404),
        (&owner, "hidden", 200),
        (&owner, "former", 200),
    ] {
        let response = app.get(format!("/bi/pipelines/{key}")).acting_as(user).await;
        assert_eq!(response.status().as_u16(), status, "{key}");
    }
    for user in [&viewer, &nobody] {
        app.get("/bi/new-pipeline").acting_as(user).await.assert_forbidden();
    }
    let new = "/bi/new-pipeline";
    assert_eq!(editor(&app, &author, new, "pipeline").await, Value::Null);
    assert_eq!(editor(&app, &author, new, "mayAuthor").await, json!(true));
    assert_eq!(editor(&app, &author, new, "mayPython").await, json!(false));
}

/// E2: the editor offers exactly the services whose data the author may
/// load, sorted, on both pages.
#[laravel::test]
async fn the_editor_offers_only_services_within_the_clearance(app: Application) {
    let org = org().await;
    services(&org).await;
    let author = holder(&org, &[AUTHOR]).await;
    plant(&app, &author, &file("base", "Basis", &["open"])).await;
    let open = "component:default/open";
    let closed = "component:default/closed";
    for (who, keys, expected) in [
        ("V1", &[AUTHOR][..], json!([open])),
        ("V2", &[AUTHOR, READ_V2], json!([closed, open])),
        ("V3", &[AUTHOR, READ_V3], json!([closed, open])),
    ] {
        let user = holder(&org, keys).await;
        for path in ["/bi/new-pipeline", "/bi/pipelines/base"] {
            assert_eq!(editor(&app, &user, path, "services").await, expected, "{who} on {path}");
        }
    }
}

/// `/bi` lists the pipelines a person may see and offers a new one to
/// authors; who holds no pipeline key finds nothing of it.
#[laravel::test]
async fn the_overview_lists_pipelines_only_for_holders_of_a_key(app: Application) {
    let org = org().await;
    services(&org).await;
    let owner = holder(&org, &[AUTHOR, READ_V2]).await;
    plant(&app, &owner, &file("open_one", "Alt", &["open"])).await;
    plant(&app, &owner, &file("open_one", "Offen", &["open"])).await;
    plant(&app, &owner, &file("closed_one", "Zu", &["closed"])).await;
    let open = json!({ "key": "open_one", "title": "Offen", "version": 2 });
    let closed = json!({ "key": "closed_one", "title": "Zu", "version": 1 });
    // An older version keeps a pipeline hidden (every version counts).
    plant(&app, &owner, &file("former", "Alt", &["closed"])).await;
    plant(&app, &owner, &file("former", "Neu", &["open"])).await;
    let former = json!({ "key": "former", "title": "Neu", "version": 2 });
    let author = holder(&org, &[AUTHOR]).await;
    let viewer = holder(&org, &[VIEW]).await;
    let reader = holder(&org, &[READ_V2]).await;
    for (who, user, pipelines, may_author) in [
        ("owner", &owner, json!([closed, former, open]), true),
        ("author", &author, json!([open]), true),
        ("viewer", &viewer, json!([open]), false),
        ("no pipeline key", &reader, json!([]), false),
    ] {
        let page = app.get("/bi").acting_as(user).await.assert_ok().assert_inertia();
        let page = page.component("bi/Index");
        assert_eq!(page.prop("pipelines"), Some(&pipelines), "{who}");
        assert_eq!(page.prop("mayAuthorPipelines"), Some(&json!(may_author)), "{who}");
    }
}
