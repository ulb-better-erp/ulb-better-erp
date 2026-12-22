use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Map, Value, json};
use ulb_bundle_gitlab_sync::api::Failure;

use super::*;
use crate::read_file;
use crate::transport_tests::{Recorded, block_on};

fn map(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        other => panic!("no map: {other}"),
    }
}

fn component() -> Value {
    json!({
        "apiVersion": "backstage.io/v1alpha1",
        "kind": "Component",
        "metadata": {
            "name": "opac",
            "title": "OPAC",
            "description": "Katalog",
            "annotations": { "example.org/own": "kept" },
            "x-unknown": { "kept": true },
        },
        "spec": {
            "type": "website",
            "lifecycle": "production",
            "owner": "team-katalog",
            "consumesApis": ["katalog-api"],
            "x-own": 1,
        },
    })
}

fn paths(kind: Kind) -> Vec<String> {
    editable(kind).into_iter().map(|field| field.path).collect()
}

fn problems(result: Result<Value, Vec<Problem>>) -> Vec<String> {
    result.unwrap_err().iter().map(ToString::to_string).collect()
}

#[test]
fn the_fields_of_a_kind_come_from_its_rules() {
    assert_eq!(
        paths(Kind::Component),
        [
            "metadata.title",
            "metadata.description",
            "spec.type",
            "spec.lifecycle",
            "spec.owner",
            "spec.system",
            "spec.subcomponentOf",
            "spec.providesApis",
            "spec.consumesApis",
            "spec.dependsOn",
            "spec.dependencyOf",
            "metadata.tags",
            "metadata.links",
        ]
    );
    assert!(
        !paths(Kind::Api).contains(&"spec.definition".to_owned()),
        "an API's definition stays in the file"
    );
    assert!(paths(Kind::Domain).contains(&"spec.subdomainOf".to_owned()));
    let owner = editable(Kind::System)
        .into_iter()
        .find(|field| field.path == "spec.owner")
        .unwrap();
    assert!(owner.required);
    assert_eq!(
        owner.shape,
        Shape::Ref {
            default_kind: Some("group"),
            kinds: &["group", "user"]
        }
    );
    let document = component();
    let consumes = editable(Kind::Component)
        .into_iter()
        .find(|field| field.path == "spec.consumesApis")
        .unwrap();
    assert_eq!(value_of(&document, &consumes), json!(["katalog-api"]));
    let tags = editable(Kind::Component)
        .into_iter()
        .find(|field| field.path == "metadata.tags")
        .unwrap();
    assert_eq!(value_of(&document, &tags), json!([]), "a missing list is an empty one");
}

#[test]
fn an_edit_keeps_unknown_fields_and_the_spelling_of_unchanged_references() {
    let edit = map(json!({
        "metadata.title": "  OPAC der ULB ",
        "metadata.description": "",
        "spec.owner": "group:default/team-katalog",
        "spec.consumesApis": ["api:default/katalog-api", "suche-api"],
        "metadata.tags": ["katalog", " "],
        "metadata.links": [{ "url": "https://opac.example.org", "title": "" }, { "url": "", "title": "" }],
    }));
    let out = apply(&component(), &edit).unwrap();
    assert_eq!(out["metadata"]["title"], "OPAC der ULB");
    assert!(out["metadata"].get("description").is_none(), "empty removes");
    assert_eq!(
        out["spec"]["owner"], "team-katalog",
        "the same reference keeps its spelling"
    );
    assert_eq!(
        out["spec"]["consumesApis"],
        json!(["api:default/katalog-api", "suche-api"])
    );
    assert_eq!(out["metadata"]["tags"], json!(["katalog"]));
    assert_eq!(out["metadata"]["links"], json!([{ "url": "https://opac.example.org" }]));
    assert_kept(&out);
}

/// What an edit does not name is as it was: unknown fields, annotations, other fields.
fn assert_kept(out: &Value) {
    assert_eq!(out["metadata"]["x-unknown"], json!({ "kept": true }));
    assert_eq!(out["metadata"]["annotations"], json!({ "example.org/own": "kept" }));
    assert_eq!(out["spec"]["x-own"], 1);
    assert_eq!(out["spec"]["lifecycle"], "production", "a field not given stays");
}

