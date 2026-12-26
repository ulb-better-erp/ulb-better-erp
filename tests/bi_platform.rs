//! Bundle `bi-platform`, slice #370 (BI-06, DAC-02): the dataset registry
//! and its gate. A dataset is shown when the zone admits the highest data
//! class of its source services and the viewer's clearance on every
//! source's owning unit reaches that source's class; hidden and missing
//! datasets answer the same on REST and MCP. The pure rules are tested in
//! `crates/core/src/data_access_tests.rs` and the bundle crate.

mod doors;

use app::bundles::bi_platform::{
    DASHBOARD_READS, DASHBOARD_WRITES, GATED_POST_READS, GATED_READS, KEY, UNGATED_READS, writes,
};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{Command, Method, set_switch};
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_core::zone::data_access::{READ_V2, READ_V3};

struct Org {
    root: OrgUnit,
    teams: [OrgUnit; 2],
}

async fn unit(parent: Option<&OrgUnit>, name: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: name,
        label: name,
        isolated: false,
        owns_services: true
    })
    .await
    .unwrap();
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
    .unwrap()
}

async fn org() -> Org {
    let root = unit(None, "wurzel").await;
    let first = unit(Some(&root), "team-a").await;
    let second = unit(Some(&root), "team-b").await;
    Org {
        root,
        teams: [first, second],
    }
}

/// A member of `member_of` holding `keys` on `on`.
async fn person(member_of: &OrgUnit, keys: &[&str], on: &OrgUnit, root: &OrgUnit) -> User {
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: member_of.id,
        user_id: user.id
    })
    .await
    .unwrap();
    if !keys.is_empty() {
        let role = create!(Role {
            org_unit_id: root.id,
            name: format!("rolle_{}", user.id)
        })
        .await
        .unwrap();
        for key in keys {
            create!(RolePermission {
                role_id: role.id,
                permission: *key
            })
            .await
            .unwrap();
        }
        create!(RoleAssignment {
            role_id: role.id,
            user_id: user.id,
            org_unit_id: on.id
        })
        .await
        .unwrap();
    }
    user
}

/// Stores the data class and owning team of service `reference`.
async fn service(reference: &str, class: &str, owner: &OrgUnit) {
    let mut values = Map::new();
    values.insert("confidentiality_data".to_owned(), json!(class));
    values.insert("confidentiality_code".to_owned(), json!("V1"));
    values.insert("confidentiality_docs".to_owned(), json!("V1"));
    values.insert("owning_unit".to_owned(), json!(owner.id));
    app::bundles::software_catalog::meta::store(reference, &values)
        .await
        .unwrap();
}

