//! #1046: the deployed list stays complete when an old version's source
//! rises above the zone. Completeness is judged by history visibility, and
//! a source risen to a class the zone does not admit must not make every
//! caller (and Airflow's technical account) see an incomplete list forever,
//! which would block the sweep (B10) for good.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_core::InformationClass;
use ulb_core::zone::data_access::READ_V2;

const VIEW: &str = app::bundles::bi_platform::pipelines::VIEW;
const AUTHOR: &str = app::bundles::bi_platform::pipelines::AUTHOR;
const DEPLOY: &str = app::bundles::bi_platform::deploy::DEPLOY;

const OPEN: &str = "component:default/open";
const OPAC: &str = "component:default/opac";
const SECRET: &str = "component:default/secret";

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

/// A valid pipeline file with `key`, `title` and one source reading `services`.
fn file(key: &str, title: &str, services: &[&str]) -> String {
    let list = services
        .iter()
        .map(|service| format!("\"{service}\""))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "\"\"\"A test pipeline.\"\"\"\n\nfrom ulb_pipelines import pipeline, source, sql\n\n\
         pipeline(key=\"{key}\", title=\"{title}\")\n\n\n\
         @source(api=\"{api}\", services=[{list}])\ndef bronze_{key}(): ...\n\n\n\
         @sql(layer=\"gold\")\ndef gold_{key}(bronze_{key}):\n    \"\"\"Rows.\"\"\"\n    return \"\"\"\n        \
         SELECT count(*) AS n FROM {{bronze_{key}}}\n        \"\"\"\n",
        api = catalog_api(services[0])
    )
}

