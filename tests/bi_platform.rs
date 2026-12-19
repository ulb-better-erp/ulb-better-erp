//! Bundle `bi-platform`, slice #370 (BI-06, DAC-02): the dataset registry
//! and its gate. A dataset is shown when the zone admits the highest data
//! class of its source services and the viewer's clearance on every
//! source's owning unit reaches that source's class; hidden and missing
//! datasets answer the same on REST and MCP. The pure rules are tested in
//! `crates/core/src/data_access_tests.rs` and the bundle crate.

mod doors;

use app::bundles::bi_platform::{GATED_READS, KEY};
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

/// Every read command of the bundle is listed as gated by the data class,
/// so a new read cannot bypass `visible` unnoticed.
#[test]
fn every_bi_read_command_declares_its_datasets() {
    let mut reads: Vec<&str> = app::registry::commands()
        .into_iter()
        .filter(|command| command.bundle == KEY && command.method == Method::Get)
        .map(|command| command.name)
        .collect();
    reads.sort_unstable();
    let mut gated = GATED_READS.to_vec();
    gated.sort_unstable();
    assert_eq!(
        reads, gated,
        "a read command of bi-platform must answer through `visible` and be listed in GATED_READS"
    );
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
