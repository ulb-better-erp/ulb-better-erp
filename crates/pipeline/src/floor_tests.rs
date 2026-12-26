//! #604 (P15): the class of a source node comes from the command its path
//! names as well as from the services it declares. `classes_with` takes the
//! floor of each source; declared services only raise it, and `classes`
//! is the same without floors.

use super::{Node, Spec, classes, classes_with, gold_tables, gold_tables_with};
use ulb_core::InformationClass::{self, V1, V2, V3};

const FILE: &str = "\"\"\"Floors.\"\"\"\n\nfrom ulb_pipelines import pipeline, source, sql\n\n\
pipeline(key=\"floors\", title=\"Floors\")\n\n\n\
@source(api=\"/api/rows\", services=[\"component:default/open\"])\ndef bronze_rows(): ...\n\n\n\
@sql(layer=\"gold\")\ndef gold_rows(bronze_rows):\n    \"\"\"Rows.\"\"\"\n    return \"\"\"\n        \
SELECT count(*) AS n FROM {bronze_rows}\n        \"\"\"\n";

fn spec() -> Spec {
    crate::parse(FILE).unwrap()
}

fn open_is(class: InformationClass) -> impl Fn(&str) -> Option<InformationClass> {
    move |service: &str| (service == "component:default/open").then_some(class)
}

#[test]
fn without_floors_the_services_alone_decide() {
    let lineages = classes(&[spec()], open_is(V1)).unwrap();
    assert_eq!(lineages["gold_rows"].class, V1);
    assert_eq!(gold_tables(&[spec()], open_is(V1)).unwrap()[0].schema, "gold_v1");
    let lineages = classes_with(&[spec()], open_is(V1), |_: &Node| None).unwrap();
    assert_eq!(lineages["gold_rows"].class, V1);
}

#[test]
fn the_floor_raises_the_source_and_everything_downstream() {
    let lineages = classes_with(&[spec()], open_is(V1), |_: &Node| Some(V2)).unwrap();
    assert_eq!((lineages["bronze_rows"].class, lineages["gold_rows"].class), (V2, V2));
    let tables = gold_tables_with(&[spec()], open_is(V1), |_: &Node| Some(V2)).unwrap();
    assert_eq!(tables[0].schema, "gold_v2");
}

#[test]
fn declared_services_raise_the_floor_never_lower_it() {
    let lineages = classes_with(&[spec()], open_is(V3), |_: &Node| Some(V2)).unwrap();
    assert_eq!(lineages["gold_rows"].class, V3);
    let lineages = classes_with(&[spec()], open_is(V1), |_: &Node| Some(V1)).unwrap();
    assert_eq!(lineages["gold_rows"].class, V1);
}

#[test]
fn only_a_source_node_takes_a_floor() {
    // A floor asked of every node still lands on the source only; the gold
    // node inherits it, it does not take one of its own.
    let lineages = classes_with(&[spec()], open_is(V1), |node: &Node| {
        (node.name == "gold_rows").then_some(V3)
    })
    .unwrap();
    assert_eq!(lineages["gold_rows"].class, V1);
}
