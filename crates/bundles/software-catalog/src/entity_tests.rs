use serde_json::{Value, json};

use super::{
    EntityRef, Kind, Relation, all_relations, canonical, check_name, check_tag, dangling, duplicates, is_web_url, read,
};
use crate::tests::Rng;
use crate::{read_file, yaml};

const EXAMPLES: &str = include_str!("../fixtures/backstage-examples.yaml");

fn component() -> Value {
    json!({
        "apiVersion": "backstage.io/v1alpha1",
        "kind": "Component",
        "metadata": { "name": "opac" },
        "spec": { "type": "website", "lifecycle": "production", "owner": "team-katalog" },
    })
}

fn reference(text: &str) -> EntityRef {
    EntityRef::parse_full(text).expect("a full reference")
}

// req: CAT-02.1
#[test]
fn every_example_of_backstages_descriptor_page_is_accepted() {
    let read = read_file(EXAMPLES).expect("readable");
    assert_eq!(read.problems, [], "Backstage's own examples must pass");
    let refs: Vec<String> = read
        .entities
        .iter()
        .map(|entity| entity.reference.to_string())
        .collect();
    assert_eq!(
        refs,
        [
            "component:default/artist-web",
            "api:default/petstore",
            "component:default/artist-web",
            "template:default/v1beta2-demo",
            "api:default/artist-api",
            "group:default/infrastructure",
            "user:default/jdoe",
            "resource:default/artists-db",
            "system:default/artist-engagement-portal",
            "domain:default/artists",
            "location:default/org-data",
        ]
    );
    // Kinds the catalog does not show are kept unchecked.
    let unchecked: Vec<&str> = read
        .entities
        .iter()
        .filter(|entity| entity.kind.is_none())
        .map(|entity| entity.reference.kind.as_str())
        .collect();
    assert_eq!(unchecked, ["template", "group", "user", "location"]);
    assert_eq!(
        read.entities[0].relations,
        [
            (Relation::OwnedBy, reference("group:default/artist-relations-team")),
            (Relation::PartOf, reference("system:default/public-websites")),
        ]
    );
}

