//! The rules of a pipeline beyond its syntax: names, layers, edges, SQL
//! (okf/architecture/bi-pipelines.md, "Decisions"). The same rules hold
//! for a parsed file and for a spec from the node editor, so both doors
//! refuse the same.

use std::collections::{BTreeMap, BTreeSet};

use super::{FORMAT, Kind, Layer, MAX_NODES, Node, Problem, SCHEDULES, Spec};

/// The longest name Postgres keeps for a table.
const MAX_NAME: usize = 63;

/// Schemas of the warehouse that SQL may not name as text (P4): every
/// table a node reads is an input, named `{input}`.
const SCHEMAS: [&str; 4] = ["bronze", "silver", "ducklake", "public"];

/// Checks `spec`.
///
/// # Errors
///
/// Every problem, each naming its node.
pub fn validate(spec: &Spec) -> Result<(), Vec<Problem>> {
    let problems: Vec<Problem> = check(spec)
        .into_iter()
        .map(|(_, reason)| Problem::at(0, reason))
        .collect();
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

/// Every problem of `spec` with the index of its node, if it has one.
pub(super) fn check(spec: &Spec) -> Vec<(Option<usize>, String)> {
    let mut problems: Vec<(Option<usize>, String)> = header(spec).into_iter().map(|reason| (None, reason)).collect();
    let mut seen = BTreeSet::new();
    for (index, node) in spec.nodes.iter().enumerate() {
        if !seen.insert(node.name.as_str()) {
            problems.push((Some(index), format!("node `{}` is defined twice", node.name)));
        }
        problems.extend(
            node_problems(node)
                .into_iter()
                .map(|reason| (Some(index), format!("node `{}`: {reason}", node.name))),
        );
    }
    if let Some(name) = cycle(spec) {
        let index = spec.nodes.iter().position(|node| node.name == name);
        problems.push((index, format!("node `{name}` reads itself through a cycle")));
    }
    problems
}

fn header(spec: &Spec) -> Vec<String> {
    let mut problems = Vec::new();
    if spec.format != FORMAT {
        problems.push(format!("format is `{FORMAT}`"));
    }
    let key = &spec.key;
    if !(3..=41).contains(&key.len()) || !identifier(key) {
        problems.push(format!(
            "key `{key}`: 3 to 41 characters of a-z, 0-9 and _, starting with a letter"
        ));
    }
    if spec.title.trim().is_empty() || spec.title.chars().count() > 120 || spec.title.contains('\n') {
        problems.push("title: one line of 1 to 120 characters".to_owned());
    }
    if let Some(schedule) = &spec.schedule
        && !SCHEDULES.contains(&schedule.as_str())
    {
        problems.push(format!(
            "schedule `{schedule}`: one of {} or None",
            SCHEDULES.join(", ")
        ));
    }
    if spec.doc.is_empty() {
        problems.push("the pipeline needs a docstring".to_owned());
    }
    problems.extend(doc_problems(&spec.doc));
    if spec.nodes.is_empty() || spec.nodes.len() > MAX_NODES {
        problems.push(format!("a pipeline has 1 to {MAX_NODES} nodes"));
    }
    problems
}

/// `a-z` first, then `a-z`, `0-9`, `_`.
fn identifier(name: &str) -> bool {
    name.starts_with(|ch: char| ch.is_ascii_lowercase())
        && name
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

/// What keeps a docstring from being written back unchanged.
fn doc_problems(doc: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if doc.contains("\"\"\"") || doc.contains('\\') || doc.starts_with('"') || doc.ends_with('"') {
        problems.push("a docstring may not hold `\"\"\"` or `\\` or start or end with `\"`".to_owned());
    }
    if doc != doc.trim() || doc.lines().any(|line| line != line.trim_end()) || doc.contains(['\t', '\r']) {
        problems.push("a docstring has no surrounding or trailing spaces and no tabs".to_owned());
    }
    problems
}

fn node_problems(node: &Node) -> Vec<String> {
    let mut problems = doc_problems(&node.doc);
    let layer = node.kind.layer();
    if node.name.len() > MAX_NAME || !identifier(&node.name) || Layer::of_name(&node.name) != Some(layer) {
        problems.push(format!(
            "the name starts with `{}_` and has at most {MAX_NAME} characters of a-z, 0-9 and _",
            layer.name()
        ));
    }
    let mut seen = BTreeSet::new();
    for input in &node.inputs {
        if !seen.insert(input) {
            problems.push(format!("input `{input}` is named twice"));
        }
        if *input == node.name {
            problems.push("a node does not read itself".to_owned());
        }
        match Layer::of_name(input) {
            Some(from) if from <= layer && identifier(input) => {}
            _ => problems.push(format!("input `{input}` is no node of layer {} or below", layer.name())),
        }
    }
    problems.extend(match &node.kind {
        Kind::Source { api, services } => source_problems(node, api, services),
        Kind::Sql { layer, sql } => layer_problems(*layer)
            .into_iter()
            .chain(sql_problems(node, sql))
            .collect(),
        Kind::Python { layer, code } => layer_problems(*layer).into_iter().chain(code_problems(code)).collect(),
    });
    problems
}

fn layer_problems(layer: Layer) -> Option<String> {
    (layer == Layer::Bronze).then(|| "only source nodes write bronze".to_owned())
}

fn source_problems(node: &Node, api: &str, services: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    if !node.inputs.is_empty() {
        problems.push("a source node has no inputs".to_owned());
    }
    let path_ok = api.strip_prefix("/api/").is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || "/_-".contains(ch))
    });
    if !path_ok || api.len() > 120 {
        problems.push(format!(
            "api `{api}`: a path of the platform's REST API, `/api/…` in a-z, 0-9, / _ -"
        ));
    }
    let unique: BTreeSet<&String> = services.iter().collect();
    if services.is_empty() || unique.len() != services.len() {
        problems.push("services: at least one catalog service, each once".to_owned());
    }
    for service in services {
        let ok = service.len() <= 128
            && service.starts_with(|ch: char| ch.is_ascii_lowercase())
            && service
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ":/._-".contains(ch));
        if !ok {
            problems.push(format!(
                "service `{service}`: the catalog reference of a service, such as `component:default/opac`"
            ));
        }
    }
    problems
}

