//! Reads a pipeline file statically: line by line, without running or
//! fully parsing Python. Everything outside the format is refused with
//! its line, so writing the spec back never drops anything (PIPE-07,
//! PIPE-08).

use super::lex::{Call, Cursor, Value, tokens};
use super::{FORMAT, Kind, Layer, MAX_BYTES, MODULE, Node, Problem, Spec, validate};

/// The decorators a file may import besides `pipeline`.
const DECORATORS: [&str; 3] = ["python", "source", "sql"];

/// One line of the file with its 1-based number.
type Line<'a> = (usize, &'a str);

/// Reads `text` into a spec and validates it.
///
/// # Errors
///
/// Every problem found: the first one of the structure, or all of the
/// rules of [`validate`], each with its line.
pub fn parse(text: &str) -> Result<Spec, Vec<Problem>> {
    let (spec, lines) = structure(text).map_err(|problem| vec![problem])?;
    let problems: Vec<Problem> = validate::check(&spec)
        .into_iter()
        .map(|(node, reason)| Problem::at(node.map_or(0, |index| lines[index]), reason))
        .collect();
    if problems.is_empty() { Ok(spec) } else { Err(problems) }
}

/// The spec of `text` and the line of each node's decorator.
fn structure(text: &str) -> Result<(Spec, Vec<usize>), Problem> {
    if text.len() > MAX_BYTES {
        return Err(Problem::at(0, format!("the file is larger than {MAX_BYTES} bytes")));
    }
    if text.contains('\r') || text.contains('\t') {
        return Err(Problem::at(
            0,
            "use line feeds and spaces only (no carriage returns or tabs)",
        ));
    }
    let lines: Vec<Line<'_>> = text
        .lines()
        .enumerate()
        .map(|(index, line)| (index + 1, line))
        .collect();
    let mut at = skip_blank(&lines, 0);
    let (doc, next) = docstring(&lines, at, 0)?
        .ok_or_else(|| Problem::at(line_of(&lines, at), "a pipeline starts with its docstring"))?;
    at = skip_blank(&lines, next);
    let imported = import(&lines, at)?;
    at = skip_blank(&lines, at + 1);
    let (header, next, _) = statement(&lines, at)?;
    let mut spec = header_spec(header, doc)?;
    let mut node_lines = Vec::new();
    at = skip_blank(&lines, next);
    while at < lines.len() {
        let (node, next) = node(&lines, at, &imported)?;
        node_lines.push(lines[at].0);
        spec.nodes.push(node);
        at = skip_blank(&lines, next);
    }
    Ok((spec, node_lines))
}

