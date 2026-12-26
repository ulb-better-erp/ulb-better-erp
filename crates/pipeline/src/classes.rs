//! The data class of every node, computed from the catalog services
//! upstream and never written by hand (PIPE-09, BI-06, P3), and the gold
//! tables with the schema of their class (for the semantic layer, #411).

use std::collections::{BTreeMap, BTreeSet};

use ulb_core::InformationClass;

use super::{Kind, Layer, Node, Problem, Spec};

/// The class of a node and the catalog services it is computed from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lineage {
    /// The highest data class of the services upstream.
    pub class: InformationClass,
    /// The catalog services upstream, sorted.
    pub services: BTreeSet<String>,
}

/// One gold table of a deployed pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldTable {
    /// The pipeline that writes it.
    pub pipeline: String,
    /// The table's name in its schema.
    pub table: String,
    /// `gold_v1`, `gold_v2` or `gold_v3`: the schema of its class.
    pub schema: String,
    /// The class of its data.
    pub class: InformationClass,
    /// The catalog services upstream, sorted.
    pub sources: Vec<String>,
}

/// The lineage of every node of `specs`, which together are the deployed
/// pipelines (inputs from other pipelines resolve among them).
/// `class_of` is the data class of a catalog service.
///
/// # Errors
///
/// A node written twice, an input no pipeline writes, an unknown service,
/// class V4, or a cycle across pipelines.
pub fn classes(
    specs: &[Spec],
    class_of: impl Fn(&str) -> Option<InformationClass>,
) -> Result<BTreeMap<String, Lineage>, Vec<Problem>> {
    classes_with(specs, class_of, |_| None)
}

/// As [`classes`], with `floor_of` the lowest class of a source node's own
/// data whatever its services say (the class its path's answer carries,
/// #604): a source is never below it, nor is anything downstream.
///
/// # Errors
///
/// As [`classes`].
pub fn classes_with(
    specs: &[Spec],
    class_of: impl Fn(&str) -> Option<InformationClass>,
    floor_of: impl Fn(&Node) -> Option<InformationClass>,
) -> Result<BTreeMap<String, Lineage>, Vec<Problem>> {
    let mut nodes: BTreeMap<&str, &Node> = BTreeMap::new();
    let mut problems = Vec::new();
    for spec in specs {
        for node in &spec.nodes {
            if nodes.insert(node.name.as_str(), node).is_some() {
                problems.push(Problem::at(0, format!("`{}` is written by two pipelines", node.name)));
            }
        }
    }
    let mut done: BTreeMap<String, Lineage> = BTreeMap::new();
    let mut pending: Vec<&str> = nodes.keys().copied().collect();
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|name| match lineage(nodes[name], &nodes, &done, &class_of, &floor_of) {
            Step::Done(found) => {
                done.insert((*name).to_owned(), found);
                false
            }
            Step::Wait => true,
            Step::Refuse(reason) => {
                problems.push(Problem::at(0, format!("node `{name}`: {reason}")));
                false
            }
        });
        if pending.len() == before {
            problems.extend(
                pending
                    .iter()
                    .map(|name| Problem::at(0, format!("node `{name}` reads itself through a cycle"))),
            );
            break;
        }
    }
    if problems.is_empty() { Ok(done) } else { Err(problems) }
}

enum Step {
    Done(Lineage),
    Wait,
    Refuse(String),
}

fn lineage(
    node: &Node,
    nodes: &BTreeMap<&str, &Node>,
    done: &BTreeMap<String, Lineage>,
    class_of: &impl Fn(&str) -> Option<InformationClass>,
    floor_of: &impl Fn(&Node) -> Option<InformationClass>,
) -> Step {
    let mut class = None;
    let mut services = BTreeSet::new();
    if let Kind::Source { services: own, .. } = &node.kind {
        class = floor_of(node);
        for service in own {
            let Some(found) = class_of(service) else {
                return Step::Refuse(format!("service `{service}` is not in the catalog"));
            };
            class = class.max(Some(found));
            services.insert(service.clone());
        }
    }
    for input in &node.inputs {
        if !nodes.contains_key(input.as_str()) {
            return Step::Refuse(format!("input `{input}` is written by no pipeline"));
        }
        let Some(upstream) = done.get(input) else {
            return Step::Wait;
        };
        class = class.max(Some(upstream.class));
        services.extend(upstream.services.iter().cloned());
    }
    match class {
        None => Step::Refuse("no catalog service upstream".to_owned()),
        Some(InformationClass::V4) => Step::Refuse("class V4 is never processed".to_owned()),
        Some(class) => Step::Done(Lineage { class, services }),
    }
}

/// The gold tables of `specs` (the deployed pipelines), sorted by schema
/// and table, each in the schema of its computed class.
///
/// # Errors
///
/// As [`classes`].
pub fn gold_tables(
    specs: &[Spec],
    class_of: impl Fn(&str) -> Option<InformationClass>,
) -> Result<Vec<GoldTable>, Vec<Problem>> {
    gold_tables_with(specs, class_of, |_| None)
}

/// As [`gold_tables`], with the source floors of [`classes_with`].
///
/// # Errors
///
/// As [`classes`].
pub fn gold_tables_with(
    specs: &[Spec],
    class_of: impl Fn(&str) -> Option<InformationClass>,
    floor_of: impl Fn(&Node) -> Option<InformationClass>,
) -> Result<Vec<GoldTable>, Vec<Problem>> {
    let lineages = classes_with(specs, class_of, floor_of)?;
    let mut tables: Vec<GoldTable> = specs
        .iter()
        .flat_map(|spec| spec.nodes.iter().map(move |node| (spec, node)))
        .filter(|(_, node)| node.kind.layer() == Layer::Gold)
        .map(|(spec, node)| {
            let lineage = &lineages[&node.name];
            GoldTable {
                pipeline: spec.key.clone(),
                table: node.table().to_owned(),
                schema: schema(lineage.class),
                class: lineage.class,
                sources: lineage.services.iter().cloned().collect(),
            }
        })
        .collect();
    tables.sort_by(|a, b| (&a.schema, &a.table).cmp(&(&b.schema, &b.table)));
    Ok(tables)
}

/// The gold schema of `class`: `gold_v1` for V1 and so on.
#[must_use]
pub fn schema(class: InformationClass) -> String {
    format!("gold_{}", class.label().to_ascii_lowercase())
}

#[cfg(test)]
#[path = "floor_tests.rs"]
mod floor_tests;