fn sql_problems(node: &Node, sql: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let head = sql.trim_start().get(..6).unwrap_or("").to_ascii_lowercase();
    if !(head == "select" || head.starts_with("with ") || head == "with\n") {
        problems.push("the query is one `SELECT` (or `WITH … SELECT`)".to_owned());
    }
    if sql.contains(';') || sql.contains("\"\"\"") || sql.contains(['\\', '\t', '\r']) {
        problems.push("the query holds no `;`, `\"\"\"`, `\\` or tabs".to_owned());
    }
    let dedented = sql.lines().any(|line| !line.is_empty() && !line.starts_with(' '));
    let blank_kept = sql.lines().any(|line| !line.is_empty() && line.trim().is_empty());
    if !dedented || blank_kept || sql != sql.trim_matches('\n') {
        problems.push("the query is dedented, without blank lines around it or lines of only spaces".to_owned());
    }
    let used = placeholders(sql);
    let inputs: BTreeSet<&str> = node.inputs.iter().map(String::as_str).collect();
    for name in used.difference(&inputs) {
        problems.push(format!("`{{{name}}}` is no input; add the parameter `{name}`"));
    }
    for name in inputs.difference(&used) {
        problems.push(format!("input `{name}` is not used; name it as `{{{name}}}`"));
    }
    if let Some(schema) = schema_named(sql) {
        problems.push(format!(
            "the query names schema `{schema}`; read tables only through inputs `{{input}}`"
        ));
    }
    problems
}

/// The names written as `{name}` in `sql`.
fn placeholders(sql: &str) -> BTreeSet<&str> {
    sql.split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}').map(|(name, _)| name))
        .filter(|name| !name.is_empty() && identifier(name))
        .collect()
}

/// A warehouse schema named before a dot, outside placeholders.
fn schema_named(sql: &str) -> Option<String> {
    let lower = sql.to_ascii_lowercase();
    let chars: Vec<char> = lower.chars().collect();
    let mut at = 0;
    while at < chars.len() {
        if !(chars[at].is_ascii_alphanumeric() || chars[at] == '_') {
            at += 1;
            continue;
        }
        let start = at;
        while at < chars.len() && (chars[at].is_ascii_alphanumeric() || chars[at] == '_') {
            at += 1;
        }
        let word: String = chars[start..at].iter().collect();
        let mut next = at;
        while next < chars.len() && chars[next] == ' ' {
            next += 1;
        }
        let gold = word
            .strip_prefix("gold_v")
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()));
        let before_brace = start > 0 && chars[start - 1] == '{';
        if (SCHEMAS.contains(&word.as_str()) || gold) && !before_brace && chars.get(next) == Some(&'.') {
            return Some(word);
        }
    }
    None
}

fn code_problems(code: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if code.trim().is_empty() {
        problems.push("a python node needs code".to_owned());
    }
    if code.contains(['\t', '\r']) || code != code.trim_matches('\n') || code.trim_start().starts_with("\"\"\"") {
        problems.push("the code has no tabs, no blank lines around it and does not start with a string".to_owned());
    }
    if code.lines().any(|line| !line.is_empty() && line.trim().is_empty()) {
        problems.push("the code has no lines of only spaces".to_owned());
    }
    problems
}

/// A node on a cycle of the file's own edges, if there is one.
fn cycle(spec: &Spec) -> Option<String> {
    let local: BTreeMap<&str, &Node> = spec.nodes.iter().map(|node| (node.name.as_str(), node)).collect();
    let mut remaining: BTreeMap<&str, usize> = local
        .iter()
        .map(|(name, node)| {
            (
                *name,
                node.inputs
                    .iter()
                    .filter(|input| local.contains_key(input.as_str()))
                    .count(),
            )
        })
        .collect();
    let mut ready: Vec<&str> = remaining
        .iter()
        .filter(|(_, count)| **count == 0)
        .map(|(name, _)| *name)
        .collect();
    while let Some(done) = ready.pop() {
        remaining.remove(done);
        for (name, count) in &mut remaining {
            if local[name].inputs.iter().any(|input| input == done) {
                *count -= 1;
                if *count == 0 {
                    ready.push(name);
                }
            }
        }
    }
    remaining.keys().next().map(|name| (*name).to_owned())
}
