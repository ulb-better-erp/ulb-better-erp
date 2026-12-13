use super::{Filter, detail, facets, list, summary};
use crate::entity::Relation;
use crate::read_file;

const CATALOG: &str = r#"
apiVersion: backstage.io/v1alpha1
kind: System
metadata:
  name: suche
  title: Katalogsuche
spec:
  owner: team-katalog
  domain: recherche
---
apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: opac
  title: OPAC
  description: Die Rechercheoberfläche
  tags: [java, web]
  links:
    - url: https://opac.example.org
      title: Startseite
    - url: javascript:alert(1)
  annotations:
    backstage.io/techdocs-ref: dir:.
  x-own: behalten
spec:
  type: website
  lifecycle: production
  owner: team-katalog
  system: suche
  consumesApis: [such-api]
  dependsOn: ["resource:index"]
  x-spec: 1
---
apiVersion: backstage.io/v1alpha1
kind: API
metadata:
  name: such-api
spec:
  type: openapi
  lifecycle: experimental
  owner: group:team-suche
  system: suche
  definition: "openapi: 3.0.0"
---
apiVersion: backstage.io/v1alpha1
kind: Group
metadata:
  name: team-katalog
spec:
  type: team
  children: []
"#;

fn entities() -> Vec<crate::Entity> {
    let read = read_file(CATALOG).expect("readable");
    assert_eq!(read.problems, []);
    read.entities
}

fn refs(filter: &Filter) -> Vec<String> {
    list(&entities(), filter)
        .into_iter()
        .map(|summary| summary.reference)
        .collect()
}

#[test]
fn the_list_orders_by_kind_then_title() {
    assert_eq!(
        refs(&Filter::default()),
        [
            "system:default/suche",
            "component:default/opac",
            "api:default/such-api",
            "group:default/team-katalog"
        ]
    );
}

/// A filter with only `field` set to `value`.
fn only(field: &str, value: &str) -> Filter {
    let mut filter = Filter::default();
    let slot = match field {
        "kind" => &mut filter.kind,
        "owner" => &mut filter.owner,
        "part_of" => &mut filter.part_of,
        "lifecycle" => &mut filter.lifecycle,
        "type" => &mut filter.entity_type,
        _ => &mut filter.text,
    };
    *slot = Some(value.to_owned());
    filter
}

#[test]
fn the_list_filters_by_every_field_case_ignored() {
    let (opac, api) = ("component:default/opac", "api:default/such-api");
    let cases: [(&str, &str, &[&str]); 8] = [
        ("kind", "API", &[api]),
        ("owner", "group:default/team-suche", &[api]),
        ("part_of", "system:default/suche", &[opac, api]),
        ("lifecycle", "experimental", &[api]),
        ("type", "website", &[opac]),
        ("text", "recherche OBERFL", &[opac]),
        ("text", "java", &[opac]),
        ("text", "java gibtsnicht", &[]),
    ];
    for (field, value, expected) in cases {
        assert_eq!(refs(&only(field, value)), expected, "{field} = {value}");
    }
}

#[test]
fn a_summary_takes_title_owner_and_system() {
    let all = entities();
    let opac = summary(&all[1]);
    assert_eq!(opac.title, "OPAC");
    assert_eq!(opac.kind_label, "Component");
    assert_eq!(opac.owner.as_deref(), Some("group:default/team-katalog"));
    assert_eq!(opac.part_of.as_deref(), Some("system:default/suche"));
    assert_eq!(opac.tags, ["java", "web"]);
    let api = summary(&all[2]);
    assert_eq!(api.title, "such-api", "no title: the name");
    assert_eq!(api.kind_label, "API");
    assert_eq!(summary(&all[0]).part_of.as_deref(), Some("domain:default/recherche"));
    assert_eq!(summary(&all[3]).kind_label, "Group");
}

#[test]
fn facets_offer_every_value_once() {
    let facets = facets(&entities());
    assert_eq!(facets.kinds, ["api", "component", "group", "system"]);
    assert_eq!(
        facets.owners,
        ["group:default/team-katalog", "group:default/team-suche"]
    );
    assert_eq!(facets.part_of, ["domain:default/recherche", "system:default/suche"]);
    assert_eq!(facets.lifecycles, ["experimental", "production"]);
    assert_eq!(facets.entity_types, ["openapi", "team", "website"]);
}

