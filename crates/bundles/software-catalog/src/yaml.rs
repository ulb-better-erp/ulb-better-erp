//! YAML in and out, with limits (#336).
//!
//! [`load`] reads a `catalog-info.yaml` (one or more documents) into JSON
//! values. It builds the tree itself from the parser's events, so every
//! node is counted, aliases included: a "billion laughs" file stops at
//! [`MAX_NODES`] instead of filling the memory. Plain scalars resolve as
//! in YAML 1.2's core schema (what Backstage's js-yaml does): `true`,
//! `null`, numbers; `yes` and `no` stay text.
//!
//! [`dump`] writes JSON values back as YAML in block style. Keys keep the
//! order of the map they come from (the caller orders them, see
//! `crate::entity::canonical`); a string is written plain only when it
//! reads back as the same string, else as a literal block or quoted.

use std::collections::HashMap;
use std::fmt::Write as _;

use serde_json::{Map, Number, Value};
use thiserror::Error;
use yaml_rust2::Yaml;
use yaml_rust2::parser::{Event, MarkedEventReceiver, Parser};
use yaml_rust2::scanner::{Marker, TScalarStyle};

/// Largest file read, in bytes.
pub const MAX_BYTES: usize = 256 * 1024;
/// Most nodes of a file, every alias counted with the nodes it stands for.
pub const MAX_NODES: usize = 20_000;
/// Deepest nesting of maps and lists.
pub const MAX_DEPTH: usize = 32;
/// Most documents in one file.
pub const MAX_DOCUMENTS: usize = 200;

/// Why a file could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum YamlError {
    #[error("the file is larger than {MAX_BYTES} bytes")]
    TooLarge,
    #[error("the file holds more than {MAX_NODES} values (aliases counted)")]
    TooManyNodes,
    #[error("the file nests deeper than {MAX_DEPTH} levels")]
    TooDeep,
    #[error("the file holds more than {MAX_DOCUMENTS} documents")]
    TooManyDocuments,
    #[error("line {line}, column {column}: {message}")]
    Syntax {
        line: usize,
        column: usize,
        message: String,
    },
}

/// The documents of `text`, empty documents left out.
///
/// # Errors
///
/// [`YamlError`] for a file over a limit or one that is no YAML.
pub fn load(text: &str) -> Result<Vec<Value>, YamlError> {
    if text.len() > MAX_BYTES {
        return Err(YamlError::TooLarge);
    }
    let mut builder = Builder::default();
    let mut parser = Parser::new_from_str(text);
    let parsed = parser.load(&mut builder, true);
    if let Some(error) = builder.error {
        return Err(error);
    }
    parsed.map_err(|error| YamlError::Syntax {
        line: error.marker().line(),
        column: error.marker().col() + 1,
        message: error.info().to_owned(),
    })?;
    Ok(builder.documents)
}

/// One open map or list while the tree is built: its content, its anchor
/// and the nodes inside it so far.
#[derive(Debug)]
struct Open {
    content: Content,
    anchor: usize,
    size: usize,
}

#[derive(Debug)]
enum Content {
    List(Vec<Value>),
    /// The map and the key read before its value.
    Map(Map<String, Value>, Option<String>),
}

#[derive(Debug, Default)]
struct Builder {
    stack: Vec<Open>,
    documents: Vec<Value>,
    anchors: HashMap<usize, (Value, usize)>,
    nodes: usize,
    error: Option<YamlError>,
}

impl Builder {
    fn fail(&mut self, error: YamlError) {
        if self.error.is_none() {
            self.error = Some(error);
        }
    }

    /// Counts `count` more nodes; `false` once over the limit.
    fn count(&mut self, count: usize) -> bool {
        self.nodes = self.nodes.saturating_add(count);
        if self.nodes > MAX_NODES {
            self.fail(YamlError::TooManyNodes);
            return false;
        }
        true
    }

    /// Puts a finished `value` (of `size` nodes) into its parent.
    fn insert(&mut self, value: Value, size: usize, anchor: usize) {
        if anchor != 0 {
            self.anchors.insert(anchor, (value.clone(), size));
        }
        let Some(open) = self.stack.last_mut() else {
            if value.is_null() {
                // An empty document.
            } else if self.documents.len() >= MAX_DOCUMENTS {
                self.fail(YamlError::TooManyDocuments);
            } else {
                self.documents.push(value);
            }
            return;
        };
        open.size += size;
        match &mut open.content {
            Content::List(items) => items.push(value),
            Content::Map(map, key) => match key.take() {
                None => *key = Some(key_text(&value)),
                Some(name) => {
                    map.insert(name, value);
                }
            },
        }
    }

    fn open(&mut self, open: Open) {
        if self.stack.len() >= MAX_DEPTH {
            self.fail(YamlError::TooDeep);
        }
        self.stack.push(open);
    }
}

impl MarkedEventReceiver for Builder {
    fn on_event(&mut self, event: Event, _mark: Marker) {
        if self.error.is_some() {
            return;
        }
        match event {
            Event::Scalar(text, style, anchor, _) => {
                if self.count(1) {
                    let value = scalar(text, style);
                    self.insert(value, 1, anchor);
                }
            }
            Event::Alias(id) => match self.anchors.get(&id).cloned() {
                Some((value, size)) if self.count(size) => self.insert(value, size, 0),
                Some(_) => {}
                None => self.insert(Value::Null, 1, 0),
            },
            Event::SequenceStart(anchor, _) => {
                if self.count(1) {
                    self.open(Open {
                        content: Content::List(Vec::new()),
                        anchor,
                        size: 1,
                    });
                }
            }
            Event::MappingStart(anchor, _) => {
                if self.count(1) {
                    self.open(Open {
                        content: Content::Map(Map::new(), None),
                        anchor,
                        size: 1,
                    });
                }
            }
            Event::SequenceEnd | Event::MappingEnd => self.close(),
            _ => {}
        }
    }
}