async fn dataset(key: &str, sources: &[&str]) {
    let admin = User::factory().create().await.unwrap();
    let dataset = ulb_bundle_bi_platform::check(&ulb_bundle_bi_platform::DatasetInput {
        key: key.to_owned(),
        title: key.to_owned(),
        description: String::new(),
        sources: sources.iter().map(|source| (*source).to_owned()).collect(),
    })
    .unwrap();
    app::bundles::bi_platform::register(admin.id, &dataset).await.unwrap();
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

/// `name` through both doors; they must answer alike.
async fn call(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    if rest.0 == 200 {
        assert_eq!(rest.1, mcp.1, "{name}: REST and MCP alike");
    }
    rest
}

async fn listed(app: &Application, user: &User) -> Vec<String> {
    let (status, body) = call(app, user, "bi_platform.datasets.index", &json!({})).await;
    assert_eq!(status, 200, "{body}");
    body["datasets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|dataset| dataset["key"].as_str().unwrap().to_owned())
        .collect()
}

async fn shown(app: &Application, user: &User, key: &str) -> u16 {
    call(app, user, "bi_platform.datasets.show", &json!({ "key": key }))
        .await
        .0
}

#[laravel::test]
async fn a_dataset_is_shown_only_up_to_the_clearance_on_every_source_req_bi_06_1_5bea(app: Application) {
    let org = org().await;
    let [a, b] = &org.teams;
    service("component:default/open", "V1", a).await;
    service("component:default/team-a", "V2", a).await;
    service("component:default/team-b", "V2", b).await;
    service("component:default/shielded", "V3", a).await;
    dataset("open", &["component:default/open"]).await;
    dataset("team_a", &["component:default/team-a"]).await;
    dataset("mixed", &["component:default/open", "component:default/team-b"]).await;
    dataset("both_teams", &["component:default/team-a", "component:default/team-b"]).await;
    dataset("shielded", &["component:default/shielded"]).await;
    dataset("unknown", &["component:default/not-in-the-catalog"]).await;

    let member = person(a, &[], a, &org.root).await;
    let reader_a = person(a, &[READ_V2], a, &org.root).await;
    let reader_root = person(&org.root, &[READ_V2], &org.root, &org.root).await;
    let v3_root = person(&org.root, &[READ_V3], &org.root, &org.root).await;

    assert_eq!(listed(&app, &member).await, ["open"], "V1 only for everyone signed in");
    assert_eq!(listed(&app, &reader_a).await, ["open", "team_a"]);
    assert_eq!(
        listed(&app, &reader_root).await,
        ["both_teams", "mixed", "open", "team_a", "unknown"],
        "V2 on the root reaches every team and services without an owner"
    );
    assert_eq!(
        listed(&app, &v3_root).await,
        ["both_teams", "mixed", "open", "team_a", "unknown"],
        "zone N never shows V3 data, whatever the clearance"
    );
    // Hidden and missing answer alike, on both doors.
    for (user, key, status) in [
        (&member, "team_a", 404),
        (&member, "missing", 404),
        (&reader_a, "mixed", 404),
        (&reader_a, "both_teams", 404),
        (&reader_a, "unknown", 404),
        (&reader_a, "team_a", 200),
        (&v3_root, "shielded", 404),
    ] {
        assert_eq!(shown(&app, user, key).await, status, "{key}");
    }
    let (_, body) = call(
        &app,
        &reader_a,
        "bi_platform.datasets.show",
        &json!({ "key": "team_a" }),
    )
    .await;
    assert_eq!(body["class"], "V2");
    assert_eq!(body["sources"], json!(["component:default/team-a"]));
}

/// Every combination of two source classes and a viewer's clearance: never
/// shown below the highest class of its sources (DAC-02).
#[laravel::test]
async fn never_shown_below_the_highest_source_class_req_bi_06_1_5bea(app: Application) {
    let org = org().await;
    let [a, b] = &org.teams;
    let classes = ["V1", "V2", "V3"];
    for first in classes {
        for second in classes {
            let (one, two) = (
                format!("component:default/a-{}", first.to_lowercase()),
                format!("component:default/b-{}", second.to_lowercase()),
            );
            service(&one, first, a).await;
            service(&two, second, b).await;
            dataset(
                &format!("d_{}_{}", first.to_lowercase(), second.to_lowercase()),
                &[&one, &two],
            )
            .await;
        }
    }
    let viewers = [
        ("V1", person(&org.root, &[], &org.root, &org.root).await),
        ("V2", person(&org.root, &[READ_V2], &org.root, &org.root).await),
        ("V3", person(&org.root, &[READ_V3], &org.root, &org.root).await),
        ("V2 on one team", person(a, &[READ_V2], a, &org.root).await),
    ];
    for (clearance, viewer) in &viewers {
        for first in classes {
            for second in classes {
                let key = format!("d_{}_{}", first.to_lowercase(), second.to_lowercase());
                let highest = first.max(second);
                let reach_a = match *clearance {
                    "V1" => "V1",
                    "V2" | "V2 on one team" => "V2",
                    _ => "V2", // zone N caps V3 clearance at V2
                };
                let reach_b = if *clearance == "V2 on one team" { "V1" } else { reach_a };
                let expected = highest != "V3" && first <= reach_a && second <= reach_b;
                assert_eq!(
                    shown(&app, viewer, &key).await == 200,
                    expected,
                    "{clearance} viewing {key}"
                );
            }
        }
    }
}

#[laravel::test]
async fn registering_needs_the_key_on_the_root_and_a_source(app: Application) {
    let org = org().await;
    let [a, _] = &org.teams;
    let admin = person(&org.root, &[app::bundles::bi_platform::MANAGE], &org.root, &org.root).await;
    let lead_of_a = person(a, &[app::bundles::bi_platform::MANAGE], a, &org.root).await;
    let input = json!({ "key": "lead_time", "title": "Durchlaufzeit", "sources": ["Component:Default/OPAC"] });
    let store = command("bi_platform.datasets.store");
    let (status, body) = doors::rest(&app, &lead_of_a, store, &input).await;
    assert_eq!(status, 403, "the key on a team is not enough: {body}");
    let (status, body) = doors::rest(&app, &admin, store, &input).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["sources"], json!(["component:default/opac"]));
    assert_eq!(doors::tool(&app, &admin, store, &input).await.0, 409, "the key exists");
    let none = json!({ "key": "nothing", "title": "Ohne Quelle", "sources": [] });
    assert_eq!(doors::rest(&app, &admin, store, &none).await.0, 422);
    let bad = json!({ "key": "bad", "title": "Kaputt", "sources": ["opac"] });
    let (status, body) = doors::tool(&app, &admin, store, &bad).await;
    assert_eq!(status, 422, "{body}");
}

#[laravel::test]
async fn the_switch_blocks_the_datasets(app: Application) -> laravel::Result<()> {
    let org = org().await;
    let member = person(&org.root, &[], &org.root, &org.root).await;
    assert_eq!(
        call(&app, &member, "bi_platform.datasets.index", &json!({})).await.0,
        200
    );
    set_switch(KEY, 0, false).await?;
    assert_ne!(
        call(&app, &member, "bi_platform.datasets.index", &json!({})).await.0,
        200
    );
    set_switch(KEY, 0, true).await?;
    assert_eq!(
        call(&app, &member, "bi_platform.datasets.index", &json!({})).await.0,
        200
    );
    Ok(())
}

/// Every command of the bundle that changes nothing is listed as gated by
/// the data class, whatever its method, so a new read cannot bypass
/// `visible` unnoticed.
#[test]
fn every_bi_read_command_declares_its_datasets() {
    let writes = writes();
    let mut reads: Vec<&str> = app::registry::commands()
        .into_iter()
        .filter(|command| {
            command.bundle == KEY
                && !writes.contains(&command.name)
                && !DASHBOARD_WRITES.contains(&command.name)
                && !UNGATED_READS.iter().any(|(name, _)| *name == command.name)
        })
        .map(|command| command.name)
        .collect();
    reads.sort_unstable();
    let mut gated = [
        GATED_READS.as_slice(),
        GATED_POST_READS.as_slice(),
        DASHBOARD_READS.as_slice(),
    ]
    .concat();
    gated.sort_unstable();
    assert_eq!(
        reads, gated,
        "a command of bi-platform is a write (Write), answers through `visible` (GATED_READS) or shows no \
         data with a reason (UNGATED_READS)"
    );
    for write in writes.into_iter().chain(DASHBOARD_WRITES) {
        assert_ne!(command(write).method, Method::Get, "{write} is listed as a write");
    }
    for read in GATED_POST_READS {
        assert_ne!(command(read).method, Method::Get, "{read} belongs into GATED_READS");
    }
    for (read, _) in UNGATED_READS {
        assert_eq!(command(read).method, Method::Get, "{read} is listed as an ungated read");
    }
}

/// Every model file of the build reads and the layer keeps its rules; a
/// file that does not read, or a layer that breaks a rule, is reported.
#[test]
fn every_semantic_model_of_the_build_reads() {
    use app::bundles::bi_platform::semantic::{files, problems};
    assert!(
        files()
            .iter()
            .any(|(file, _)| file.ends_with("opac_tickets_per_day.yaml"))
    );
    assert_eq!(problems(files()), Vec::<String>::new());
    let mut broken = files().to_vec();
    broken.push(("broken.yaml", "model: [unclosed"));
    assert_eq!(problems(&broken).len(), 1, "{:?}", problems(&broken));
    let twice = [files()[0], files()[0]];
    assert!(problems(&twice).iter().any(|problem| problem.contains("defined twice")));
}

/// A model is shown only with its dataset: registered and visible.
#[laravel::test]
async fn a_model_follows_the_gate_of_its_dataset_req_bi_09_1_28b5(app: Application) {
    let org = org().await;
    let [a, _] = &org.teams;
    let member = person(a, &[], a, &org.root).await;
    let reader = person(a, &[READ_V2], a, &org.root).await;
    let model = json!({ "name": "opac_tickets_per_day" });
    assert_eq!(
        call(&app, &reader, "bi_platform.models.show", &model).await.0,
        404,
        "no dataset registered"
    );
    service("component:default/opac", "V2", a).await;
    dataset("opac_tickets_per_day", &["component:default/opac"]).await;
    let (status, body) = call(&app, &reader, "bi_platform.models.show", &model).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["measures"][1]["name"], "tickets");
    assert_eq!(body["measures"][1]["aggregate"], "sum");
    assert!(
        body.get("table").is_none() && !body.to_string().contains("gold_v2"),
        "no table: {body}"
    );
    let text = body.to_string();
    for hidden in ["ticket_count", "\"column\"", "SELECT", "sum("] {
        assert!(!text.contains(hidden), "no column or SQL ({hidden}): {body}");
    }
    assert_eq!(
        call(&app, &member, "bi_platform.models.show", &model).await.0,
        404,
        "V2 data, V1 clearance"
    );
    let (_, listed) = call(&app, &member, "bi_platform.models.index", &json!({})).await;
    assert_eq!(listed["models"], json!([]));
    let (_, listed) = call(&app, &reader, "bi_platform.models.index", &json!({})).await;
    assert_eq!(listed["models"][0]["name"], "opac_tickets_per_day");
    assert_eq!(
        call(&app, &reader, "bi_platform.models.show", &json!({ "name": "missing" }))
            .await
            .0,
        404
    );
}