#[test]
fn the_detail_lists_relations_from_both_ends_and_marks_missing_targets() {
    let all = entities();
    let opac = detail(&all[1], &all);
    let relations: Vec<(Relation, &str, Option<&str>)> = opac
        .relations
        .iter()
        .map(|view| (view.relation, view.target.as_str(), view.title.as_deref()))
        .collect();
    assert_eq!(
        relations,
        [
            (Relation::OwnedBy, "group:default/team-katalog", Some("team-katalog")),
            (Relation::PartOf, "system:default/suche", Some("Katalogsuche")),
            (Relation::DependsOn, "resource:default/index", None),
            (Relation::ConsumesApi, "api:default/such-api", Some("such-api")),
        ]
    );
    let system = detail(&all[0], &all);
    assert!(
        system
            .relations
            .iter()
            .any(|view| view.relation == Relation::HasPart && view.target == "component:default/opac")
    );
}

#[test]
fn only_web_links_become_links_and_unknown_fields_are_named() {
    let all = entities();
    let opac = detail(&all[1], &all);
    assert_eq!(opac.links.len(), 1);
    assert_eq!(opac.links[0].url, "https://opac.example.org");
    assert_eq!(opac.other_links, ["javascript:alert(1)"]);
    assert_eq!(
        opac.annotations,
        [("backstage.io/techdocs-ref".to_owned(), "dir:.".to_owned())]
    );
    assert_eq!(opac.not_shown, ["metadata.x-own", "spec.x-spec"]);
    assert!(
        opac.yaml
            .starts_with("apiVersion: backstage.io/v1alpha1\nkind: Component\n")
    );
    assert!(opac.yaml.contains("x-own: behalten"));
}

#[test]
fn the_order_does_not_depend_on_the_order_read() {
    let mut all = entities();
    all.reverse();
    let refs: Vec<String> = list(&all, &Filter::default())
        .into_iter()
        .map(|summary| summary.reference)
        .collect();
    assert_eq!(
        refs,
        [
            "system:default/suche",
            "component:default/opac",
            "api:default/such-api",
            "group:default/team-katalog"
        ]
    );
    // Same kind: by title, case ignored, then by reference.
    let text = "apiVersion: backstage.io/v1alpha1\nkind: Resource\nmetadata: {name: b, title: beta}\nspec: {type: db, owner: t}\n\
                ---\napiVersion: backstage.io/v1alpha1\nkind: Resource\nmetadata: {name: a, title: Beta}\nspec: {type: db, owner: t}\n\
                ---\napiVersion: backstage.io/v1alpha1\nkind: Resource\nmetadata: {name: c, title: Alpha}\nspec: {type: db, owner: t}\n";
    let resources = read_file(text).expect("readable").entities;
    let names: Vec<String> = list(&resources, &Filter::default())
        .into_iter()
        .map(|summary| summary.name)
        .collect();
    assert_eq!(names, ["c", "a", "b"]);
}

#[test]
fn a_subcomponent_names_its_system_not_its_parent() {
    let text = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata: {name: teil}\n\
                spec: {type: library, lifecycle: production, owner: t, subcomponentOf: ganzes, system: suche}\n";
    let entity = &read_file(text).expect("readable").entities[0];
    assert_eq!(summary(entity).part_of.as_deref(), Some("system:default/suche"));
}

#[test]
fn the_file_and_its_editor_are_linked_only_as_web_urls() {
    let entity = |annotations: &str| {
        let text = format!(
            "apiVersion: backstage.io/v1alpha1\nkind: Group\nmetadata:\n  name: web\n  annotations:\n{annotations}\
             spec:\n  type: team\n  children: []\n"
        );
        read_file(&text).unwrap().entities.remove(0)
    };
    let read = entity(
        "    backstage.io/view-url: https://git.example.test/p/-/blob/HEAD/catalog-info.yaml\n    \
         backstage.io/edit-url: https://git.example.test/p/-/edit/HEAD/catalog-info.yaml\n",
    );
    let shown = detail(&read, std::slice::from_ref(&read));
    assert_eq!(
        shown.file_url.as_deref(),
        Some("https://git.example.test/p/-/blob/HEAD/catalog-info.yaml")
    );
    assert_eq!(
        shown.edit_url.as_deref(),
        Some("https://git.example.test/p/-/edit/HEAD/catalog-info.yaml")
    );
    let forged = entity("    backstage.io/view-url: javascript:alert(1)\n    backstage.io/edit-url: ''\n");
    let shown = detail(&forged, std::slice::from_ref(&forged));
    assert_eq!((shown.file_url, shown.edit_url), (None, None));
    let none = read_file(CATALOG).unwrap().entities.remove(0);
    assert_eq!(detail(&none, std::slice::from_ref(&none)).file_url, None);
}