/// The catalog path that answers the data of `service` (#604).
fn catalog_api(service: &str) -> String {
    format!("/api/catalog/{}", service.replacen(':', "/", 1))
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

/// A read through both doors; they must answer alike.
async fn read(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    if rest.0 == 200 {
        assert_eq!(rest.1, mcp.1, "{name}: REST and MCP alike");
    }
    rest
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

/// The number of the latest version of `key`, read from the database.
async fn latest_number(key: &str) -> Option<i64> {
    db::query!(
        "SELECT max(v.number) FROM bi_pipeline_versions v JOIN bi_pipelines p ON p.id = v.pipeline_id
         WHERE p.key = {key}"
    )
    .scalar::<Option<i64>>()
    .await
    .expect("database")
    .flatten()
}

/// Deploys the latest version of `key` as `user`.
async fn deploy(app: &Application, user: &User, key: &str) -> (u16, Value) {
    doors::rest(
        app,
        user,
        command("bi_platform.pipelines.deploy"),
        &json!({ "key": key, "version": latest_number(key).await.unwrap_or(1) }),
    )
    .await
}

/// A technical account with a reader token, holding `keys`.
async fn technical(org: &Org, keys: &[&str]) -> String {
    let user = person(org, keys).await;
    db::query!("UPDATE users SET kind = 'technical' WHERE id = {user.id}")
        .statement()
        .await
        .unwrap();
    app::registry::reader::issue(&user.email, "Airflow")
        .await
        .unwrap()
        .unwrap()
}

/// The deployed list as Airflow reads it, with the reader `token`.
async fn airflow_reads(app: &Application, token: &str) -> Value {
    let response = app
        .get("/api/bi/deployed-pipelines")
        .header("authorization", format!("Bearer {token}"))
        .await;
    assert_eq!(response.status().as_u16(), 200, "{}", response.text());
    response.json()
}

/// The sorted keys of an answer and its `complete` flag.
fn keys_and_flag(answer: &Value) -> (Vec<String>, Value) {
    let mut keys: Vec<String> = answer["pipelines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|pipeline| pipeline["key"].as_str().unwrap().to_owned())
        .collect();
    keys.sort();
    (keys, answer["complete"].clone())
}

/// The deployed list as `user` reads it on both doors.
async fn deployed(app: &Application, user: &User) -> (Vec<String>, Value) {
    let (status, body) = read(app, user, "bi_platform.pipelines.deployed", &json!({})).await;
    assert_eq!(status, 200, "{body}");
    keys_and_flag(&body)
}

fn listed(keys: &[&str]) -> (Vec<String>, Value) {
    (keys.iter().map(|key| (*key).to_owned()).collect(), json!(true))
}

/// The class above the zone a source is raised to.
fn above_the_zone() -> &'static str {
    let class = InformationClass::V4;
    assert!(!app::zones::ZONE.admits(class), "the zone does not admit V4");
    class.label()
}

/// Lets the warehouse load V2, so the technical account lists V2 pipelines.
async fn clear_the_warehouse_up_to_v2() {
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ('bi-warehouse', 'V2', {now}, {now})"
    )
    .statement()
    .await
    .unwrap();
}

/// P read `open` in version 1 and reads only `opac` in its deployed
/// version 2; `open_rows` reads `open`. Once `open` rises above the zone,
/// `open_rows` leaves the list, P stays on it (the source it runs on is
/// admitted) and the list stays complete, for a person and for Airflow's
/// technical account. P's history stays hidden: show answers 404.
#[laravel::test]
async fn an_old_source_risen_above_the_zone_keeps_the_list_complete(app: Application) {
    let org = org().await;
    service(OPEN, "V1", &org.team).await;
    service(OPAC, "V2", &org.team).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let second = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let reader = person(&org, &[VIEW, READ_V2]).await;
    clear_the_warehouse_up_to_v2().await;
    let airflow = technical(&org, &[VIEW, READ_V2]).await;
    assert_eq!(
        import(&app, &author, &file("history", "Alt", &[OPEN])).await.0,
        201,
        "P v1 reads open"
    );
    assert_eq!(
        import(&app, &author, &file("history", "Neu", &[OPAC])).await.0,
        201,
        "P v2 reads only opac"
    );
    assert_eq!(import(&app, &author, &file("open_rows", "Offen", &[OPEN])).await.0, 201);
    for key in ["history", "open_rows"] {
        assert_eq!(deploy(&app, &second, key).await.0, 201, "{key}");
    }
    assert_eq!(latest_number("history").await, Some(2));
    assert_eq!(
        deployed(&app, &reader).await,
        listed(&["history", "open_rows"]),
        "before the raise"
    );
    assert_eq!(
        keys_and_flag(&airflow_reads(&app, &airflow).await),
        listed(&["history", "open_rows"]),
        "Airflow before the raise"
    );

    service(OPEN, above_the_zone(), &org.team).await;

    let (status, body) = read(
        &app,
        &reader,
        "bi_platform.pipelines.show",
        &json!({ "key": "history" }),
    )
    .await;
    assert_eq!(status, 404, "P's history reads a source above the zone: {body}");
    for (who, user) in [("reader", &reader), ("deployer", &second)] {
        assert_eq!(
            deployed(&app, user).await,
            listed(&["history"]),
            "{who}: P is listed, open_rows is not, the list is complete"
        );
    }
    assert_eq!(
        keys_and_flag(&airflow_reads(&app, &airflow).await),
        listed(&["history"]),
        "Airflow: P is listed, open_rows is not, the sweep may run"
    );
}

/// Any single source rising above the zone never turns a complete list
/// incomplete for a caller who saw it complete.
#[laravel::test]
async fn no_single_source_above_the_zone_makes_the_list_incomplete(app: Application) {
    let org = org().await;
    let classes = [(OPEN, "V1"), (OPAC, "V2")];
    for (reference, class) in classes {
        service(reference, class, &org.team).await;
    }
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let second = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let reader = person(&org, &[VIEW, READ_V2]).await;
    assert_eq!(import(&app, &author, &file("history", "Alt", &[OPEN])).await.0, 201);
    assert_eq!(import(&app, &author, &file("history", "Neu", &[OPAC])).await.0, 201);
    assert_eq!(import(&app, &author, &file("open_rows", "Offen", &[OPEN])).await.0, 201);
    assert_eq!(
        import(&app, &author, &file("opac_rows", "Katalog", &[OPAC])).await.0,
        201
    );
    for key in ["history", "open_rows", "opac_rows"] {
        assert_eq!(deploy(&app, &second, key).await.0, 201, "{key}");
    }
    assert_eq!(deployed(&app, &reader).await.1, json!(true), "before any raise");
    for (reference, class) in classes {
        service(reference, above_the_zone(), &org.team).await;
        assert_eq!(
            deployed(&app, &reader).await.1,
            json!(true),
            "{reference} above the zone: the list stays complete"
        );
        service(reference, class, &org.team).await;
    }
}

/// Guard for the fix of #1046: only a source above the zone is skipped in
/// the history check. A caller lacking the clearance for an old V2 source
/// of P still does not see P, and the list stays incomplete for them,
/// also after another old source rose above the zone.
#[laravel::test]
async fn an_old_source_the_caller_may_not_read_still_hides_the_pipeline(app: Application) {
    let org = org().await;
    service(OPEN, "V1", &org.team).await;
    service(OPAC, "V2", &org.team).await;
    service(SECRET, "V1", &org.team).await;
    let author = person(&org, &[AUTHOR, READ_V2]).await;
    let second = person(&org, &[DEPLOY, VIEW, READ_V2]).await;
    let viewer = person(&org, &[VIEW]).await;
    for (title, source) in [("Eins", OPEN), ("Zwei", OPAC), ("Drei", SECRET)] {
        assert_eq!(
            import(&app, &author, &file("history", title, &[source])).await.0,
            201,
            "{title}"
        );
    }
    assert_eq!(deploy(&app, &second, "history").await.0, 201);
    let hidden = (Vec::<String>::new(), json!(false));
    assert_eq!(deployed(&app, &viewer).await, hidden, "the old V2 source hides P");
    service(OPEN, above_the_zone(), &org.team).await;
    assert_eq!(deployed(&app, &viewer).await, hidden, "still hidden after the raise");
    let (status, _) = read(
        &app,
        &viewer,
        "bi_platform.pipelines.show",
        &json!({ "key": "history" }),
    )
    .await;
    assert_eq!(status, 404);
    assert_eq!(
        deployed(&app, &second).await,
        listed(&["history"]),
        "the cleared caller sees P"
    );
}