/// The demo gold table of the model `opac_tickets_per_day`, as the pipeline
/// of #376 builds it: 40 days back from today, `ticket_count` = days back
/// + 1, `mail` for the last five days, `portal` before.
async fn gold_table() {
    let connection = laravel::db::default_connection().unwrap();
    for sql in [
        "CREATE SCHEMA IF NOT EXISTS gold_v2",
        "CREATE TABLE IF NOT EXISTS gold_v2.opac_tickets_per_day \
            (day date NOT NULL, state text NOT NULL, channel text NOT NULL, ticket_count bigint NOT NULL)",
        "TRUNCATE gold_v2.opac_tickets_per_day",
        "INSERT INTO gold_v2.opac_tickets_per_day \
            SELECT CAST(now() AT TIME ZONE 'UTC' AS date) - d, \
                CASE WHEN d % 2 = 0 THEN 'open' ELSE 'solved' END, \
                CASE WHEN d < 5 THEN 'mail' ELSE 'portal' END, d + 1 \
            FROM generate_series(0, 39) d",
    ] {
        connection.query(sql).unprepared().await.unwrap();
    }
}

/// A reader of team A's V2 data, a member without clearance, and the
/// registered dataset of the demo model over the gold table.
async fn query_setup() -> (User, User) {
    let org = org().await;
    let [a, _] = &org.teams;
    service("component:default/opac", "V2", a).await;
    dataset("opac_tickets_per_day", &["component:default/opac"]).await;
    gold_table().await;
    (
        person(a, &[READ_V2], a, &org.root).await,
        person(a, &[], a, &org.root).await,
    )
}

async fn asked(app: &Application, user: &User, query: Value) -> (u16, Value) {
    call(app, user, "bi_platform.query", &query).await
}

#[laravel::test]
async fn a_tile_query_answers_from_the_gold_table_through_the_gate(app: Application) {
    let (reader, member) = query_setup().await;
    let (status, body) = asked(
        &app,
        &reader,
        json!({ "model": "opac_tickets_per_day", "measures": ["tickets"] }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["columns"], json!(["tickets"]));
    assert_eq!(body["rows"], json!([{ "tickets": 820 }]));
    let (_, body) = asked(
        &app,
        &reader,
        json!({
            "model": "opac_tickets_per_day",
            "measures": ["tickets", "days_with_tickets"],
            "dimensions": ["channel"],
            "time": { "range": "last_30_days" },
        }),
    )
    .await;
    assert_eq!(body["columns"], json!(["channel", "tickets", "days_with_tickets"]));
    assert_eq!(
        body["rows"],
        json!([
            { "channel": "mail", "tickets": 15, "days_with_tickets": 5 },
            { "channel": "portal", "tickets": 450, "days_with_tickets": 25 },
        ])
    );
    let (_, body) = asked(
        &app,
        &reader,
        json!({
            "model": "opac_tickets_per_day",
            "measures": ["tickets"],
            "where": [{ "dimension": "state", "op": "not_in", "values": ["open"] }],
            "time": { "grain": "year" },
            "limit": 1,
        }),
    )
    .await;
    assert_eq!(body["columns"], json!(["time", "tickets"]));
    assert_eq!(body["row_count"], 1);
    assert_eq!(body["truncated"], true);
    // The member's clearance does not reach V2: hidden answers like missing.
    let question = json!({ "model": "opac_tickets_per_day", "measures": ["tickets"] });
    assert_eq!(asked(&app, &member, question).await.0, 404);
    let missing = json!({ "model": "missing", "measures": ["tickets"] });
    assert_eq!(asked(&app, &reader, missing).await.0, 404);
}

#[laravel::test]
async fn a_broken_tile_query_names_the_path_and_the_rule(app: Application) {
    let (reader, member) = query_setup().await;
    for (query, path) in [
        (
            json!({ "model": "opac_tickets_per_day", "measures": ["ticket_count"] }),
            "measures[0]",
        ),
        (
            json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["day"] }),
            "dimensions[0]",
        ),
        (
            json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "time": { "grain": "hour" } }),
            "time.grain",
        ),
    ] {
        let (status, body) = doors::rest(&app, &reader, command("bi_platform.query"), &query).await;
        assert_eq!(status, 422, "{query}: {body}");
        assert!(body.to_string().contains(path), "{query} names {path}: {body}");
        // A person who may not see the model learns nothing from the rule.
        let (status, body) = doors::tool(&app, &member, command("bi_platform.query"), &query).await;
        assert_eq!(status, 404, "{query}: {body}");
    }
    // A rule of the input schema (#882) answers before the model is looked
    // up, alike for every person, so it tells nothing about the model.
    for (query, path) in [
        (json!({ "model": "opac_tickets_per_day", "measures": [] }), "measures"),
        (
            json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "limit": 0 }),
            "limit",
        ),
    ] {
        for person in [&reader, &member] {
            let (status, body) = doors::tool(&app, person, command("bi_platform.query"), &query).await;
            assert_eq!(status, 422, "{query}: {body}");
            assert!(body["errors"].get(path).is_some(), "{query}: {body}");
        }
    }
}

