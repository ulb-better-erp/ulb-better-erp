//! Bundle `bi-platform`, #604 (P15): a pipeline source is bound to the
//! command its path names. A source's `api` must name exactly one `GET`
//! command that declares [`SourceOf`]; any other path is refused. The
//! declaration says what the answer carries: the one catalog service its
//! path names (by the command's `ServiceAnswer`, and that service must be
//! among the node's services), or a fixed class floor. The node's class is
//! the highest of the floor, the bound service and the declared services.
//! The rule holds on every door that saves a version and again when a
//! stored version is deployed or listed (like #866).
//!
//! A fixture bundle of this test binary declares the commands the rule is
//! tried on, so the tests do not depend on which real commands are sources.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::outbox::connections::answers::{ServiceAnswer, service_answers, system_in};
use app::registry::{
    BundleEntry, Call, Carries, Command, CommandFuture, CommandSpace, Method, SourceOf, SpaceFuture, SpaceOf,
};
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_bundle_bi_platform::pipeline::{self, Kind};
use ulb_bundle_bi_platform::pipeline_sources;
use ulb_bundle_software_catalog::meta::Governs;
use ulb_core::InformationClass;
use ulb_core::zone::data_access::READ_V2;

const VIEW: &str = app::bundles::bi_platform::pipelines::VIEW;
const AUTHOR: &str = app::bundles::bi_platform::pipelines::AUTHOR;
const DEPLOY: &str = app::bundles::bi_platform::deploy::DEPLOY;

// --- the fixture: one source per kind of declaration, one plain read

const FIXTURE: &str = "source-fixture";
/// Answers the data of the service its path names.
const BOUND: &str = "source_fixture.bound";
const BOUND_PATH: &str = "/api/source-fixture/services/{namespace}/{name}";
/// Answers rows of class V2 tied to no one service.
const FLOORED: &str = "source_fixture.floored";
const FLOORED_PATH: &str = "/api/source-fixture/rows";
/// A read that declares no source.
const PLAIN: &str = "source_fixture.plain";

/// The service [`BOUND`] answers for the path `services/default/bound`.
const BOUND_SERVICE: &str = "system:default/bound";
const BOUND_API: &str = "/api/source-fixture/services/default/bound";

inventory::submit! {
    BundleEntry { key: FIXTURE, depends_on: &[], description: "Fixture of tests/bi_pipeline_sources.rs" }
}
inventory::submit! {
    Command {
        bundle: FIXTURE, name: BOUND, method: Method::Get, path: BOUND_PATH,
        status: 200, description: "Answers the data of one service", input_schema: path_schema, run: answer_nothing,
    }
}
inventory::submit! {
    Command {
        bundle: FIXTURE, name: FLOORED, method: Method::Get, path: FLOORED_PATH,
        status: 200, description: "Answers rows of class V2", input_schema: no_input, run: answer_nothing,
    }
}
inventory::submit! {
    Command {
        bundle: FIXTURE, name: PLAIN, method: Method::Get, path: "/api/source-fixture/plain/{name}",
        status: 200, description: "A read that is no source", input_schema: name_schema, run: answer_nothing,
    }
}
inventory::submit! { CommandSpace { command: BOUND, space: SpaceOf::Object(no_space) } }
inventory::submit! { CommandSpace { command: FLOORED, space: SpaceOf::Instance } }
inventory::submit! { CommandSpace { command: PLAIN, space: SpaceOf::Object(no_space) } }
inventory::submit! { ServiceAnswer { command: BOUND, service: system_in, group: Governs::Data } }
inventory::submit! { SourceOf { command: BOUND, carries: Carries::Service } }
inventory::submit! { SourceOf { command: FLOORED, carries: Carries::Class(InformationClass::V2) } }
/// Answers rows of class V3, which zone N does not process.
const FLOORED_V3: &str = "source_fixture.floored_v3";
const FLOORED_V3_PATH: &str = "/api/source-fixture/secret-rows";
inventory::submit! {
    Command {
        bundle: FIXTURE, name: FLOORED_V3, method: Method::Get, path: FLOORED_V3_PATH,
        status: 200, description: "Answers rows of class V3", input_schema: no_input, run: answer_nothing,
    }
}
inventory::submit! { CommandSpace { command: FLOORED_V3, space: SpaceOf::Instance } }
inventory::submit! { SourceOf { command: FLOORED_V3, carries: Carries::Class(InformationClass::V3) } }