#[test]
fn references_compare_as_backstage_does() {
    let same = map(json!({ "spec.consumesApis": ["API:default/Katalog-API"] }));
    assert_eq!(
        apply(&component(), &same).unwrap(),
        component(),
        "references compare as Backstage does"
    );
    let other = map(json!({ "spec.owner": "team-suche", "metadata.title": null, "spec.consumesApis": ["suche-api"] }));
    let changed = apply(&component(), &other).unwrap();
    assert_eq!(changed["spec"]["owner"], "team-suche", "another reference is written");
    assert!(
        changed["metadata"].get("title").is_none(),
        "null removes like empty text"
    );
    assert_eq!(
        changed["spec"]["consumesApis"],
        json!(["suche-api"]),
        "a list of as many other references"
    );
    let reordered = map(json!({ "spec.consumesApis": ["katalog-api", "suche-api"] }));
    assert_eq!(
        apply(&component(), &reordered).unwrap()["spec"]["consumesApis"],
        json!(["katalog-api", "suche-api"])
    );
}

#[test]
fn an_edit_of_a_wrong_shape_or_against_the_rules_is_refused_with_its_field() {
    let cases = [
        (json!({ "metadata.name": "other" }), "metadata.name: is not edited here"),
        (json!({ "spec.definition": "x" }), "spec.definition: is not edited here"),
        (json!({ "metadata.title": 3 }), "metadata.title: must be text"),
        (json!({ "metadata.tags": "katalog" }), "metadata.tags: must be a list"),
        (
            json!({ "metadata.title": "x".repeat(MAX_TEXT + 1) }),
            "metadata.title: has at most 200 characters",
        ),
        (
            json!({ "metadata.description": "x".repeat(MAX_DESCRIPTION + 1) }),
            "metadata.description: has at most 4000 characters",
        ),
        (
            json!({ "spec.dependsOn": vec!["component:a"; MAX_ENTRIES + 1] }),
            "spec.dependsOn: has at most 50 entries",
        ),
        (
            json!({ "metadata.links": [{ "url": "", "title": "Ohne Adresse" }] }),
            "metadata.links: a link needs its address",
        ),
        (
            json!({ "metadata.links": [{ "url": 1 }] }),
            "metadata.links: must be text",
        ),
        (json!({ "spec.owner": "" }), "spec.owner: is required"),
        (
            json!({ "spec.system": "component:opac" }),
            "spec.system: must point to a system",
        ),
        (json!({ "metadata.tags": ["Kein Tag!"] }), "metadata.tags[0]"),
    ];
    for (edit, expected) in cases {
        let found = problems(apply(&component(), &map(edit.clone())));
        assert!(
            found.iter().any(|problem| problem.starts_with(expected)),
            "{edit}: {found:?}"
        );
    }
}

#[test]
fn the_limits_themselves_are_allowed_and_other_kinds_are_not_edited() {
    let exactly = map(json!({ "metadata.title": "x".repeat(MAX_TEXT) }));
    assert!(apply(&component(), &exactly).is_ok(), "the limit itself is allowed");
    let entries = map(json!({ "spec.dependsOn": vec!["component:a"; MAX_ENTRIES] }));
    assert!(apply(&component(), &entries).is_ok());

    let group =
        json!({ "apiVersion": "backstage.io/v1alpha1", "kind": "Group", "metadata": { "name": "g" }, "spec": {} });
    assert_eq!(problems(apply(&group, &Map::new())), ["kind: is not edited here"]);
    let broken = json!({ "kind": "Component" });
    assert!(
        apply(&broken, &Map::new()).is_err(),
        "a document that does not read is not edited"
    );
}

const FILE: &str = "apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: katalog
  # a comment
spec:
  owner: team-katalog
---
apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: opac
spec:
  type: website
  lifecycle: production
  owner: team-katalog
  x-own: [1, 2]
";

fn opac() -> EntityRef {
    EntityRef::parse_full("component:default/opac").unwrap()
}