/// Values of a filter are bound parameters: whatever they hold, they are
/// compared as text and change nothing.
#[laravel::test]
async fn hostile_filter_values_stay_values(app: Application) {
    let (reader, _) = query_setup().await;
    for value in [
        "mail') OR ('1'='1",
        "mail'; DROP TABLE gold_v2.opac_tickets_per_day; --",
        "$1",
        "\\'",
    ] {
        let (status, body) = asked(
            &app,
            &reader,
            json!({
                "model": "opac_tickets_per_day",
                "measures": ["tickets"],
                "where": [{ "dimension": "channel", "op": "in", "values": [value] }],
            }),
        )
        .await;
        assert!(status == 200 || status == 422, "{value}: {status} {body}");
        if status == 200 {
            assert_eq!(body["rows"], json!([{ "tickets": null }]), "{value}");
        }
    }
    let (_, body) = asked(
        &app,
        &reader,
        json!({ "model": "opac_tickets_per_day", "measures": ["tickets"] }),
    )
    .await;
    assert_eq!(body["rows"], json!([{ "tickets": 820 }]), "the table is untouched");
}

/// A warehouse of its own: the test's transaction is never committed, so
/// roles and tables another connection must see live in a database of
/// their own, dropped at the end.
struct Warehouse {
    admin: laravel::db::sqlx::PgConnection,
    name: String,
    options: laravel::db::sqlx::postgres::PgConnectOptions,
}

impl Warehouse {
    async fn open() -> Self {
        use laravel::db::sqlx::Connection as _;
        let config = laravel::config();
        let source = &config.database.connections[&config.database.default].source;
        let laravel::config::database::Source::Url(url) = source else {
            panic!("the test database is configured by URL");
        };
        let options: laravel::db::sqlx::postgres::PgConnectOptions = url.parse().unwrap();
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .subsec_nanos();
        let name = format!("bi_wh_{}_{nanos}", std::process::id());
        let mut server = laravel::db::sqlx::PgConnection::connect_with(&options).await.unwrap();
        Self::run(&mut server, &format!("CREATE DATABASE {name}")).await;
        let admin = laravel::db::sqlx::PgConnection::connect_with(&options.clone().database(&name))
            .await
            .unwrap();
        let mut warehouse = Self { admin, name, options };
        for sql in [
            "CREATE SCHEMA gold_v1",
            "CREATE SCHEMA gold_v2",
            "CREATE TABLE gold_v2.opac_tickets_per_day \
                (day date NOT NULL, state text NOT NULL, channel text NOT NULL, ticket_count bigint NOT NULL)",
            "INSERT INTO gold_v2.opac_tickets_per_day \
                SELECT DATE '2026-12-16' - d, 'open', 'mail', d + 1 FROM generate_series(0, 39) d",
        ] {
            Self::run(&mut warehouse.admin, sql).await;
        }
        warehouse
    }