fn path_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "namespace": { "type": "string" }, "name": { "type": "string" } },
        "required": ["namespace", "name"],
        "additionalProperties": false,
    })
}

fn name_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "name": { "type": "string" } },
        "required": ["name"],
        "additionalProperties": false,
    })
}

fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

/// The fixture's objects live in no space.
fn no_space(_: &Call) -> SpaceFuture<'_> {
    Box::pin(async { Ok(None) })
}

fn answer_nothing(_: Call) -> CommandFuture {
    Box::pin(async { Ok(json!([])) })
}

// --- helpers, as in tests/bi_pipelines.rs

struct Org {
    root: OrgUnit,
    team: OrgUnit,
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
    let team = unit(Some(&root), "team-a").await;
    Org { root, team }
}

/// A member of the root holding `keys` there.
async fn person(org: &Org, keys: &[&str]) -> User {
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: org.root.id,
        user_id: user.id
    })
    .await
    .unwrap();
    if !keys.is_empty() {
        let role = create!(Role {
            org_unit_id: org.root.id,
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
            org_unit_id: org.root.id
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

/// A valid pipeline file with `key` and one source loading `api` from `services`.
fn file(key: &str, api: &str, services: &[&str]) -> String {
    let list = services
        .iter()
        .map(|service| format!("\"{service}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "\"\"\"A test pipeline.\"\"\"\n\nfrom ulb_pipelines import pipeline, source, sql\n\n\
         pipeline(key=\"{key}\", title=\"Quelle\")\n\n\n\
         @source(api=\"{api}\", services=[{list}])\ndef bronze_{key}(): ...\n\n\n\
         @sql(layer=\"gold\")\ndef gold_{key}(bronze_{key}):\n    \"\"\"Rows.\"\"\"\n    return \"\"\"\n        \
         SELECT count(*) AS n FROM {{bronze_{key}}}\n        \"\"\"\n"
    )
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

async fn import(app: &Application, user: &User, text: &str) -> (u16, Value) {
    doors::rest(
        app,
        user,
        command("bi_platform.pipelines.import"),
        &json!({ "file": text }),
    )
    .await
}

async fn import_mcp(app: &Application, user: &User, text: &str) -> (u16, Value) {
    doors::tool(
        app,
        user,
        command("bi_platform.pipelines.import"),
        &json!({ "file": text }),
    )
    .await
}

/// The status of [`check`](app::bundles::bi_platform::pipelines::check):
/// `200` when the file would be saved.
async fn checked(user: &User, text: &str) -> (u16, String) {
    match app::bundles::bi_platform::pipelines::check(user.id, text).await {
        Ok(_) => (200, String::new()),
        Err(error) => (error.status().as_u16(), error.to_string()),
    }
}

async fn deploy_version(app: &Application, user: &User, key: &str, number: i64) -> (u16, Value) {
    let input = json!({ "key": key, "version": number });
    doors::rest(app, user, command("bi_platform.pipelines.deploy"), &input).await
}

async fn deployed(app: &Application, user: &User) -> Value {
    let (status, body) = doors::rest(app, user, command("bi_platform.pipelines.deployed"), &json!({})).await;
    assert_eq!(status, 200, "{body}");
    body
}

async fn deployment_count() -> i64 {
    db::query!("SELECT count(*) FROM bi_pipeline_deployments")
        .scalar::<i64>()
        .await
        .expect("count")
        .unwrap_or_default()
}

/// The stored spec of version 1 of `key`, as JSON text.
async fn stored_spec(key: &str) -> String {
    db::query!(
        "SELECT v.spec::text FROM bi_pipeline_versions v JOIN bi_pipelines p ON p.id = v.pipeline_id
         WHERE p.key = {key} AND v.number = 1"
    )
    .scalar()
    .await
    .unwrap()
    .unwrap()
}

/// Writes version `number` of `key` straight into the database, as a
/// version saved before today's rules.
async fn plant(key: &str, number: i64, text: &str, spec: &str) {
    let statement = format!(
        "INSERT INTO bi_pipeline_versions (pipeline_id, number, text, spec, sources, created_by, saved_at)
         SELECT pipeline_id, {number}, $f${text}$f$, CAST($s${spec}$s$ AS jsonb), sources, created_by, saved_at
         FROM bi_pipeline_versions WHERE number = 1
           AND pipeline_id = (SELECT id FROM bi_pipelines WHERE key = '{key}')"
    );
    db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(statement)).statement().await)
        .await
        .unwrap();
}

/// Records a deployment of version `number` of `key` by `user`, as one
/// made before today's rules.
async fn plant_deployment(key: &str, number: i64, user: &User) {
    let id = user.id;
    db::query!(
        "INSERT INTO bi_pipeline_deployments (pipeline_id, version_id, deployed_by, deployed_at)
         SELECT v.pipeline_id, v.id, {id}, now() FROM bi_pipeline_versions v JOIN bi_pipelines p ON p.id = v.pipeline_id
         WHERE p.key = {key} AND v.number = {number}"
    )
    .statement()
    .await
    .unwrap();
}

// --- path templates, read segment by segment

fn is_param(segment: &str) -> bool {
    segment.starts_with('{') && segment.ends_with('}')
}

/// Whether the concrete `path` fits `template` segment by segment.
fn fits(template: &str, path: &str) -> bool {
    let (t, p): (Vec<&str>, Vec<&str>) = (template.split('/').collect(), path.split('/').collect());
    t.len() == p.len() && t.iter().zip(&p).all(|(t, p)| (is_param(t) && !p.is_empty()) || t == p)
}

/// Whether some concrete path fits both templates.
fn overlap(a: &str, b: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (a.split('/').collect(), b.split('/').collect());
    a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| is_param(a) || is_param(b) || a == b)
}

/// A concrete path for `template`, each parameter filled with a value the
/// pipeline format accepts.
fn concrete(template: &str) -> String {
    template
        .split('/')
        .map(|segment| {
            if !is_param(segment) {
                segment.to_owned()
            } else if segment.trim_end_matches('}').ends_with("id") {
                "7".to_owned()
            } else {
                "zzparam".to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn declarations() -> Vec<&'static SourceOf> {
    inventory::iter::<SourceOf>.into_iter().collect()
}

/// The declared `GET` commands whose template `path` fits.
fn declared_for(path: &str) -> Vec<&'static str> {
    declarations()
        .into_iter()
        .filter_map(|declared| app::registry::command(declared.command))
        .filter(|command| command.method == Method::Get && fits(command.path, path))
        .map(|command| command.name)
        .collect()
}

// --- the tests

/// Every declaration names one existing `GET` command, once; one carrying a
/// service has a `ServiceAnswer` to find it by; a class floor is one the
/// platform processes; and no concrete path fits two declared commands.
#[test]
fn every_source_declaration_names_a_get_command_and_a_service_answer_or_a_class() {
    let all = declarations();
    assert!(
        all.iter().any(|declared| declared.command == BOUND) && all.iter().any(|declared| declared.command == FLOORED),
        "the fixture's declarations are collected"
    );
    let mut problems = Vec::new();
    for declared in &all {
        let name = declared.command;
        match app::registry::command(name) {
            None => problems.push(format!("{name}: no such command")),
            Some(command) if command.method != Method::Get => {
                problems.push(format!(
                    "{name}: a source is a GET command, not {}",
                    command.method.as_str()
                ));
            }
            Some(_) => {}
        }
        if all.iter().filter(|other| other.command == name).count() != 1 {
            problems.push(format!("{name}: declared more than once"));
        }
        match declared.carries {
            Carries::Service => {
                if !service_answers().iter().any(|answer| answer.command == name) {
                    problems.push(format!("{name}: carries a service but declares no ServiceAnswer"));
                }
            }
            Carries::Class(class) => {
                if class == InformationClass::V4 {
                    problems.push(format!("{name}: class V4 is never processed"));
                }
            }
        }
    }
    let commands: Vec<&Command> = all.iter().filter_map(|d| app::registry::command(d.command)).collect();
    for (index, a) in commands.iter().enumerate() {
        for b in &commands[index + 1..] {
            if overlap(a.path, b.path) {
                problems.push(format!("{} and {}: one path fits both", a.name, b.name));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Every registry command that is not a declared `GET` source, named by a
/// concrete path of its template, is refused; so are an unknown path and a
/// declared path with a segment more or less. The declared ones bind.
#[laravel::test]
async fn a_source_path_resolves_to_exactly_one_declared_get_command(_app: Application) {
    let org = org().await;
    service(BOUND_SERVICE, "V1", &org.team).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let services = [BOUND_SERVICE];

    for api in [BOUND_API, FLOORED_PATH] {
        let (status, body) = checked(&author, &file("probe", api, &services)).await;
        assert_eq!(status, 200, "the declared source `{api}` binds: {body}");
    }

    let mut accepted = Vec::new();
    let mut tried = 0;
    for command in app::registry::commands() {
        let declared = declarations().iter().any(|declared| declared.command == command.name);
        if command.method == Method::Get && declared {
            continue;
        }
        let api = concrete(command.path);
        if !declared_for(&api).is_empty() {
            // The path also fits a declared source: that one binds it.
            continue;
        }
        tried += 1;
        let (status, body) = checked(&author, &file("probe", &api, &services)).await;
        if status != 422 {
            accepted.push(format!(
                "{} {} ({}): {status} {body}",
                command.method.as_str(),
                api,
                command.name
            ));
        }
    }
    assert!(tried > 100, "every command is tried, not only a few: {tried}");
    for api in [
        "/api/source-fixture/nowhere",
        "/api/source-fixture/rows/extra",
        "/api/source-fixture/services/default",
        "/api/source-fixture/services/default/bound/extra",
        "/api/source-fixture/rows/",
    ] {
        let (status, body) = checked(&author, &file("probe", api, &services)).await;
        if status != 422 {
            accepted.push(format!("{api}: {status} {body}"));
        }
    }
    assert!(
        accepted.is_empty(),
        "{} source paths that name no declared GET command are not refused (422), such as:\n{}",
        accepted.len(),
        accepted.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// A source whose path names a service must list that service: the file is
/// refused at check, on both import doors, at the store underneath them
/// (Git import), at restore and at deploy of a version stored before.
#[laravel::test]
async fn a_source_that_omits_the_service_of_its_path_is_refused_on_every_door(app: Application) {
    let org = org().await;
    service(BOUND_SERVICE, "V1", &org.team).await;
    service("component:default/other", "V1", &org.team).await;
    let author = person(&org, &[AUTHOR]).await;
    let second = person(&org, &[DEPLOY, VIEW]).await;

    let omits = file("omits", BOUND_API, &["component:default/other"]);
    let (status, body) = checked(&author, &omits).await;
    assert_eq!(status, 422, "check: {body}");
    let (status, body) = import(&app, &author, &omits).await;
    assert_eq!(status, 422, "REST: {body}");
    let (status, body) = import_mcp(&app, &author, &omits).await;
    assert_eq!(status, 422, "MCP: {body}");
    let spec = pipeline::parse(&omits).expect("the file itself is valid");
    let sources = pipeline_sources(&spec);
    let saved = app::bundles::bi_platform::pipelines::save(author.id, &spec, &sources).await;
    assert_eq!(saved.err().map(|error| error.status().as_u16()), Some(422), "save");
    let link = app::bundles::bi_platform::pipelines::GitLink {
        path: "pipelines/omits.py",
        commit: "0000000000000000000000000000000000000000",
    };
    let saved = app::bundles::bi_platform::pipelines::save_linked(author.id, &spec, &sources, Some(link)).await;
    assert_eq!(
        saved.err().map(|error| error.status().as_u16()),
        Some(422),
        "Git import"
    );

    // Naming the bound service binds; more services only raise the class.
    let both = file("both", BOUND_API, &[BOUND_SERVICE, "component:default/other"]);
    let (status, body) = import(&app, &author, &both).await;
    assert_eq!(status, 201, "{body}");

    // A version stored before the rule is refused when it is deployed or restored.
    let good = file("planted", BOUND_API, &[BOUND_SERVICE]);
    assert_eq!(import(&app, &author, &good).await.0, 201);
    let bad_text = good.replace(BOUND_SERVICE, "component:default/other");
    let bad_spec = stored_spec("planted")
        .await
        .replace(BOUND_SERVICE, "component:default/other");
    plant("planted", 2, &bad_text, &bad_spec).await;
    let restore = json!({ "key": "planted", "number": 2 });
    let (status, body) = doors::rest(&app, &author, command("bi_platform.pipelines.restore"), &restore).await;
    assert_eq!(status, 422, "restore: {body}");
    let before = deployment_count().await;
    let (status, body) = deploy_version(&app, &second, "planted", 2).await;
    assert_eq!(status, 422, "deploy: {body}");
    assert_eq!(deployment_count().await, before, "nothing deployed");
    let (status, body) = deploy_version(&app, &second, "planted", 1).await;
    assert_eq!(status, 201, "the bound version deploys: {body}");
}

/// A source with a class floor lands in the gold schema of the floor even
/// when its declared services are all of a lower class (P15).
#[laravel::test]
async fn a_gold_table_is_never_below_the_class_of_its_source_command(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.team).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let second = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let text = file("floored", FLOORED_PATH, &["component:default/open"]);
    let (status, body) = import(&app, &author, &text).await;
    assert_eq!(status, 201, "{body}");
    let (status, body) = deploy_version(&app, &second, "floored", 1).await;
    assert_eq!(status, 201, "{body}");
    let list = deployed(&app, &second).await;
    let pipeline = list["pipelines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|pipeline| pipeline["key"] == "floored")
        .unwrap_or_else(|| panic!("deployed: {list}"));
    let gold = pipeline["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|target| target["node"] == "gold_floored")
        .unwrap_or_else(|| panic!("targets: {pipeline}"));
    assert_eq!(gold["schema"], "gold_v2", "the floor of the source command: {pipeline}");

    // An account cleared only for V1 does not get it.
    let v1 = person(&org, &[VIEW]).await;
    let keys: Vec<String> = deployed(&app, &v1).await["pipelines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pipeline| pipeline["key"].as_str().unwrap().to_owned())
        .collect();
    assert!(!keys.contains(&"floored".to_owned()), "{keys:?}");
}

/// A deployed version that breaks the rule (stored before it) is not listed
/// to run, and the list is incomplete, so no sweep drops its tables.
#[laravel::test]
async fn a_stored_version_breaking_the_source_rule_is_left_out_and_the_list_is_incomplete(app: Application) {
    let org = org().await;
    service(BOUND_SERVICE, "V1", &org.team).await;
    service("component:default/other", "V1", &org.team).await;
    let author = person(&org, &[AUTHOR]).await;
    let second = person(&org, &[DEPLOY, VIEW]).await;
    let breaks: [(&str, &str, &str); 2] = [
        ("omits", BOUND_SERVICE, "component:default/other"),
        ("undeclared", BOUND_API, "/api/source-fixture/plain/bound"),
    ];
    for (key, from, to) in breaks {
        let good = file(key, BOUND_API, &[BOUND_SERVICE]);
        assert_eq!(import(&app, &author, &good).await.0, 201, "{key}");
        plant(
            key,
            2,
            &good.replace(from, to),
            &stored_spec(key).await.replace(from, to),
        )
        .await;
        plant_deployment(key, 2, &second).await;
    }
    let fresh = file("fresh", BOUND_API, &[BOUND_SERVICE]);
    assert_eq!(import(&app, &author, &fresh).await.0, 201);
    assert_eq!(deploy_version(&app, &second, "fresh", 1).await.0, 201);
    let body = deployed(&app, &second).await;
    let keys: Vec<&str> = body["pipelines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pipeline| pipeline["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["fresh"], "no version breaking the source rule is listed: {body}");
    assert_eq!(body["complete"], false, "their tables stay until they are replaced");
}

/// Every pipeline file of the repository names declared sources only and
/// imports as it is.
#[laravel::test]
async fn every_curated_pipeline_file_binds(app: Application) {
    let org = org().await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let mut files: Vec<_> = std::fs::read_dir("bi/pipelines")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "py"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    let mut unbound = Vec::new();
    for path in &files {
        let text = std::fs::read_to_string(path).unwrap();
        let spec = pipeline::parse(&text).unwrap_or_else(|problems| panic!("{}: {problems:?}", path.display()));
        for reference in pipeline_sources(&spec) {
            service(&reference, "V1", &org.team).await;
        }
        for node in &spec.nodes {
            if let Kind::Source { api, .. } = &node.kind {
                let found = declared_for(api);
                if found.len() != 1 {
                    unbound.push(format!("{}: `{api}` fits declared sources {found:?}", path.display()));
                }
            }
        }
        let (status, body) = import(&app, &author, &text).await;
        assert_eq!(status, 201, "{}: {body}", path.display());
    }
    assert!(
        unbound.is_empty(),
        "every source names exactly one declared GET command:\n{}",
        unbound.join("\n")
    );
}

// --- the floors in detail (Fable review of #604)

/// Stores service `reference` with data class `data` and entry class
/// `entry`, owned by `owner`.
async fn service_with_entry(reference: &str, data: &str, entry: &str, owner: &OrgUnit) {
    let mut values = Map::new();
    values.insert("confidentiality_data".to_owned(), json!(data));
    values.insert("confidentiality_code".to_owned(), json!(entry));
    values.insert("confidentiality_docs".to_owned(), json!("V1"));
    values.insert("owning_unit".to_owned(), json!(owner.id));
    app::bundles::software_catalog::meta::store(reference, &values)
        .await
        .unwrap();
}

/// The gold schema `deployed` names for node `node` of pipeline `key`.
fn gold_schema(list: &Value, key: &str, node: &str) -> String {
    let pipeline = list["pipelines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|pipeline| pipeline["key"] == key)
        .unwrap_or_else(|| panic!("{key} not deployed: {list}"));
    pipeline["targets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|target| target["node"] == node)
        .and_then(|target| target["schema"].as_str())
        .unwrap_or_else(|| panic!("no target {node}: {pipeline}"))
        .to_owned()
}

fn keys(list: &Value) -> Vec<String> {
    list["pipelines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pipeline| pipeline["key"].as_str().unwrap().to_owned())
        .collect()
}

/// A member of the root cleared for V2 only on `unit`, holding `keys` on
/// the root.
async fn person_cleared_on(org: &Org, keys: &[&str], unit: &OrgUnit) -> User {
    let user = person(org, keys).await;
    let role = create!(Role {
        org_unit_id: unit.id,
        name: format!("v2_{}", user.id)
    })
    .await
    .unwrap();
    create!(RolePermission {
        role_id: role.id,
        permission: READ_V2
    })
    .await
    .unwrap();
    create!(RoleAssignment {
        role_id: role.id,
        user_id: user.id,
        org_unit_id: unit.id
    })
    .await
    .unwrap();
    user
}

/// The real source declarations: the caller's tickets are V2 rows, the
/// catalog entry of a service answers that service.
#[test]
fn the_platforms_sources_are_declared_as_they_answer() {
    let declared = |command: &str| {
        inventory::iter::<SourceOf>
            .into_iter()
            .find(|source| source.command == command)
            .map(|source| source.carries)
    };
    assert_eq!(declared("tickets.mine"), Some(Carries::Class(InformationClass::V2)));
    assert_eq!(declared("software_catalog.show"), Some(Carries::Service));
}

/// A path that answers a catalog entry carries the entry's fields, owner
/// and relations: the entry's class is the source's floor, also above the
/// service's data class, in the gold schema and in the class shown.
#[laravel::test]
async fn the_catalog_entry_class_is_the_floor_of_a_bound_source(app: Application) {
    let org = org().await;
    service_with_entry(BOUND_SERVICE, "V1", "V2", &org.team).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let second = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let (status, body) = import(&app, &author, &file("entry", BOUND_API, &[BOUND_SERVICE])).await;
    assert_eq!(status, 201, "{body}");
    let (status, body) = deploy_version(&app, &second, "entry", 1).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        gold_schema(&deployed(&app, &second).await, "entry", "gold_entry"),
        "gold_v2"
    );
    let (status, shown) = doors::rest(
        &app,
        &author,
        command("bi_platform.pipelines.show"),
        &json!({ "key": "entry" }),
    )
    .await;
    assert_eq!((status, shown["class"].as_str()), (200, Some("V2")), "{shown}");

    // With the entry at V1 too, the source stays V1, also as shown.
    service_with_entry(BOUND_SERVICE, "V1", "V1", &org.team).await;
    assert_eq!(
        gold_schema(&deployed(&app, &second).await, "entry", "gold_entry"),
        "gold_v1"
    );
    let (status, shown) = doors::rest(
        &app,
        &author,
        command("bi_platform.pipelines.show"),
        &json!({ "key": "entry" }),
    )
    .await;
    assert_eq!((status, shown["class"].as_str()), (200, Some("V1")), "{shown}");
}

/// A floored source beside a higher one: the floor raises its own
/// services, so a reader needs V2 on the unit owning the low service too,
/// not only on the unit owning the high one.
#[laravel::test]
async fn a_floor_raises_its_own_services_beside_a_higher_source(app: Application) {
    let org = org().await;
    let other = unit(Some(&org.root), "team-b").await;
    service("component:default/low", "V1", &org.team).await;
    service(BOUND_SERVICE, "V2", &other).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let second = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let text = format!(
        "\"\"\"Two sources.\"\"\"\n\nfrom ulb_pipelines import pipeline, source, sql\n\n\
         pipeline(key=\"mixed\", title=\"Gemischt\")\n\n\n\
         @source(api=\"{FLOORED_PATH}\", services=[\"component:default/low\"])\ndef bronze_rows(): ...\n\n\n\
         @source(api=\"{BOUND_API}\", services=[\"{BOUND_SERVICE}\"])\ndef bronze_bound(): ...\n\n\n\
         @sql(layer=\"gold\")\ndef gold_mixed(bronze_rows, bronze_bound):\n    \"\"\"Rows.\"\"\"\n    return \"\"\"\n        \
         SELECT count(*) AS n FROM {{bronze_rows}} JOIN {{bronze_bound}} ON true\n        \"\"\"\n"
    );
    let (status, body) = import(&app, &author, &text).await;
    assert_eq!(status, 201, "{body}");
    let (status, body) = deploy_version(&app, &second, "mixed", 1).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        gold_schema(&deployed(&app, &second).await, "mixed", "gold_mixed"),
        "gold_v2"
    );

    let high_only = person_cleared_on(&org, &[VIEW], &other).await;
    assert!(!keys(&deployed(&app, &high_only).await).contains(&"mixed".to_owned()));
    let both = person_cleared_on(&org, &[VIEW], &org.root).await;
    assert!(keys(&deployed(&app, &both).await).contains(&"mixed".to_owned()));
}

/// A floor this zone does not admit counts as V4: such a source is never
/// deployed (in zone N; a V3 zone admits it).
#[laravel::test]
async fn a_floor_above_the_zone_is_never_processed(app: Application) {
    let org = org().await;
    service("component:default/open", "V1", &org.team).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let second = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let (status, body) = import(
        &app,
        &author,
        &file("secret", FLOORED_V3_PATH, &["component:default/open"]),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    let (status, body) = deploy_version(&app, &second, "secret", 1).await;
    let admitted = app::zones::ZONE.admits(InformationClass::V3);
    assert_eq!(status, if admitted { 201 } else { 422 }, "{body}");
    assert_eq!(deployment_count().await, i64::from(admitted));
}
