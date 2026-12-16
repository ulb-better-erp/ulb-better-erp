//! Writes a spec in the one canonical form: the line breaking of a
//! Black-style formatter (`ruff format`, 88 columns), double quotes unless
//! single ones need fewer escapes, two blank lines around every node. An
//! IDE's formatter and the node editor therefore agree (PIPE-07).

use super::{Kind, MODULE, Node, Spec};

/// The line length of Black and `ruff format`.
const WIDTH: usize = 88;

/// The canonical file of `spec`. `spec` is expected to be valid
/// ([`super::validate`]); an invalid one may not read back the same.
#[must_use]
pub fn write(spec: &Spec) -> String {
    let mut out = Vec::new();
    docstring(&mut out, &spec.doc, "");
    out.push(String::new());
    out.push(format!("from {MODULE} import {}", imports(spec).join(", ")));
    out.push(String::new());
    let header = vec![
        keyword("key", &quote(&spec.key)),
        keyword("title", &quote(&spec.title)),
        keyword(
            "schedule",
            &spec.schedule.as_deref().map_or_else(|| "None".to_owned(), quote),
        ),
    ];
    out.extend(render(
        &Item::Bracket {
            kind: Brackets::Call,
            open: "pipeline(".to_owned(),
            items: header,
            close: ")".to_owned(),
        },
        0,
        "",
    ));
    for node in &spec.nodes {
        out.push(String::new());
        out.push(String::new());
        node_lines(&mut out, node);
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

/// `pipeline` and the decorators the nodes use, sorted.
fn imports(spec: &Spec) -> Vec<&'static str> {
    let mut names = vec!["pipeline"];
    for node in &spec.nodes {
        let name = node.kind.decorator();
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.sort_unstable();
    names
}

fn node_lines(out: &mut Vec<String>, node: &Node) {
    let arguments = match &node.kind {
        Kind::Source { api, services } => vec![
            keyword("api", &quote(api)),
            Item::Bracket {
                kind: Brackets::List,
                open: "services=[".to_owned(),
                items: services.iter().map(|service| Item::Atom(quote(service))).collect(),
                close: "]".to_owned(),
            },
        ],
        Kind::Sql { layer, .. } | Kind::Python { layer, .. } => vec![keyword("layer", &quote(layer.name()))],
    };
    let decorator = Item::Bracket {
        kind: Brackets::Call,
        open: format!("@{}(", node.kind.decorator()),
        items: arguments,
        close: ")".to_owned(),
    };
    out.extend(render(&decorator, 0, ""));
    let parameters = node.inputs.iter().map(|input| Item::Atom(input.clone())).collect();
    let signature = Item::Bracket {
        kind: Brackets::Def,
        open: format!("def {}(", node.name),
        items: parameters,
        close: ")".to_owned(),
    };
    let empty = node.doc.is_empty() && matches!(node.kind, Kind::Source { .. });
    out.extend(render(&signature, 0, if empty { ": ..." } else { ":" }));
    if !node.doc.is_empty() {
        docstring(out, &node.doc, "    ");
    }
    match &node.kind {
        Kind::Source { .. } => {}
        Kind::Sql { sql, .. } => {
            out.push("    return \"\"\"".to_owned());
            out.extend(indented(sql, "        "));
            out.push("        \"\"\"".to_owned());
        }
        Kind::Python { code, .. } => out.extend(indented(code, "    ")),
    }
}

/// The lines of `text` with `indent` before every non-empty one.
fn indented<'a>(text: &'a str, indent: &'a str) -> impl Iterator<Item = String> + 'a {
    text.split('\n').map(move |line| {
        if line.is_empty() {
            String::new()
        } else {
            format!("{indent}{line}")
        }
    })
}

fn docstring(out: &mut Vec<String>, doc: &str, indent: &str) {
    let mut lines = doc.split('\n');
    let first = lines.next().unwrap_or("");
    if !doc.contains('\n') {
        out.push(format!("{indent}\"\"\"{first}\"\"\""));
        return;
    }
    out.push(format!("{indent}\"\"\"{first}"));
    out.extend(lines.map(|line| {
        if line.is_empty() {
            String::new()
        } else {
            format!("{indent}{line}")
        }
    }));
    out.push(format!("{indent}\"\"\""));
}

/// A string literal as `ruff format` writes it: double quotes, unless
/// single quotes need fewer escapes.
#[must_use]
pub fn quote(text: &str) -> String {
    let doubles = text.matches('"').count();
    let singles = text.matches('\'').count();
    let mark = if doubles > singles { '\'' } else { '"' };
    let mut out = String::from(mark);
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            ch if ch == mark => {
                out.push('\\');
                out.push(ch);
            }
            ch => out.push(ch),
        }
    }
    out.push(mark);
    out
}

/// A piece of a statement: text that is never split, or brackets whose
/// items may go on lines of their own.
enum Item {
    Atom(String),
    Bracket {
        kind: Brackets,
        open: String,
        items: Vec<Self>,
        close: String,
    },
}

/// What a pair of brackets holds; Black splits them differently.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Brackets {
    /// Arguments of a call.
    Call,
    /// Items of a list literal: never kept on one line between the
    /// brackets when there are several (Black's `should_split_line`).
    List,
    /// Parameters of a `def`: a single one gets a trailing comma when it
    /// goes on its own line (Black's `bracket_split_build_line`).
    Def,
}

fn keyword(name: &str, value: &str) -> Item {
    Item::Atom(format!("{name}={value}"))
}

impl Item {
    fn flat(&self) -> String {
        match self {
            Self::Atom(text) => text.clone(),
            Self::Bracket { open, items, close, .. } => {
                format!(
                    "{open}{}{close}",
                    items.iter().map(Self::flat).collect::<Vec<_>>().join(", ")
                )
            }
        }
    }
}

/// The lines of `item` at `indent` spaces followed by `trailing`: on one
/// line if it fits; else the items on one line between the brackets if
/// that fits; else one item per line with a trailing comma, each split
/// the same way (Black's right-hand split, then its delimiter split).
fn render(item: &Item, indent: usize, trailing: &str) -> Vec<String> {
    let pad = " ".repeat(indent);
    let flat = item.flat();
    let Item::Bracket {
        kind,
        open,
        items,
        close,
    } = item
    else {
        return vec![format!("{pad}{flat}{trailing}")];
    };
    if indent + width(&flat) + width(trailing) <= WIDTH {
        return vec![format!("{pad}{flat}{trailing}")];
    }
    let inner = " ".repeat(indent + 4);
    let mut body = items.iter().map(Item::flat).collect::<Vec<_>>().join(", ");
    if *kind == Brackets::Def && items.len() == 1 {
        body.push(',');
    }
    // A single item cannot be split further: Black keeps it between the
    // brackets even when that line is too long (found by edge_tests).
    let single = matches!(items.as_slice(), [Item::Atom(_)]);
    let hug = *kind != Brackets::List || items.len() == 1;
    if single || (hug && indent + 4 + width(&body) <= WIDTH) {
        return vec![
            format!("{pad}{open}"),
            format!("{inner}{body}"),
            format!("{pad}{close}{trailing}"),
        ];
    }
    let mut lines = vec![format!("{pad}{open}")];
    for part in items {
        lines.extend(render(part, indent + 4, ","));
    }
    lines.push(format!("{pad}{close}{trailing}"));
    lines
}

fn width(text: &str) -> usize {
    text.chars().count()
}