    async fn run(connection: &mut laravel::db::sqlx::PgConnection, sql: &str) {
        laravel::db::sqlx::raw_sql(laravel::db::sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(connection)
            .await
            .unwrap_or_else(|error| panic!("{sql}: {error}"));
    }

    /// A login role holding `SELECT` on the tables of `schemas` only.
    async fn role(&mut self, class: &str, schemas: &[&str]) -> laravel::db::sqlx::PgPool {
        let role = format!("{}_{class}", self.name);
        Self::run(&mut self.admin, &format!("CREATE ROLE {role} LOGIN PASSWORD 'read'")).await;
        for schema in schemas {
            Self::run(&mut self.admin, &format!("GRANT USAGE ON SCHEMA {schema} TO {role}")).await;
            Self::run(
                &mut self.admin,
                &format!("GRANT SELECT ON ALL TABLES IN SCHEMA {schema} TO {role}"),
            )
            .await;
        }
        laravel::db::sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect_lazy_with(
                self.options
                    .clone()
                    .database(&self.name)
                    .username(&role)
                    .password("read"),
            )
    }

    /// The URL of the login role of `class`.
    fn url(&self, class: &str) -> String {
        format!(
            "postgres://{}_{class}:read@{}:{}/{}",
            self.name,
            self.options.get_host(),
            self.options.get_port(),
            self.name
        )
    }

    async fn drop(self, classes: &[&str]) {
        use laravel::db::sqlx::Connection as _;
        self.admin.close().await.unwrap();
        let mut server = laravel::db::sqlx::PgConnection::connect_with(&self.options)
            .await
            .unwrap();
        Self::run(&mut server, &format!("DROP DATABASE {} WITH (FORCE)", self.name)).await;
        for class in classes {
            Self::run(&mut server, &format!("DROP ROLE {}_{class}", self.name)).await;
        }
    }
}

/// The read role of a class reaches its gold schema and nothing above it,
/// so even a fault of the compiler cannot read V2 data with the V1 role;
/// every statement is read-only and ends at its timeout.
#[laravel::test]
async fn the_read_role_of_a_class_reads_nothing_above_it(_app: Application) {
    use app::bundles::bi_platform::warehouse::run_on;
    use ulb_bundle_bi_platform::query::{Compiled, check, compile};
    let model = ulb_bundle_bi_platform::semantic::parse(
        "opac_tickets_per_day.yaml",
        include_str!("../bi/semantic/opac_tickets_per_day.yaml"),
    )
    .unwrap();
    let question = json!({ "model": "opac_tickets_per_day", "measures": ["tickets"] });
    let compiled = compile(
        &model,
        &check(&model, question.as_object().unwrap()).unwrap(),
        "2026-12-16",
    );
    let mut warehouse = Warehouse::open().await;
    let v1 = warehouse.role("v1", &["gold_v1"]).await;
    let v2 = warehouse.role("v2", &["gold_v1", "gold_v2"]).await;
    assert_eq!(run_on(&v2, &compiled, 5000).await.unwrap(), json!([{ "tickets": 820 }]));
    let refused = run_on(&v1, &compiled, 5000).await.unwrap_err();
    assert_eq!(refused.status().as_u16(), 503, "{refused}");
    let write = Compiled {
        sql: "WITH gone AS (DELETE FROM gold_v2.opac_tickets_per_day RETURNING 1) SELECT count(*)::text FROM gone"
            .to_owned(),
        params: Vec::new(),
    };
    let refused = run_on(&v2, &write, 5000).await.unwrap_err();
    assert_eq!(refused.status().as_u16(), 503, "read-only: {refused}");
    let slow = Compiled {
        sql: "SELECT pg_sleep(2)::text".to_owned(),
        params: Vec::new(),
    };
    assert_eq!(run_on(&v2, &slow, 50).await.unwrap_err().status().as_u16(), 504);
    assert_eq!(
        run_on(&v2, &compiled, 5000).await.unwrap(),
        json!([{ "tickets": 820 }]),
        "nothing deleted"
    );
    v1.close().await;
    v2.close().await;
    warehouse.drop(&["v1", "v2"]).await;
}

/// Without a configured read role the warehouse answers 503, and no
/// schema but the gold schemas has a role at all.
#[laravel::test]
async fn without_a_read_role_the_warehouse_is_unavailable(_app: Application) {
    for schema in ["gold_v1", "gold_v2", "silver", "public"] {
        let error = app::bundles::bi_platform::warehouse::pool(schema).unwrap_err();
        assert_eq!(error.status().as_u16(), 503, "{schema}: {error}");
    }
}

/// The read role's URL comes from its secret file, which is read once:
/// a role of one class never answers for the other, and a missing file
/// or one without a Postgres URL answers 503.
#[laravel::test]
async fn the_read_role_comes_from_its_secret_file(_app: Application) {
    use app::bundles::bi_platform::warehouse::{Warehouse as Roles, pool_of, run_on};
    use ulb_bundle_bi_platform::query::Compiled;
    let mut warehouse = Warehouse::open().await;
    let direct = warehouse.role("v2", &["gold_v1", "gold_v2"]).await;
    direct.close().await;
    let dir = std::env::temp_dir().join(&warehouse.name);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("v2_url");
    std::fs::write(&file, format!("{}\n", warehouse.url("v2"))).unwrap();
    let broken = dir.join("broken_url");
    std::fs::write(&broken, "no url").unwrap();
    let path = |file: &std::path::Path| Some(file.to_string_lossy().into_owned());
    let roles = Roles {
        v1_url_file: None,
        v2_url_file: path(&file),
    };
    let count = Compiled {
        sql: "SELECT json_agg(json_build_object('n', n))::text FROM (SELECT count(*) AS n FROM gold_v2.opac_tickets_per_day) c"
            .to_owned(),
        params: Vec::new(),
    };
    let pool = pool_of(&roles, "gold_v2").unwrap();
    assert_eq!(run_on(&pool, &count, 5000).await.unwrap(), json!([{ "n": 40 }]));
    for schema in ["gold_v1", "silver"] {
        let error = pool_of(&roles, schema).unwrap_err();
        assert_eq!(error.status().as_u16(), 503, "{schema}: {error}");
    }
    std::fs::remove_file(&file).unwrap();
    let again = pool_of(&roles, "gold_v2").expect("a file read once is not read again");
    assert_eq!(run_on(&again, &count, 5000).await.unwrap(), json!([{ "n": 40 }]));
    let direct = warehouse.role("v1", &["gold_v1"]).await;
    direct.close().await;
    let v1_file = dir.join("v1_url");
    std::fs::write(&v1_file, warehouse.url("v1")).unwrap();
    let both = Roles {
        v1_url_file: path(&v1_file),
        v2_url_file: path(&file),
    };
    let v1 = pool_of(&both, "gold_v1").unwrap();
    let alive = Compiled {
        sql: "SELECT '[{\"up\": 1}]'".to_owned(),
        params: Vec::new(),
    };
    assert_eq!(run_on(&v1, &alive, 5000).await.unwrap(), json!([{ "up": 1 }]));
    let refused = run_on(&v1, &count, 5000).await.unwrap_err();
    assert_eq!(
        refused.status().as_u16(),
        503,
        "the V1 role reads no V2 table: {refused}"
    );
    let v2 = pool_of(&both, "gold_v2").unwrap();
    assert_eq!(run_on(&v2, &count, 5000).await.unwrap(), json!([{ "n": 40 }]));
    v1.close().await;
    for v1_url_file in [path(&broken), path(&dir.join("missing"))] {
        let roles = Roles {
            v1_url_file,
            v2_url_file: None,
        };
        let error = pool_of(&roles, "gold_v1").unwrap_err();
        assert_eq!(error.status().as_u16(), 503, "{error}");
    }
    pool.close().await;
    again.close().await;
    std::fs::remove_dir_all(&dir).unwrap();
    warehouse.drop(&["v1", "v2"]).await;
}

// Dashboards (#413) -----------------------------------------------------------

use app::bundles::bi_platform::dashboards::EDIT;

struct Board {
    space: app::spaces::Space,
    /// Member of team A with the edit key and V2 clearance there.
    editor: User,
    /// Member of team A with V2 clearance, no edit key.
    reader: User,
    /// Member of team A without clearance: V2 data is above them.
    member: User,
    /// Member of the root with V2 clearance there: sees the space and the
    /// data, not the persons of team A (RCH-02).
    above: User,
    /// Member of team B with V2 clearance on team B: does not see team A's space.
    stranger: User,
}

async fn board() -> Board {
    let org = org().await;
    let [a, b] = &org.teams;
    service("component:default/opac", "V2", a).await;
    dataset("opac_tickets_per_day", &["component:default/opac"]).await;
    let space = create!(app::spaces::Space {
        team_id: a.id,
        name: "Katalog",
        class: "V2"
    })
    .await
    .unwrap();
    Board {
        space,
        editor: person(a, &[EDIT, READ_V2], a, &org.root).await,
        reader: person(a, &[READ_V2], a, &org.root).await,
        member: person(a, &[], a, &org.root).await,
        above: person(&org.root, &[READ_V2], &org.root, &org.root).await,
        stranger: person(b, &[READ_V2], b, &org.root).await,
    }
}

fn spec(title: &str, kind: &str) -> Value {
    let (query, chart) = if kind == "kpi" {
        (
            json!({ "model": "opac_tickets_per_day", "measures": ["tickets"] }),
            json!({ "kind": "kpi", "y": "tickets" }),
        )
    } else {
        (
            json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["channel"] }),
            json!({ "kind": kind, "x": "channel", "y": "tickets" }),
        )
    };
    json!({
        "spec": "ulb-dashboard/1",
        "title": title,
        "tiles": [{ "id": "t1", "title": "Tickets", "query": query, "chart": chart }]
    })
}

