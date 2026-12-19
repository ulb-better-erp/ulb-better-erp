//! The changes between two versions of a pipeline (#421, PIPE-10): what a
//! reviewer reads before a deploy or a restore. Nodes are matched by name;
//! the header comes first, then the removed nodes in the old order, then
//! the nodes of the new version in file order, one change per field.

use serde::Serialize;

use super::{Kind, Node, Spec};

/// What happened to a node or a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Added,
    Removed,
    Changed,
}

/// One change: of the header (`node` is `None`) or of one node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    /// The node's name; `None` for the pipeline's header.
    pub node: Option<String>,
    pub what: What,
    /// `title`, `schedule`, `doc` of the header; `node` for an added or
    /// removed node; else `doc`, `inputs`, `kind`, `layer`, `api`,
    /// `services`, `sql` or `code`.
    pub field: String,
    /// The old value; `None` when the field is missing on that side.
    pub from: Option<String>,
    /// The new value; `None` when the field is missing on that side.
    pub to: Option<String>,
}

/// The fields of a node in the order a diff lists them.
const FIELDS: [&str; 8] = ["doc", "inputs", "kind", "layer", "api", "services", "sql", "code"];

/// Every change from `from` to `to`; empty when nothing a reader sees
/// differs.
#[must_use]
pub fn diff(from: &Spec, to: &Spec) -> Vec<Change> {
    let mut changes = Vec::new();
    let header = [
        ("title", Some(from.title.clone()), Some(to.title.clone())),
        ("schedule", from.schedule.clone(), to.schedule.clone()),
        ("doc", Some(from.doc.clone()), Some(to.doc.clone())),
    ];
    for (field, old, new) in header {
        push(&mut changes, None, field, old, new);
    }
    let named = |spec: &Spec, name: &str| spec.nodes.iter().find(|node| node.name == name).cloned();
    for node in from.nodes.iter().filter(|node| named(to, &node.name).is_none()) {
        changes.push(whole(node, What::Removed));
    }
    for node in &to.nodes {
        match named(from, &node.name) {
            None => changes.push(whole(node, What::Added)),
            Some(old) => {
                for field in FIELDS {
                    push(
                        &mut changes,
                        Some(&node.name),
                        field,
                        value(&old, field),
                        value(node, field),
                    );
                }
            }
        }
    }
    changes
}

/// Adds a change of `field` when `old` and `new` differ.
fn push(changes: &mut Vec<Change>, node: Option<&str>, field: &str, old: Option<String>, new: Option<String>) {
    if old != new {
        changes.push(Change {
            node: node.map(str::to_owned),
            what: What::Changed,
            field: field.to_owned(),
            from: old,
            to: new,
        });
    }
}

/// A node added or removed as a whole, named by its decorator.
fn whole(node: &Node, what: What) -> Change {
    let decorator = Some(node.kind.decorator().to_owned());
    let (from, to) = if what == What::Added {
        (None, decorator)
    } else {
        (decorator, None)
    };
    Change {
        node: Some(node.name.clone()),
        what,
        field: "node".to_owned(),
        from,
        to,
    }
}

/// The value of `field` of `node` as text; `None` when its kind has none.
fn value(node: &Node, field: &str) -> Option<String> {
    match (field, &node.kind) {
        ("doc", _) => Some(node.doc.clone()),
        ("inputs", _) => Some(node.inputs.join(", ")),
        ("kind", kind) => Some(kind.decorator().to_owned()),
        ("layer", kind) => Some(kind.layer().name().to_owned()),
        ("api", Kind::Source { api, .. }) => Some(api.clone()),
        ("services", Kind::Source { services, .. }) => Some(services.join(", ")),
        ("sql", Kind::Sql { sql, .. }) => Some(sql.clone()),
        ("code", Kind::Python { code, .. }) => Some(code.clone()),
        _ => None,
    }
}