#[test]
fn the_file_is_rewritten_with_only_its_document_changed() {
    let edit = map(json!({ "metadata.title": "OPAC", "spec.system": "katalog" }));
    let text = rewrite(FILE, &opac(), &edit).unwrap();
    let before = yaml::load(FILE).unwrap();
    let after = yaml::load(&text).unwrap();
    assert_eq!(after[0], before[0], "the other document keeps every value");
    assert_eq!(after[1]["spec"]["x-own"], json!([1, 2]));
    let read = read_file(&text).unwrap();
    let edited = read.entities.iter().find(|entity| entity.reference == opac()).unwrap();
    assert_eq!(
        edited.text("metadata.title"),
        Some("OPAC"),
        "the written file reads back as the edit"
    );
    assert_eq!(edited.text("spec.system"), Some("katalog"));
    assert_eq!(read.problems, []);

    let gone = EntityRef::parse_full("component:default/fehlt").unwrap();
    assert_eq!(
        rewrite(FILE, &gone, &edit).unwrap_err(),
        "component:default/fehlt is no longer in catalog-info.yaml"
    );
    assert_eq!(
        rewrite(FILE, &opac(), &map(json!({ "spec.owner": "" }))).unwrap_err(),
        "spec.owner: is required"
    );
    assert!(rewrite("a: [", &opac(), &edit).is_err());
}

#[test]
fn a_branch_name_is_made_of_the_entity_name_only() {
    let reference = |name: &str| EntityRef {
        kind: "component".to_owned(),
        namespace: "default".to_owned(),
        name: name.to_owned(),
    };
    assert_eq!(branch_name(&reference("opac"), 7), "catalog/opac-7");
    assert_eq!(branch_name(&reference("Katalog_API.v2"), 8), "catalog/katalog-api-v2-8");
    assert_eq!(branch_name(&reference("..x..y.."), 9), "catalog/x-y-9");
    assert_eq!(branch_name(&reference("___"), 10), "catalog/change-10");
    assert_eq!(
        branch_name(&reference(&"a".repeat(63)), 11),
        format!("catalog/{}-11", "a".repeat(40))
    );
    assert_eq!(
        branch_name(&reference(&format!("{}-b", "a".repeat(39))), 12),
        format!("catalog/{}-12", "a".repeat(39))
    );
    for name in ["opac", "A b/c", "ä..ö", "x;rm -rf"] {
        let branch = branch_name(&reference(name), 1);
        let rest = branch.strip_prefix("catalog/").unwrap();
        assert!(
            rest.bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'),
            "{branch}"
        );
    }
}

const PROJECT: u64 = 5;
const SHA: &str = "5f1c3a0b9d7e2468ac13579bdf02468ace13579b";

fn plan() -> Plan {
    Plan {
        number: 7,
        project: PROJECT,
        reference: opac(),
        edit: map(json!({ "metadata.title": "OPAC" })),
        author: "Ada Lovelace".to_owned(),
    }
}

const SEARCH: &str =
    "GET /api/v4/projects/5/merge_requests?state=all&source_branch=catalog%2Fopac-7&per_page=100&page=1";
const BRANCH: &str = "GET /api/v4/projects/5/repository/branches/catalog%2Fopac-7";
const COMMIT: &str = "POST /api/v4/projects/5/repository/commits";
const OPEN: &str = "POST /api/v4/projects/5/merge_requests";

fn opened() -> Value {
    json!({ "iid": 3, "web_url": "https://gitlab.example.org/k/opac/-/merge_requests/3", "state": "opened",
            "description": marker(7) })
}

fn gitlab() -> Recorded {
    Recorded::new(Vec::new())
        .answer(SEARCH, 200, json!([]))
        .answer("GET /api/v4/projects/5", 200, json!({ "default_branch": "main" }))
        .answer(BRANCH, 404, json!({ "message": "404 Branch Not Found" }))
        .answer(
            "GET /api/v4/projects/5/repository/tree?per_page=100&page=1",
            200,
            json!([{ "id": SHA, "name": "catalog-info.yaml", "type": "blob" }]),
        )
        .answer(
            &format!("GET /api/v4/projects/5/repository/blobs/{SHA}"),
            200,
            json!({ "size": FILE.len(), "encoding": "base64", "content": STANDARD.encode(FILE), "sha": SHA }),
        )
        .answer(COMMIT, 201, json!({ "id": SHA }))
        .answer(OPEN, 201, opened())
}