/// Every rule break of a component, each refused with its field named.
#[test]
fn every_rule_break_is_refused_with_its_field() {
    type Break = (&'static str, fn(&mut Value));
    let breaks: [Break; 26] = [
        ("apiVersion", |d| d["apiVersion"] = json!("v1")),
        ("apiVersion", |d| d["apiVersion"] = json!(null)),
        ("kind", |d| d["kind"] = json!("")),
        ("kind", |d| d["kind"] = json!("x".repeat(64))),
        ("kind", |d| d["kind"] = json!("my-kind")),
        ("metadata", |d| d["metadata"] = json!(null)),
        ("metadata.name", |d| d["metadata"]["name"] = json!("")),
        ("metadata.name", |d| d["metadata"]["name"] = json!("a--b")),
        ("metadata.name", |d| d["metadata"]["name"] = json!("x".repeat(64))),
        ("metadata.name", |d| d["metadata"]["name"] = json!("ä")),
        ("metadata.namespace", |d| d["metadata"]["namespace"] = json!("a_b")),
        ("metadata.namespace", |d| d["metadata"]["namespace"] = json!(3)),
        ("metadata.title", |d| d["metadata"]["title"] = json!(["x"])),
        ("metadata.description", |d| d["metadata"]["description"] = json!(1)),
        ("metadata.labels", |d| d["metadata"]["labels"] = json!({ "a": 1 })),
        ("metadata.annotations", |d| d["metadata"]["annotations"] = json!(["a"])),
        ("metadata.tags", |d| d["metadata"]["tags"] = json!("java")),
        ("metadata.tags[0]", |d| d["metadata"]["tags"] = json!(["Java"])),
        ("metadata.links[0].url", |d| {
            d["metadata"]["links"] = json!([{ "title": "ohne URL" }]);
        }),
        ("metadata.links[0].title", |d| {
            d["metadata"]["links"] = json!([{ "url": "https://a.b", "title": 1 }]);
        }),
        ("spec", |d| d["spec"] = json!("x")),
        ("spec.type", |d| d["spec"]["type"] = json!(null)),
        ("spec.owner", |d| d["spec"]["owner"] = json!(null)),
        ("spec.dependsOn[0]", |d| d["spec"]["dependsOn"] = json!(["datenbank"])),
        ("spec.dependsOn[0]", |d| d["spec"]["dependsOn"] = json!(["api:suche"])),
        ("spec.providesApis", |d| d["spec"]["providesApis"] = json!("suche")),
    ];
    for (field, change) in breaks {
        let mut document = component();
        change(&mut document);
        let problems = read(&document).expect_err(field);
        assert!(
            problems.iter().any(|problem| problem.field == field),
            "{field}: expected a problem there, got {problems:?}"
        );
    }
    assert!(read(&component()).is_ok());
}

#[test]
fn each_kind_requires_its_own_fields() {
    let required = [
        (Kind::Component, vec!["spec.lifecycle", "spec.owner", "spec.type"]),
        (
            Kind::Api,
            vec!["spec.definition", "spec.lifecycle", "spec.owner", "spec.type"],
        ),
        (Kind::Resource, vec!["spec.owner", "spec.type"]),
        (Kind::System, vec!["spec.owner"]),
        (Kind::Domain, vec!["spec.owner"]),
    ];
    for (kind, fields) in required {
        let document = json!({
            "apiVersion": "backstage.io/v1alpha1", "kind": kind.label(), "metadata": { "name": "x" }, "spec": {},
        });
        let problems = read(&document).expect_err(kind.label());
        let named: Vec<&str> = problems.iter().map(|problem| problem.field.as_str()).collect();
        assert_eq!(named, fields, "{kind:?}");
    }
}

#[test]
fn references_follow_backstages_defaults() {
    let cases = [
        ("suche", Some("api"), "ulb", Ok("api:ulb/suche")),
        ("extern/suche", Some("api"), "ulb", Ok("api:extern/suche")),
        ("Component:ULB/OPAC", None, "default", Ok("component:ulb/opac")),
        ("group:team-a", None, "default", Ok("group:default/team-a")),
        (
            "petstore@example.com",
            Some("system"),
            "default",
            Ok("system:default/petstore@example.com"),
        ),
        ("suche", None, "default", Err(())),
        (":suche", None, "default", Err(())),
        ("api:/suche", None, "default", Err(())),
        ("api:ulb/", None, "default", Err(())),
        ("api:a\nb", None, "default", Err(())),
    ];
    for (text, kind, namespace, expected) in cases {
        let parsed = EntityRef::parse(text, kind, namespace)
            .map(|reference| reference.to_string())
            .map_err(|_| ());
        assert_eq!(parsed, expected.map(str::to_owned), "{text}");
    }
    assert_eq!(EntityRef::parse_full("api:suche"), None);
    assert_eq!(reference("api:ulb/suche").shown_kind(), Some(Kind::Api));
    assert_eq!(reference("group:ulb/a").shown_kind(), None);
}

#[test]
fn name_and_tag_rules_match_backstage() {
    for good in [
        "a",
        "visits-tracking-service",
        "CircleciBuildsDumpV2_avro_gcs",
        "a.b",
        &"x".repeat(63),
    ] {
        assert_eq!(check_name(good), Ok(()), "{good}");
    }
    for bad in ["", "-a", "a-", "a--b", "a b", "a/b", "ä", &"x".repeat(64)] {
        assert!(check_name(bad).is_err(), "{bad}");
    }
    for good in ["java", "c++", "c#", "team:a-b"] {
        assert_eq!(check_tag(good), Ok(()), "{good}");
    }
    for bad in ["Java", "a_b", "", "-a", "a b"] {
        assert!(check_tag(bad).is_err(), "{bad}");
    }
}

#[test]
fn only_absolute_web_urls_are_links() {
    for good in ["https://gitlab.example.org/x", "http://a", "HTTPS://A.B/c?d#e"] {
        assert!(is_web_url(good), "{good}");
    }
    for bad in [
        "javascript:alert(1)",
        "data:text/html,x",
        "//a.b",
        "https://",
        "https:///x",
        "ftp://a",
        "https://a b",
        "/x",
    ] {
        assert!(!is_web_url(bad), "{bad}");
    }
}

#[test]
fn relations_are_listed_from_both_ends() {
    let text = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata: {name: web}\n\
                spec: {type: website, lifecycle: production, owner: team-a, system: suche, providesApis: [such-api], \
                dependsOn: ['resource:index']}\n";
    let read = read_file(text).expect("readable");
    let all = all_relations(&read.entities);
    let web = reference("component:default/web");
    let index = reference("resource:default/index");
    assert!(all[&web].contains(&(Relation::DependsOn, index.clone())));
    assert!(all[&index].contains(&(Relation::DependencyOf, web.clone())));
    assert!(all[&reference("api:default/such-api")].contains(&(Relation::ApiProvidedBy, web.clone())));
    assert!(all[&reference("system:default/suche")].contains(&(Relation::HasPart, web.clone())));
    assert!(all[&reference("group:default/team-a")].contains(&(Relation::OwnerOf, web)));
    // Every relation has its reverse at the other end (generated files).
    let mut rng = Rng::new(7);
    for _ in 0..100 {
        let documents: Vec<Value> = (0..6).map(|_| rng.document()).collect();
        let entities: Vec<_> = documents
            .iter()
            .filter_map(|document| super::read(document).ok())
            .collect();
        let all = all_relations(&entities);
        for (source, relations) in &all {
            for (relation, target) in relations {
                assert!(
                    all[target].contains(&(relation.reverse(), source.clone())),
                    "{source} {relation:?} {target}"
                );
            }
        }
    }
}

#[test]
fn missing_targets_and_duplicates_are_found_but_owners_are_not_checked() {
    let text = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata: {name: web}\n\
                spec: {type: website, lifecycle: production, owner: team-a, system: suche}\n---\n\
                apiVersion: backstage.io/v1alpha1\nkind: System\nmetadata: {name: Web}\nspec: {owner: team-a}\n---\n\
                apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata: {name: WEB}\n\
                spec: {type: website, lifecycle: production, owner: team-a}\n";
    let entities = read_file(text).expect("readable").entities;
    assert_eq!(
        dangling(&entities),
        [(reference("component:default/web"), reference("system:default/suche"))]
    );
    assert_eq!(duplicates(&entities), [reference("component:default/web")]);
}

#[test]
fn canonical_order_never_changes_a_value() {
    let mut rng = Rng::new(11);
    for _ in 0..300 {
        let document = if rng.chance(50) {
            rng.document()
        } else {
            rng.map_value(3)
        };
        assert_eq!(canonical(&document), document);
        // A map is never null, so the file holds exactly this document.
        assert_eq!(
            yaml::load(&crate::write_file(std::slice::from_ref(&document))),
            Ok(vec![document.clone()])
        );
    }
}

#[test]
fn a_problem_reads_as_field_and_message() {
    let problems = read(&json!({ "kind": "Component" })).expect_err("incomplete");
    let texts: Vec<String> = problems.iter().map(ToString::to_string).collect();
    assert!(texts.contains(&"metadata: is required".to_owned()), "{texts:?}");
}

#[test]
fn other_kinds_need_an_api_version_and_a_kind_of_up_to_63_characters() {
    let other = |kind: String, api: Value| json!({ "apiVersion": api, "kind": kind, "metadata": { "name": "x" } });
    assert!(read(&other("x".repeat(63), json!("example.com/v1"))).is_ok());
    let problems = read(&other("Group".to_owned(), Value::Null)).expect_err("no apiVersion");
    assert_eq!(
        problems
            .iter()
            .map(|problem| problem.field.as_str())
            .collect::<Vec<_>>(),
        ["apiVersion"]
    );
}

#[test]
fn optional_text_fields_of_the_spec_must_be_text() {
    let system = json!({
        "apiVersion": "backstage.io/v1alpha1", "kind": "System", "metadata": { "name": "x" },
        "spec": { "owner": "t", "type": 1 },
    });
    let problems = read(&system).expect_err("type is no text");
    assert_eq!(
        problems
            .iter()
            .map(|problem| problem.field.as_str())
            .collect::<Vec<_>>(),
        ["spec.type"]
    );
}

#[test]
fn an_api_definition_may_be_a_substitution_of_one_location() {
    let api = |definition: Value| {
        json!({
            "apiVersion": "backstage.io/v1alpha1", "kind": "API", "metadata": { "name": "x" },
            "spec": { "type": "openapi", "lifecycle": "production", "owner": "t", "definition": definition },
        })
    };
    for good in [
        json!("openapi: 3.0.0"),
        json!({ "$text": "https://a.b/c.json" }),
        json!({ "$yaml": "./api.yaml" }),
    ] {
        assert!(read(&api(good.clone())).is_ok(), "{good}");
    }
    for bad in [
        json!({ "$text": 1 }),
        json!({ "$text": "a", "$json": "b" }),
        json!({ "a": "b" }),
        json!({}),
        json!(""),
    ] {
        assert!(read(&api(bad.clone())).is_err(), "{bad}");
    }
    assert!(!super::is_substitution(&json!("$text")));
}