async fn new_dashboard(app: &Application, board: &Board) -> u64 {
    let input = json!({ "space_id": board.space.id, "spec": spec("Tickets", "kpi"), "origin": "builder" });
    let (status, body) = doors::rest(app, &board.editor, command("bi_platform.dashboards.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    body["id"].as_u64().unwrap()
}

#[laravel::test]
async fn a_create_and_a_save_answer_exactly_what_show_answers(app: Application) {
    let board = board().await;
    let shown = |id: u64| {
        let (app, editor) = (&app, &board.editor);
        async move {
            let (status, body) = call(
                app,
                editor,
                "bi_platform.dashboards.show",
                &json!({ "dashboard_id": id }),
            )
            .await;
            assert_eq!(status, 200, "{body}");
            body
        }
    };
    let input = json!({ "space_id": board.space.id, "spec": spec("Tickets", "kpi"), "origin": "builder" });
    let (status, created) = doors::rest(&app, &board.editor, command("bi_platform.dashboards.store"), &input).await;
    assert_eq!(status, 201, "{created}");
    let id = created["id"].as_u64().unwrap();
    assert_eq!(created, shown(id).await);
    let input = json!({ "dashboard_id": id, "spec": spec("Kanäle", "bar"), "origin": "chat", "base": 1 });
    let (status, saved) = doors::rest(&app, &board.editor, command("bi_platform.dashboards.save"), &input).await;
    assert_eq!(status, 201, "{saved}");
    assert_eq!(saved, shown(id).await);
}

#[laravel::test]
async fn a_dashboard_keeps_every_version_and_restores_as_a_new_one_req_bi_13_1_d2bc(app: Application) {
    let board = board().await;
    let id = new_dashboard(&app, &board).await;
    let save = |spec: Value, base: Option<i32>| {
        let mut input = json!({ "dashboard_id": id, "spec": spec, "origin": "chat" });
        if let Some(base) = base {
            input["base"] = json!(base);
        }
        input
    };
    let (status, body) = doors::tool(
        &app,
        &board.editor,
        command("bi_platform.dashboards.save"),
        &save(spec("Kanäle", "bar"), Some(1)),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        (body["latest"].clone(), body["title"].clone()),
        (json!(2), json!("Kanäle"))
    );
    let stale = save(spec("Zu spät", "bar"), Some(1));
    assert_eq!(
        doors::rest(&app, &board.editor, command("bi_platform.dashboards.save"), &stale)
            .await
            .0,
        409
    );
    let (_, body) = call(
        &app,
        &board.reader,
        "bi_platform.dashboards.diff",
        &json!({ "dashboard_id": id, "from": 1, "to": 2 }),
    )
    .await;
    assert_eq!(
        body["changes"],
        json!([{ "path": "title", "kind": "changed" }, { "path": "tiles.t1.query", "kind": "changed" }, { "path": "tiles.t1.chart", "kind": "changed" }])
    );
    let restore = json!({ "dashboard_id": id, "version": 1 });
    let (status, body) = doors::rest(&app, &board.editor, command("bi_platform.dashboards.restore"), &restore).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        (body["latest"].clone(), body["version"]["origin"].clone()),
        (json!(3), json!("restore"))
    );
    assert_eq!(body["spec"]["title"], "Tickets", "version 1 comes back");
    let (_, body) = call(
        &app,
        &board.reader,
        "bi_platform.dashboards.history",
        &json!({ "dashboard_id": id }),
    )
    .await;
    let origins: Vec<&str> = body["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|version| version["origin"].as_str().unwrap())
        .collect();
    assert_eq!(origins, ["builder", "chat", "restore"]);
    let (_, body) = call(
        &app,
        &board.reader,
        "bi_platform.dashboards.show",
        &json!({ "dashboard_id": id, "version": 2 }),
    )
    .await;
    assert_eq!(body["spec"]["title"], "Kanäle", "version 2 unchanged");
    assert_eq!(body["may_edit"], false);
    let (_, body) = call(
        &app,
        &board.editor,
        "bi_platform.dashboards.show",
        &json!({ "dashboard_id": id }),
    )
    .await;
    assert_eq!(body["may_edit"], true, "the editor may edit");
    assert_eq!(
        call(
            &app,
            &board.reader,
            "bi_platform.dashboards.show",
            &json!({ "dashboard_id": id, "version": 9 })
        )
        .await
        .0,
        404
    );
}

/// The table itself refuses to change a version, whoever asks (B18).
#[laravel::test]
async fn a_saved_version_cannot_be_changed_or_deleted_req_bi_13_1_d2bc(app: Application) {
    let board = board().await;
    let id = new_dashboard(&app, &board).await;
    for sql in [
        "UPDATE bi_dashboard_versions SET origin = 'forged'",
        "DELETE FROM bi_dashboard_versions",
        "TRUNCATE bi_dashboard_versions",
    ] {
        let refused = laravel::db::transaction(async |_| {
            laravel::db::default_connection()?.query(sql).unprepared().await?;
            Ok::<_, laravel::Error>(())
        })
        .await;
        assert!(refused.unwrap_err().to_string().contains("append-only"), "{sql}");
    }
    let (_, body) = call(
        &app,
        &board.reader,
        "bi_platform.dashboards.history",
        &json!({ "dashboard_id": id }),
    )
    .await;
    assert_eq!(body["versions"][0]["origin"], "builder");
}

/// Missing, in a hidden space, or naming a model above the viewer's
/// clearance: the dashboard and every version answer the same 404 on every
/// command, and the list leaves it out (B1, B11).
#[laravel::test]
async fn a_dashboard_is_shown_only_with_its_space_and_every_model_req_bi_14_1_73c3(app: Application) {
    let board = board().await;
    let id = new_dashboard(&app, &board).await;
    let reads = [
        ("bi_platform.dashboards.show", json!({ "dashboard_id": id })),
        (
            "bi_platform.dashboards.show",
            json!({ "dashboard_id": id, "version": 1 }),
        ),
        ("bi_platform.dashboards.history", json!({ "dashboard_id": id })),
        (
            "bi_platform.dashboards.diff",
            json!({ "dashboard_id": id, "from": 1, "to": 1 }),
        ),
    ];
    for (name, input) in &reads {
        assert_eq!(call(&app, &board.reader, name, input).await.0, 200, "{name}");
        assert_eq!(
            call(&app, &board.above, name, input).await.0,
            200,
            "{name}: V2 on the root reaches team A"
        );
        for (who, viewer) in [
            ("no clearance", &board.member),
            ("clearance on another team", &board.stranger),
        ] {
            assert_eq!(call(&app, viewer, name, input).await.0, 404, "{name}: {who}");
        }
        let mut missing = input.clone();
        missing["dashboard_id"] = json!(id + 1000);
        assert_eq!(
            call(&app, &board.reader, name, &missing).await.0,
            404,
            "{name}: missing"
        );
    }
    for viewer in [&board.member, &board.stranger] {
        let (_, body) = call(&app, viewer, "bi_platform.dashboards.index", &json!({})).await;
        assert_eq!(body["dashboards"], json!([]));
        let save = json!({ "dashboard_id": id, "spec": spec("x", "kpi"), "origin": "builder" });
        assert_eq!(
            doors::rest(&app, viewer, command("bi_platform.dashboards.save"), &save)
                .await
                .0,
            404
        );
    }
    let (_, body) = call(
        &app,
        &board.reader,
        "bi_platform.dashboards.index",
        &json!({ "in_space": board.space.id }),
    )
    .await;
    assert_eq!(body["dashboards"][0]["id"], id);
    // The source service becomes V3: zone N shows it to nobody, old versions included.
    let team = OrgUnit::find(board.space.team_id).await.unwrap().unwrap();
    service("component:default/opac", "V3", &team).await;
    for (name, input) in &reads {
        assert_eq!(call(&app, &board.reader, name, input).await.0, 404, "{name} after V3");
    }
}

#[laravel::test]
async fn saving_needs_the_edit_key_and_a_spec_valid_for_the_author_req_bi_10_1_a84e(app: Application) {
    let board = board().await;
    let store = command("bi_platform.dashboards.store");
    let input = |spec: Value, origin: &str| json!({ "space_id": board.space.id, "spec": spec, "origin": origin });
    assert_eq!(
        doors::rest(&app, &board.reader, store, &input(spec("x", "kpi"), "builder"))
            .await
            .0,
        403
    );
    assert_eq!(
        doors::rest(&app, &board.stranger, store, &input(spec("x", "kpi"), "builder"))
            .await
            .0,
        403,
        "sees the space of a sibling team, may not edit there"
    );
    assert_eq!(
        doors::rest(&app, &board.editor, store, &input(spec("x", "kpi"), "file"))
            .await
            .0,
        422,
        "file is the platform's"
    );
    let mut broken = spec("x", "line");
    broken["tiles"][0]["chart"]["x"] = json!("channel");
    let (status, body) = doors::rest(&app, &board.editor, store, &input(broken.clone(), "chat")).await;
    assert_eq!(status, 422, "{body}");
    assert!(body.to_string().contains("tiles[0].chart.x"), "{body}");
    let (status, body) = call(
        &app,
        &board.member,
        "bi_platform.spec.validate",
        &json!({ "spec": spec("x", "kpi") }),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(body["valid"], false, "the model is above the member: {body}");
    assert_eq!(body["errors"][0]["path"], "tiles[0].query.model");
    let (_, body) = call(
        &app,
        &board.editor,
        "bi_platform.spec.validate",
        &json!({ "spec": broken }),
    )
    .await;
    assert_eq!(body["valid"], false);
    let (_, body) = call(
        &app,
        &board.editor,
        "bi_platform.spec.validate",
        &json!({ "spec": spec("x", "bar") }),
    )
    .await;
    assert_eq!(body, json!({ "valid": true, "errors": [] }));
    let (status, schema) = call(&app, &board.member, "bi_platform.spec.schema", &json!({})).await;
    assert_eq!((status, schema["title"].clone()), (200, json!("ulb-dashboard/1")));
}

/// RCH-02 for the history: an author is named to their team and to who
/// sees them as a person, not to the level above.
#[laravel::test]
async fn authors_are_named_only_to_who_sees_them(app: Application) {
    let board = board().await;
    let id = new_dashboard(&app, &board).await;
    let named = json!({ "id": board.editor.id, "name": board.editor.name });
    for (viewer, expected) in [
        (&board.editor, &named),
        (&board.reader, &named),
        (&board.above, &Value::Null),
    ] {
        let (_, body) = call(
            &app,
            viewer,
            "bi_platform.dashboards.show",
            &json!({ "dashboard_id": id }),
        )
        .await;
        assert_eq!(&body["version"]["author"], expected, "show for {}", viewer.name);
        let (_, body) = call(
            &app,
            viewer,
            "bi_platform.dashboards.history",
            &json!({ "dashboard_id": id }),
        )
        .await;
        assert_eq!(&body["versions"][0]["author"], expected, "history for {}", viewer.name);
    }
}

/// The platform imports a dashboard itself (demo set, certified files):
/// checked against every model, the new dashboard's id comes back.
#[laravel::test]
async fn an_import_answers_the_new_dashboard(_app: Application) {
    use app::bundles::bi_platform::{BiDashboard, dashboards::import};
    let board = board().await;
    let id = import(board.space.id, &spec("Importiert", "kpi"), board.editor.id, "file")
        .await
        .unwrap();
    let dashboard = BiDashboard::find(id).await.unwrap().expect("the imported dashboard");
    assert_eq!(
        (dashboard.title.as_str(), dashboard.space_id),
        ("Importiert", board.space.id)
    );
    let second = import(board.space.id, &spec("Noch eins", "kpi"), board.editor.id, "file")
        .await
        .unwrap();
    assert_ne!(second, id);
    let refused = import(
        board.space.id,
        &json!({ "spec": "ulb-dashboard/1" }),
        board.editor.id,
        "file",
    )
    .await
    .unwrap_err();
    assert_eq!(refused.status().as_u16(), 422);
}

/// Service `reference` with data class `data` and KPI class `kpi`.
async fn service_with_kpi(reference: &str, data: &str, kpi: &str, owner: &OrgUnit) {
    let mut values = Map::new();
    values.insert("confidentiality_data".to_owned(), json!(data));
    values.insert("confidentiality_code".to_owned(), json!("V1"));
    values.insert("confidentiality_docs".to_owned(), json!("V1"));
    values.insert("confidentiality_kpi".to_owned(), json!(kpi));
    values.insert("owning_unit".to_owned(), json!(owner.id));
    app::bundles::software_catalog::meta::store(reference, &values)
        .await
        .unwrap();
}

#[laravel::test]
async fn a_reader_of_the_kpi_class_only_gets_groups_of_the_minimum_req_cls_01_4_ab80(app: Application) {
    let org = org().await;
    let [a, _] = &org.teams;
    service_with_kpi("component:default/opac", "V2", "V1", a).await;
    dataset("opac_tickets_per_day", &["component:default/opac"]).await;
    gold_table().await;
    let full = person(a, &[READ_V2], a, &org.root).await;
    let kpi_only = person(a, &[], a, &org.root).await;
    // Mail holds 3 open and 2 solved days, the portal 17 and 18.
    let grouped = json!({
        "model": "opac_tickets_per_day",
        "measures": ["days_with_tickets"],
        "dimensions": ["channel", "state"],
    });
    let (status, body) = asked(&app, &full, grouped.clone()).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["row_count"], 4, "cleared for the data class: every group");
    // The table holds groups of fewer than 5 rows, so nothing of it is
    // answered, not even a total: what one answer leaves out shows in the
    // difference to others (#951, `tests/bi_aggregates.rs`).
    let total = json!({ "model": "opac_tickets_per_day", "measures": ["days_with_tickets"] });
    for query in [grouped.clone(), total.clone()] {
        let (status, body) = asked(&app, &kpi_only, query).await;
        assert_eq!(status, 422, "{body}");
        assert!(body.to_string().contains("fewer rows than"), "{body}");
    }
    // With 5 mail days of each state, every group holds the minimum.
    laravel::db::query!(
        "INSERT INTO gold_v2.opac_tickets_per_day
            SELECT CAST(now() AT TIME ZONE 'UTC' AS date) - 50 - d,
                CASE WHEN d < 2 THEN 'open' ELSE 'solved' END, 'mail', 1
              FROM generate_series(0, 4) d"
    )
    .update()
    .await
    .unwrap();
    let (status, body) = asked(&app, &kpi_only, grouped).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["rows"],
        json!([
            { "channel": "mail", "state": "open", "days_with_tickets": 5 },
            { "channel": "mail", "state": "solved", "days_with_tickets": 5 },
            { "channel": "portal", "state": "open", "days_with_tickets": 17 },
            { "channel": "portal", "state": "solved", "days_with_tickets": 18 },
        ]),
        "a group of exactly the minimum is answered"
    );
    // A filter picks among the groups; the answer is the same person's as
    // with the data class.
    let picked = json!({
        "model": "opac_tickets_per_day",
        "measures": ["tickets"],
        "where": [{ "dimension": "channel", "op": "in", "values": ["mail"] }, { "dimension": "state", "op": "in", "values": ["solved"] }],
    });
    let (_, by_class) = asked(&app, &full, picked.clone()).await;
    assert_eq!(by_class["rows"], json!([{ "tickets": 9 }]));
    let (status, body) = asked(&app, &kpi_only, picked).await;
    assert_eq!((status, &body["rows"]), (200, &by_class["rows"]), "{body}");
    // A time range cuts the groups into parts that are too small here.
    let recent = json!({
        "model": "opac_tickets_per_day",
        "measures": ["days_with_tickets"],
        "time": { "range": "last_7_days" },
    });
    assert_eq!(asked(&app, &full, recent.clone()).await.0, 200);
    assert_eq!(asked(&app, &kpi_only, recent).await.0, 422);
    // Below the KPI class: no read at all.
    service_with_kpi("component:default/opac", "V2", "V2", a).await;
    let question = json!({ "model": "opac_tickets_per_day", "measures": ["tickets"] });
    assert_eq!(asked(&app, &kpi_only, question).await.0, 404);
}

#[test]
fn the_group_minimum_is_five_unless_configured_and_never_below_two() {
    use app::bundles::bi_platform::warehouse::{MIN_GROUP_ROWS, minimum_of};
    assert_eq!(MIN_GROUP_ROWS, 5);
    assert_eq!(minimum_of(None), 5);
    assert_eq!(minimum_of(Some(10)), 10);
    assert_eq!(minimum_of(Some(2)), 2);
    assert_eq!(minimum_of(Some(1)), 2);
    assert_eq!(minimum_of(Some(0)), 2);
}