fn check_commit(bodies: &[(String, Value)]) {
    let (_, commit) = bodies.iter().find(|(key, _)| key == COMMIT).unwrap();
    assert_eq!(commit["branch"], "catalog/opac-7");
    assert_eq!(
        commit["start_branch"], "main",
        "the base is the default branch, never chosen freely"
    );
    assert_eq!(commit["actions"][0]["action"], "update");
    assert_eq!(commit["actions"][0]["file_path"], "catalog-info.yaml");
    let content = commit["actions"][0]["content"].as_str().unwrap();
    let read = read_file(content).unwrap();
    assert_eq!(read.entities.len(), 2);
    assert_eq!(
        read.entities[1].text("metadata.title"),
        Some("OPAC"),
        "the committed file reads back as the edit"
    );
}

fn check_open(bodies: &[(String, Value)]) {
    let (_, open) = bodies.iter().find(|(key, _)| key == OPEN).unwrap();
    assert_eq!(open["source_branch"], "catalog/opac-7");
    assert_eq!(open["target_branch"], "main");
    let text = open["description"].as_str().unwrap();
    assert!(
        text.contains("Ada Lovelace") && text.contains("<!-- ulb:CAT-7 -->"),
        "{text}"
    );
}

#[test]
fn a_change_becomes_branch_commit_and_merge_request() {
    let recorded = gitlab();
    let request = block_on(ensure(&recorded, &plan())).unwrap();
    assert_eq!(request.iid, 3);
    assert_eq!(request.state, "opened");
    let bodies = recorded.bodies();
    check_commit(&bodies);
    check_open(&bodies);
    assert!(
        !recorded
            .seen()
            .iter()
            .any(|key| key.starts_with("PUT") || key.ends_with("/merge")),
        "the platform never merges"
    );
}

#[test]
fn a_repeated_delivery_makes_nothing_twice() {
    let found = gitlab().answer(
        SEARCH,
        200,
        json!([{ "iid": 1, "web_url": "u", "state": "opened",
        "description": "other" }, opened()]),
    );
    assert_eq!(block_on(ensure(&found, &plan())).unwrap().iid, 3);
    assert_eq!(
        found.seen(),
        [SEARCH],
        "the marked merge request is found: no second one"
    );

    let branch_made = gitlab().answer(BRANCH, 200, json!({ "name": "catalog/opac-7" }));
    block_on(ensure(&branch_made, &plan())).unwrap();
    let seen = branch_made.seen();
    assert!(
        !seen.iter().any(|key| key == COMMIT),
        "the branch came with the commit: {seen:?}"
    );
    assert_eq!(seen.last().map(String::as_str), Some(OPEN));
}

#[test]
fn what_gitlab_cannot_take_is_named() {
    let invalid = |recorded: &Recorded| match block_on(ensure(recorded, &plan())) {
        Err(Failure::Invalid(message)) => message,
        other => panic!("{other:?}"),
    };
    let empty = gitlab().answer("GET /api/v4/projects/5", 200, json!({ "default_branch": null }));
    assert_eq!(invalid(&empty), "project 5 has no default branch");
    let no_file = gitlab().answer(
        "GET /api/v4/projects/5/repository/tree?per_page=100&page=1",
        200,
        json!([]),
    );
    assert_eq!(invalid(&no_file), "project 5 has no catalog-info.yaml");
    let mut gone = plan();
    gone.reference = EntityRef::parse_full("component:default/fehlt").unwrap();
    gone.number = 7;
    let recorded = gitlab()
        .answer(
            "GET /api/v4/projects/5/merge_requests?state=all&source_branch=catalog%2Ffehlt-7&per_page=100&page=1",
            200,
            json!([]),
        )
        .answer(
            "GET /api/v4/projects/5/repository/branches/catalog%2Ffehlt-7",
            404,
            json!({}),
        );
    assert_eq!(
        block_on(ensure(&recorded, &gone)).unwrap_err(),
        Failure::Invalid("component:default/fehlt is no longer in catalog-info.yaml".to_owned())
    );
    let busy = gitlab().answer(COMMIT, 500, json!({}));
    assert_eq!(block_on(ensure(&busy, &plan())).unwrap_err(), Failure::Status(500));
    let refused = gitlab().answer(BRANCH, 403, json!({}));
    assert_eq!(block_on(ensure(&refused, &plan())).unwrap_err(), Failure::Refused(403));
}

#[test]
fn one_merge_request_is_read_by_its_number_in_the_project() {
    assert_eq!(
        merge_request(5, 12),
        Request::new("/projects/5/merge_requests/12".to_owned())
    );
}
