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
    if spec.title.trim().is_empty() || spec.title.chars().count() > 120 || !spec.title.chars().all(narrow) {
        problems.push(
            "title: one line of 1 to 120 characters of Latin, Greek or Cyrillic script and punctuation".to_owned(),
        );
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
    if doc != doc.trim() || doc.lines().any(|line| line != line.trim_end()) || !plain(doc) {
        problems
            .push("a docstring has no surrounding or trailing spaces, no tabs and no control characters".to_owned());
    }
    // Black and ruff, like Python's `inspect.cleandoc`, remove the
    // indentation all lines after the first share: keep none (#420 review).
    let rest: Vec<&str> = doc.lines().skip(1).filter(|line| !line.is_empty()).collect();
    if !rest.is_empty() && rest.iter().all(|line| line.starts_with(' ')) {
        problems.push("the lines after a docstring's first line do not all start with spaces".to_owned());
    }
    problems
}

/// No control character except the line feed, and no Unicode line or
/// paragraph separator: each would change lines between the platform,
/// Python and the formatter.
fn plain(text: &str) -> bool {
    !text
        .chars()
        .any(|ch| (ch.is_control() && ch != '\n') || ch == '\u{2028}' || ch == '\u{2029}')
}

/// A character `ruff format` counts as one column, so the writer's line
/// breaking agrees with it: Latin, Greek and Cyrillic letters without
/// combining marks, general punctuation, currency signs (#420 review:
/// wide East Asian characters and emoji count two columns there).
fn narrow(ch: char) -> bool {
    matches!(ch,
        ' '..='~'
        | '\u{A0}'..='\u{AC}'
        | '\u{AE}'..='\u{2FF}'
        | '\u{370}'..='\u{482}'
        | '\u{48A}'..='\u{52F}'
        | '\u{2010}'..='\u{2027}'
        | '\u{2030}'..='\u{205E}'
        | '\u{20A0}'..='\u{20C0}')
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
    if identifier(&node.name) && !identifier(node.table()) {
        problems.push(format!(
            "the table after `{}_` starts with a-z (Airflow names it by that part)",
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
    let head: String = sql.trim_start().chars().take_while(char::is_ascii_alphabetic).collect();
    if !(head.eq_ignore_ascii_case("select") || head.eq_ignore_ascii_case("with")) {
        problems.push("the query is one `SELECT` (or `WITH … SELECT`)".to_owned());
    }
    if sql.contains(';') || sql.contains("\"\"\"") || sql.contains(['\\', '$']) || !plain(sql) {
        problems.push("the query holds no `;`, `\"\"\"`, `\\`, `$`, tabs or other control characters".to_owned());
    }
    let dedented = sql.lines().any(|line| !line.is_empty() && !line.starts_with(' '));
    let blank_kept = sql.lines().any(|line| !line.is_empty() && line.trim().is_empty());
    if !dedented || blank_kept || sql != sql.trim_matches('\n') {
        problems.push("the query is dedented, without blank lines around it or lines of only spaces".to_owned());
    }
    if template_mark(sql) {
        problems.push(
            "the query holds no `{{`, `{%` or `{#`, also not inside strings and comments: Airflow would render them as a template"
                .to_owned(),
        );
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
    problems.extend(super::calls::forbidden(sql));
    problems
}

/// What opens a Jinja expression, statement or comment.
const TEMPLATE_MARKS: [&str; 3] = ["{{", "{%", "{#"];

/// Whether `sql` opens a template, wherever it stands. The factory's SQL
/// reaches Airflow, which can render `{{ … }}`, `{% … %}` and `{# … #}`
/// as a Jinja template after this check has read the text: a template
/// builds any name or `;` out of pieces, and it does so inside SQL strings
/// and comments too. A single brace, as in `'{}'::jsonb`, opens nothing.
fn template_mark(sql: &str) -> bool {
    TEMPLATE_MARKS.iter().any(|mark| sql.contains(mark))
}

/// The names written as `{name}` in `sql`.
fn placeholders(sql: &str) -> BTreeSet<&str> {
    sql.split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}').map(|(name, _)| name))
        .filter(|name| !name.is_empty() && identifier(name))
        .collect()
}

/// A warehouse schema named before a dot, outside placeholders, strings
/// and comments, also quoted or with spaces, line breaks or comments
/// before the dot (#420 review). A guard against mistakes; functions that
/// take a table's name as a string, such as `query_to_xml`, are off the
/// allowlist of calls (`calls.rs`, #376 review).
fn schema_named(sql: &str) -> Option<String> {
    let chars: Vec<char> = sql.chars().collect();
    let mut at = 0;
    let mut last: Option<String> = None;
    while let Some(&ch) = chars.get(at) {
        let rest = &chars[at..];
        if ch.is_whitespace() {
            at += 1;
        } else if rest.starts_with(&['-', '-']) {
            at += rest.iter().position(|&c| c == '\n').unwrap_or(rest.len());
        } else if rest.starts_with(&['/', '*']) {
            // The closing `*/` starts after the opening `/*`: `/*/` opens only.
            at += rest
                .windows(2)
                .skip(2)
                .position(|pair| pair == ['*', '/'])
                .map_or(rest.len(), |end| end + 4);
        } else if ch == '\'' || ch == '{' {
            let close = if ch == '{' { '}' } else { '\'' };
            at += 1 + rest[1..]
                .iter()
                .position(|&c| c == close)
                .map_or(rest.len() - 1, |end| end + 1);
            last = None;
        } else if ch == '"' {
            let end = rest[1..]
                .iter()
                .position(|&c| c == '"')
                .map_or(rest.len() - 1, |end| end + 1);
            last = Some(rest[1..end.max(1)].iter().collect::<String>().to_lowercase());
            at += end + 1;
        } else if ch.is_alphanumeric() || ch == '_' {
            let len = rest
                .iter()
                .position(|&c| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            last = Some(rest[..len].iter().collect::<String>().to_lowercase());
            at += len;
        } else {
            if ch == '.'
                && let Some(word) = last.take().filter(|word| is_schema(word))
            {
                return Some(word);
            }
            if ch == '&' && last.as_deref() == Some("u") {
                return Some("U&".to_owned());
            }
            last = None;
            at += 1;
        }
    }
    None
}

/// A schema of the warehouse: bronze, silver, `gold_v<n>` and the
/// engine's own.
fn is_schema(word: &str) -> bool {
    SCHEMAS.contains(&word)
        || word
            .strip_prefix("gold_v")
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()))
}

fn code_problems(code: &str) -> Vec<String> {
    let mut problems = Vec::new();
    if code.trim().is_empty() {
        problems.push("a python node needs code".to_owned());
    }
    if !plain(code) || code != code.trim_matches('\n') || code.trim_start().starts_with("\"\"\"") {
        problems.push(
            "the code has no tabs or control characters, no blank lines around it and does not start with a string"
                .to_owned(),
        );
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