impl Builder {
    fn close(&mut self) {
        let Some(open) = self.stack.pop() else { return };
        let value = match open.content {
            Content::List(items) => Value::Array(items),
            Content::Map(map, _) => Value::Object(map),
        };
        self.insert(value, open.size, open.anchor);
    }
}

/// A map key as text: YAML allows any value, JSON only strings.
fn key_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// A scalar as YAML 1.2's core schema reads it; quoted and block scalars
/// are always text.
fn scalar(text: String, style: TScalarStyle) -> Value {
    if style != TScalarStyle::Plain {
        return Value::String(text);
    }
    match Yaml::from_str(&text) {
        Yaml::Null => Value::Null,
        Yaml::Boolean(flag) => Value::Bool(flag),
        Yaml::Integer(number) => Value::Number(number.into()),
        Yaml::Real(real) => real
            .parse::<f64>()
            .ok()
            .and_then(Number::from_f64)
            .map_or(Value::String(text), Value::Number),
        _ => Value::String(text),
    }
}

/// `values` as one YAML file, documents separated by `---`.
#[must_use]
pub fn dump(values: &[Value]) -> String {
    let mut out = String::new();
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push_str("---\n");
        }
        if is_filled(value) {
            write_block(&mut out, value, 0);
        } else {
            write_inline(&mut out, value, 0);
        }
    }
    out
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

/// Whether `value` is a map or list with something in it: only those are
/// written as blocks; an empty one is `{}` or `[]` on its line.
fn is_filled(value: &Value) -> bool {
    match value {
        Value::Object(map) => !map.is_empty(),
        Value::Array(items) => !items.is_empty(),
        _ => false,
    }
}

/// A filled map or list ([`is_filled`]) in block style at `level`.
fn write_block(out: &mut String, value: &Value, level: usize) {
    match value {
        Value::Object(map) => {
            for (key, item) in map {
                indent(out, level);
                out.push_str(&plain_or_quoted(key));
                out.push(':');
                write_after_key(out, item, level);
            }
        }
        Value::Array(items) => {
            for item in items {
                write_list_item(out, item, level);
            }
        }
        // Callers write scalars and empty maps and lists inline.
        _ => {}
    }
}

/// One `- item` of a list at `level`.
fn write_list_item(out: &mut String, item: &Value, level: usize) {
    indent(out, level);
    out.push('-');
    match item {
        Value::Object(map) if !map.is_empty() => {
            // The first key goes on the dash's line.
            for (index, (key, inner)) in map.iter().enumerate() {
                if index == 0 {
                    out.push(' ');
                } else {
                    indent(out, level + 1);
                }
                out.push_str(&plain_or_quoted(key));
                out.push(':');
                write_after_key(out, inner, level + 1);
            }
        }
        Value::Array(_) if is_filled(item) => {
            out.push('\n');
            write_block(out, item, level + 1);
        }
        _ => {
            out.push(' ');
            write_inline(out, item, level + 1);
        }
    }
}

/// The value after `key:` at `level`.
fn write_after_key(out: &mut String, value: &Value, level: usize) {
    if is_filled(value) {
        out.push('\n');
        write_block(out, value, level + 1);
    } else {
        out.push(' ');
        write_inline(out, value, level + 1);
    }
}

/// A scalar or an empty map or list, ending the line.
fn write_inline(out: &mut String, value: &Value, level: usize) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => {
            let _ = write!(out, "{number}");
        }
        Value::String(text) => match literal_block(text) {
            Some(header) => {
                out.push_str(header);
                out.push('\n');
                for line in text.strip_suffix('\n').unwrap_or(text).split('\n') {
                    if !line.is_empty() {
                        indent(out, level);
                        out.push_str(line);
                    }
                    out.push('\n');
                }
                return;
            }
            None => out.push_str(&plain_or_quoted(text)),
        },
        Value::Array(_) => out.push_str("[]"),
        Value::Object(_) => out.push_str("{}"),
    }
    out.push('\n');
}

/// The header of a literal block for `text`, if one carries it exactly:
/// several lines, no tab or control character, no line that starts or
/// ends with a space, at most one newline at the end.
fn literal_block(text: &str) -> Option<&'static str> {
    let body = text.strip_suffix('\n').unwrap_or(text);
    if !body.contains('\n') || body.ends_with('\n') {
        return None;
    }
    let clean = body
        .split('\n')
        .all(|line| !line.starts_with(' ') && !line.ends_with(' ') && !line.chars().any(char::is_control));
    let first_line_text = body.split('\n').next().is_some_and(|line| !line.is_empty());
    if !clean || !first_line_text {
        return None;
    }
    Some(if text.ends_with('\n') { "|" } else { "|-" })
}

/// `text` plain when it reads back as the same text, else double-quoted
/// (a JSON string is a valid YAML double-quoted scalar).
fn plain_or_quoted(text: &str) -> String {
    if is_plain_safe(text) {
        text.to_owned()
    } else {
        serde_json::to_string(text).unwrap_or_default()
    }
}

fn is_plain_safe(text: &str) -> bool {
    let Some(first) = text.chars().next() else { return false };
    let allowed = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ' ' | '(' | ')' | ',' | '+');
    first.is_alphanumeric()
        && text.chars().all(allowed)
        && !text.ends_with(' ')
        && !text.contains(" #")
        && matches!(Yaml::from_str(text), Yaml::String(_))
}

#[cfg(test)]
#[path = "yaml_tests.rs"]
mod tests;