fn line_of(lines: &[Line<'_>], at: usize) -> usize {
    lines
        .get(at)
        .map_or_else(|| lines.last().map_or(1, |line| line.0), |line| line.0)
}

fn skip_blank(lines: &[Line<'_>], mut at: usize) -> usize {
    while lines.get(at).is_some_and(|(_, line)| line.trim().is_empty()) {
        at += 1;
    }
    at
}

/// A docstring starting at `lines[at]` whose continuation lines carry
/// `indent` spaces: its text (trimmed) and the index after it; `None`
/// when no docstring starts there.
fn docstring(lines: &[Line<'_>], at: usize, indent: usize) -> Result<Option<(String, usize)>, Problem> {
    let Some(&(number, first)) = lines.get(at) else {
        return Ok(None);
    };
    let Some(rest) = first.get(indent..).and_then(|line| line.strip_prefix("\"\"\"")) else {
        return Ok(None);
    };
    let mut parts = Vec::new();
    let mut end = at;
    let mut current = rest;
    loop {
        if let Some(text) = current.strip_suffix("\"\"\"") {
            parts.push(text);
            break;
        }
        parts.push(current);
        end += 1;
        let Some(&(line, next)) = lines.get(end) else {
            return Err(Problem::at(number, "docstring not closed"));
        };
        current = continuation(next, indent, line)?;
    }
    let doc = parts
        .iter()
        .map(|part| part.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned();
    if doc.contains("\"\"\"") || doc.contains('\\') || doc.starts_with('"') || doc.ends_with('"') {
        return Err(Problem::at(
            number,
            "a docstring may not hold `\"\"\"` or `\\` or start or end with `\"`",
        ));
    }
    Ok(Some((doc, end + 1)))
}

/// A continuation line without its `indent` spaces.
fn continuation(line: &str, indent: usize, number: usize) -> Result<&str, Problem> {
    if line.trim().is_empty() {
        return Ok("");
    }
    line.strip_prefix(&" ".repeat(indent))
        .ok_or_else(|| Problem::at(number, format!("indent this line by {indent} spaces")))
}

/// The names of `from ulb_pipelines import …` on `lines[at]`.
fn import(lines: &[Line<'_>], at: usize) -> Result<Vec<String>, Problem> {
    let number = line_of(lines, at);
    let prefix = format!("from {MODULE} import ");
    let names = lines
        .get(at)
        .and_then(|(_, line)| line.strip_prefix(&prefix))
        .ok_or_else(|| Problem::at(number, format!("expected `{prefix}…` after the docstring")))?;
    let names: Vec<String> = names.split(',').map(|name| name.trim().to_owned()).collect();
    for name in &names {
        if name != "pipeline" && !DECORATORS.contains(&name.as_str()) {
            return Err(Problem::at(number, format!("`{name}` is not a name of {MODULE}")));
        }
    }
    if !names.iter().any(|name| name == "pipeline") {
        return Err(Problem::at(number, "import `pipeline`"));
    }
    Ok(names)
}

/// The tokens of the statement starting at `lines[at]` (until its
/// brackets close) and the index after it.
/// A trailing `: ...` (a body on the `def` line, as `ruff format` writes
/// an empty one) is read as `:`, and reported by the flag.
fn statement(lines: &[Line<'_>], at: usize) -> Result<(Cursor, usize, bool), Problem> {
    let number = line_of(lines, at);
    let mut text = String::new();
    let mut end = at;
    loop {
        let Some((_, line)) = lines.get(end) else {
            return Err(Problem::at(number, "brackets not closed"));
        };
        if line.starts_with(' ') && end == at {
            return Err(Problem::at(number, "unexpected indentation"));
        }
        text.push_str(line);
        text.push('\n');
        end += 1;
        if depth(&text) == 0 {
            break;
        }
    }
    let inline = text.ends_with(": ...\n");
    if inline {
        text.truncate(text.len() - ": ...\n".len());
        text.push_str(":\n");
    }
    let last = line_of(lines, end - 1);
    Ok((Cursor::new(tokens(&text, number)?, last), end, inline))
}

/// Open brackets minus closed ones in `text`, outside strings.
fn depth(text: &str) -> i64 {
    let mut depth = 0;
    let mut quote = None;
    let mut escaped = false;
    for ch in text.chars() {
        match (quote, ch) {
            (Some(_), _) if escaped => escaped = false,
            (Some(_), '\\') => escaped = true,
            (Some(open), ch) if ch == open => quote = None,
            (None, '"' | '\'') => quote = Some(ch),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            _ => {}
        }
    }
    depth
}

/// The spec without nodes from the `pipeline(...)` call.
fn header_spec(mut cursor: Cursor, doc: String) -> Result<Spec, Problem> {
    let line = cursor.line();
    let call = cursor.call()?;
    cursor.end()?;
    if call.name != "pipeline" {
        return Err(Problem::at(line, "expected `pipeline(...)` after the import"));
    }
    let mut args = Args::new(call, &["key", "title", "schedule"])?;
    Ok(Spec {
        format: FORMAT.to_owned(),
        key: args.string("key")?,
        title: args.string("title")?,
        schedule: args.optional("schedule")?,
        doc,
        nodes: Vec::new(),
    })
}

/// Keyword arguments of a call, taken one by one.
struct Args {
    line: usize,
    values: Vec<(usize, String, Value)>,
}

impl Args {
    /// The arguments of `call`, refusing names outside `allowed` and
    /// repeated names.
    fn new(call: Call, allowed: &[&str]) -> Result<Self, Problem> {
        let line = call.args.first().map_or(0, |arg| arg.0);
        for (index, (at, key, _)) in call.args.iter().enumerate() {
            if !allowed.contains(&key.as_str()) {
                return Err(Problem::at(*at, format!("`{}` takes no argument `{key}`", call.name)));
            }
            if call.args[..index].iter().any(|(_, other, _)| other == key) {
                return Err(Problem::at(*at, format!("argument `{key}` given twice")));
            }
        }
        Ok(Self {
            line,
            values: call.args,
        })
    }

    fn take(&mut self, key: &str) -> Option<(usize, Value)> {
        let index = self.values.iter().position(|(_, name, _)| name == key)?;
        let (line, _, value) = self.values.remove(index);
        Some((line, value))
    }

    fn string(&mut self, key: &str) -> Result<String, Problem> {
        match self.take(key) {
            Some((_, Value::Str(text))) => Ok(text),
            Some((line, _)) => Err(Problem::at(line, format!("`{key}` is a string"))),
            None => Err(Problem::at(self.line, format!("argument `{key}` is missing"))),
        }
    }

    fn optional(&mut self, key: &str) -> Result<Option<String>, Problem> {
        match self.take(key) {
            Some((_, Value::Str(text))) => Ok(Some(text)),
            Some((_, Value::None)) | None => Ok(None),
            Some((line, Value::List(_))) => Err(Problem::at(line, format!("`{key}` is a string or None"))),
        }
    }

    fn list(&mut self, key: &str) -> Result<Vec<String>, Problem> {
        match self.take(key) {
            Some((_, Value::List(items))) => Ok(items),
            Some((line, _)) => Err(Problem::at(line, format!("`{key}` is a list of strings"))),
            None => Err(Problem::at(self.line, format!("argument `{key}` is missing"))),
        }
    }

    fn layer(&mut self) -> Result<Layer, Problem> {
        let line = self.line;
        let name = self.string("layer")?;
        Layer::named(&name).ok_or_else(|| Problem::at(line, format!("`{name}` is no layer")))
    }
}

/// The node whose decorator is on `lines[at]` and the index after it.
fn node(lines: &[Line<'_>], at: usize, imported: &[String]) -> Result<(Node, usize), Problem> {
    let number = line_of(lines, at);
    if !lines[at].1.starts_with('@') {
        return Err(Problem::at(
            number,
            "expected a decorated node function (`@sql(...)` and `def ...`)",
        ));
    }
    let (mut cursor, next, _) = statement(lines, at)?;
    cursor.punct('@')?;
    let decorator = cursor.call()?;
    cursor.end()?;
    if !DECORATORS.contains(&decorator.name.as_str()) {
        return Err(Problem::at(
            number,
            format!("`@{}` is no decorator of {MODULE}", decorator.name),
        ));
    }
    if !imported.contains(&decorator.name) {
        return Err(Problem::at(number, format!("import `{}`", decorator.name)));
    }
    let (name, inputs, body_at, inline) = signature(lines, next)?;
    let (body, after) = if inline {
        if lines.get(body_at).is_some_and(|(_, line)| line.starts_with(' ')) {
            return Err(Problem::at(
                lines[body_at].0,
                "the body is `...` on the `def` line; nothing may follow it",
            ));
        }
        (Vec::new(), body_at)
    } else {
        body(lines, body_at)?
    };
    let (doc, rest) = match docstring(&body, 0, 0)? {
        Some((doc, index)) => (doc, &body[index..]),
        None => (String::new(), &body[..]),
    };
    let kind = kind(decorator, rest, number)?;
    Ok((
        Node {
            name,
            doc,
            inputs,
            kind,
        },
        after,
    ))
}

/// The name and parameters of the `def` on `lines[at]` and the index of
/// its body.
/// Also whether the body is `...` on the `def` line.
fn signature(lines: &[Line<'_>], at: usize) -> Result<(String, Vec<String>, usize, bool), Problem> {
    let number = line_of(lines, at);
    if !lines.get(at).is_some_and(|(_, line)| line.starts_with("def ")) {
        return Err(Problem::at(number, "expected `def` right after the decorator"));
    }
    let (mut cursor, next, inline) = statement(lines, at)?;
    let keyword = cursor.name()?;
    debug_assert_eq!(keyword, "def");
    let name = cursor.name()?;
    let inputs = cursor.parameters()?;
    cursor.punct(':')?;
    cursor.end()?;
    Ok((name, inputs, next, inline))
}

/// The body lines starting at `lines[at]` without the four spaces of
/// indentation, trailing blank lines dropped, and the index after it.
fn body<'a>(lines: &[Line<'a>], at: usize) -> Result<(Vec<Line<'a>>, usize), Problem> {
    let mut body = Vec::new();
    let mut end = at;
    while let Some(&(number, line)) = lines.get(end) {
        if !line.trim().is_empty() && !line.starts_with(' ') {
            break;
        }
        body.push((number, continuation(line, 4, number)?));
        end += 1;
    }
    while body.last().is_some_and(|(_, line)| line.is_empty()) {
        body.pop();
    }
    if body.is_empty() {
        return Err(Problem::at(line_of(lines, at), "a node function needs a body"));
    }
    Ok((body, end))
}

/// The kind of a node from its decorator and its body after the
/// docstring.
fn kind(decorator: Call, rest: &[Line<'_>], line: usize) -> Result<Kind, Problem> {
    let rest = trim_blank(rest);
    match decorator.name.as_str() {
        "source" => {
            let mut args = Args::new(decorator, &["api", "services"])?;
            if rest.len() > 1
                || rest
                    .first()
                    .is_some_and(|(_, text)| !matches!(text.trim(), "..." | "pass"))
            {
                return Err(Problem::at(rest[0].0, "a source node holds only its docstring"));
            }
            Ok(Kind::Source {
                api: args.string("api")?,
                services: args.list("services")?,
            })
        }
        "sql" => {
            let mut args = Args::new(decorator, &["layer"])?;
            let layer = args.layer()?;
            Ok(Kind::Sql {
                layer,
                sql: sql(rest, line)?,
            })
        }
        _ => {
            let mut args = Args::new(decorator, &["layer"])?;
            let layer = args.layer()?;
            if rest.is_empty() {
                return Err(Problem::at(line, "a python node needs code"));
            }
            let code = rest.iter().map(|(_, text)| *text).collect::<Vec<_>>().join("\n");
            Ok(Kind::Python { layer, code })
        }
    }
}

fn trim_blank<'a, 'b>(lines: &'b [Line<'a>]) -> &'b [Line<'a>] {
    let start = lines
        .iter()
        .position(|(_, line)| !line.trim().is_empty())
        .unwrap_or(lines.len());
    let end = lines
        .iter()
        .rposition(|(_, line)| !line.trim().is_empty())
        .map_or(start, |end| end + 1);
    &lines[start..end]
}

/// The query of `return """…"""`, dedented like Python's
/// `textwrap.dedent(…).strip("\n")`, which the SDK does too.
fn sql(rest: &[Line<'_>], line: usize) -> Result<String, Problem> {
    let refuse = || {
        Problem::at(
            rest.first().map_or(line, |first| first.0),
            "a sql node returns one `\"\"\"` string",
        )
    };
    let (first, others) = rest.split_first().ok_or_else(refuse)?;
    if first.1 != "return \"\"\"" {
        return Err(refuse());
    }
    let mut text = String::new();
    for (_, other) in others {
        text.push('\n');
        text.push_str(other);
    }
    let inner = text.strip_suffix("\"\"\"").ok_or_else(refuse)?;
    if inner.contains("\"\"\"") || inner.contains('\\') {
        return Err(Problem::at(first.0, "the query may not hold `\"\"\"` or `\\`"));
    }
    // The body lines lost four spaces of the function's indentation; the
    // query's own indentation is relative, so dedent removes the rest.
    Ok(dedent(inner).trim_matches('\n').to_owned())
}

/// Python's `textwrap.dedent`: lines of only spaces become empty, then the
/// whitespace every other line starts with is removed.
#[must_use]
pub fn dedent(text: &str) -> String {
    let lines: Vec<&str> = text
        .split('\n')
        .map(|line| if line.trim().is_empty() { "" } else { line })
        .collect();
    let margin = lines
        .iter()
        .filter(|line| !line.is_empty())
        .map(|line| line.len() - line.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|line| line.get(margin..).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}
