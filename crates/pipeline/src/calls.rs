//! The functions a pipeline's SQL may call (#376 review, P4). The DAG
//! factory runs a node's query as the warehouse's pipeline login, which
//! needs the server's file roles to write the lake's tables. So a query
//! must not reach functions that read or write files, change settings or
//! run other SQL (`pg_read_file`, `lo_export`, `set_config`,
//! `query_to_xml`, `read_csv`, ...). Instead of a list of dangerous
//! functions, which a new extension would outgrow, every name followed
//! by `(` must be on a list of known harmless functions, keywords and
//! type names. A query also names no keyword that writes or changes
//! data, such as `INSERT` or `INTO` inside a `WITH` or a `SELECT`.
//!
//! The text is cut into tokens the way PostgreSQL cuts it (which
//! characters belong to a name, how a quote inside a quoted name is
//! written, which letters fold to lower case), so two spellings stand for
//! one name here exactly when they do there. `tables.rs` then follows the
//! `FROM` clauses over the same tokens (#865).

/// Functions without side effects and without access to files, settings
/// or other queries.
const FUNCTIONS: [&str; 110] = [
    "abs",
    "age",
    "array_agg",
    "array_length",
    "array_to_string",
    "avg",
    "bool_and",
    "bool_or",
    "cardinality",
    "cast",
    "ceil",
    "ceiling",
    "char_length",
    "coalesce",
    "concat",
    "concat_ws",
    "corr",
    "count",
    "cume_dist",
    "date_bin",
    "date_part",
    "date_trunc",
    "dense_rank",
    "every",
    "exp",
    "extract",
    "first_value",
    "floor",
    "format",
    "greatest",
    "grouping",
    "initcap",
    "json_agg",
    "json_array_elements",
    "json_array_elements_text",
    "json_array_length",
    "json_build_array",
    "json_build_object",
    "json_each",
    "json_each_text",
    "json_extract_path",
    "json_extract_path_text",
    "json_object_agg",
    "json_typeof",
    "jsonb_agg",
    "jsonb_array_elements",
    "jsonb_array_elements_text",
    "jsonb_array_length",
    "jsonb_build_array",
    "jsonb_build_object",
    "jsonb_each",
    "jsonb_each_text",
    "jsonb_extract_path",
    "jsonb_extract_path_text",
    "jsonb_object_agg",
    "jsonb_typeof",
    "lag",
    "last_value",
    "lead",
    "least",
    "left",
    "length",
    "ln",
    "log",
    "lower",
    "lpad",
    "make_date",
    "make_interval",
    "make_timestamp",
    "max",
    "md5",
    "min",
    "mod",
    "mode",
    "nth_value",
    "ntile",
    "nullif",
    "percent_rank",
    "percentile_cont",
    "percentile_disc",
    "position",
    "power",
    "rank",
    "regexp_replace",
    "replace",
    "right",
    "round",
    "row_number",
    "rpad",
    "sign",
    "split_part",
    "sqrt",
    "starts_with",
    "stddev",
    "string_agg",
    "string_to_array",
    "strpos",
    "substring",
    "sum",
    "to_char",
    "to_date",
    "to_json",
    "to_jsonb",
    "to_number",
    "to_timestamp",
    "trim",
    "trunc",
    "unnest",
    "upper",
    "variance",
];

/// Keywords a `(` may follow, and type names with a precision.
const KEYWORDS: [&str; 52] = [
    "all",
    "and",
    "any",
    "array",
    "as",
    "between",
    "bigint",
    "by",
    "case",
    "char",
    "character",
    "cube",
    "decimal",
    "distinct",
    "else",
    "except",
    "exists",
    "filter",
    "float",
    "from",
    "group",
    "having",
    "ilike",
    "in",
    "intersect",
    "interval",
    "is",
    "join",
    "lateral",
    "like",
    "limit",
    "materialized",
    "not",
    "numeric",
    "offset",
    "on",
    "or",
    "over",
    "row",
    "rollup",
    "select",
    "sets",
    "some",
    "then",
    "time",
    "timestamp",
    "union",
    "using",
    "values",
    "varchar",
    "when",
    "where",
];

/// Keywords of statements that write or change data, or lock rows.
const WRITES: [&str; 21] = [
    "alter", "call", "copy", "create", "delete", "do", "drop", "execute", "grant", "insert", "into", "listen", "lock",
    "merge", "notify", "reset", "revoke", "set", "share", "truncate", "update",
];

/// A token of a query, without spaces and comments.
#[derive(Clone, PartialEq)]
pub(super) enum Token {
    /// A name as written outside quotes, in lower case.
    Word(String),
    /// A name in double quotes, as written.
    Quoted(String),
    /// A string: never called, never followed by `.`.
    Literal,
    /// A `{placeholder}` and its name, which becomes `schema.table`.
    Input(String),
    /// A block comment inside a block comment, which PostgreSQL nests and
    /// a simple scan would end too early (#376 review).
    Nested,
    /// A name, a number or an input written right against an input's
    /// braces: the table's name put there would run into it.
    Glued,
    /// Anything else: an operator, a comma, a bracket.
    Mark(char),
}

/// The first problem of `sql`: a call of a name that is no allowed
/// function, keyword or type, a field selected from an expression, a
/// keyword that writes, a name of the server's catalog or a nested
/// comment, outside strings, comments and placeholders.
pub(super) fn forbidden(sql: &str) -> Option<String> {
    let tokens = tokens(sql);
    let mut before = [Token::Mark(' '), Token::Mark(' ')];
    for token in &tokens {
        if let Some(problem) = alone(token).or_else(|| after(&before, token)) {
            return Some(problem);
        }
        before = [before[1].clone(), token.clone()];
    }
    super::tables::problem(&tokens)
}

/// The tokens of `sql`, without spaces and comments.
fn tokens(sql: &str) -> Vec<Token> {
    let chars: Vec<char> = sql.chars().collect();
    let mut tokens = Vec::new();
    let mut rest = chars.as_slice();
    let mut touching = false;
    while !rest.is_empty() {
        let (len, token) = token(rest);
        // At least one character per turn, so no wrong length can loop forever.
        rest = &rest[len.max(1)..];
        let Some(token) = token else {
            touching = false;
            continue;
        };
        let named = matches!(token, Token::Word(_) | Token::Quoted(_) | Token::Input(_));
        let input = matches!(token, Token::Input(_)) || matches!(tokens.last(), Some(Token::Input(_)));
        if touching && named && input {
            tokens.push(Token::Glued);
        }
        touching = named;
        tokens.push(token);
    }
    tokens
}

/// The longest name PostgreSQL keeps; it cuts a longer one, so that two
/// names written differently would be one.
const MAX_NAME: usize = 63;

/// The problem of a token on its own.
fn alone(token: &Token) -> Option<String> {
    match token {
        Token::Word(word) if WRITES.contains(&word.as_str()) => {
            Some(format!("the query only reads; it names `{word}`"))
        }
        Token::Word(word) | Token::Quoted(word) if catalog(&word.to_lowercase()) => Some(format!(
            "the query names `{word}` of the server's catalog; read tables only through inputs"
        )),
        Token::Word(word) | Token::Quoted(word) if word.len() > MAX_NAME => Some(format!(
            "a name has at most {MAX_NAME} bytes; PostgreSQL would cut a longer one"
        )),
        Token::Quoted(word) if word.contains(['{', '}']) => Some("a quoted name holds no `{` or `}`".to_owned()),
        Token::Glued => Some("a name or a number touches the braces of an input; put a space between".to_owned()),
        Token::Nested => Some("the query holds no comment inside a comment".to_owned()),
        _ => None,
    }
}

/// The problem of `token` after the two tokens `before` it: a call off
/// the allowlist, or a field selected from a bracket or a string, which
/// PostgreSQL may read as a call (`('/etc/hostname'::text).pg_read_file`).
fn after(before: &[Token; 2], token: &Token) -> Option<String> {
    let name = matches!(token, Token::Word(_) | Token::Quoted(_));
    let selected = matches!(before[0], Token::Mark(')' | ']') | Token::Literal);
    if name && before[1] == Token::Mark('.') && selected {
        return Some("the query selects no field from a bracket or a string".to_owned());
    }
    if *token != Token::Mark('(') {
        return None;
    }
    refused(&before[1]).map(|name| format!("the query calls `{name}`, which is not among the allowed functions"))
}

/// A name of the server's catalog.
fn catalog(word: &str) -> bool {
    word.starts_with("pg_") || word == "information_schema"
}

/// The name before a `(` if it may not be called.
fn refused(before: &Token) -> Option<String> {
    match before {
        Token::Word(word) if FUNCTIONS.contains(&word.as_str()) || KEYWORDS.contains(&word.as_str()) => None,
        Token::Word(word) | Token::Quoted(word) => Some(word.clone()),
        Token::Literal | Token::Input(_) => Some("a string".to_owned()),
        Token::Mark(_) | Token::Nested | Token::Glued => None,
    }
}

/// The length of the next token of `rest` and the token, `None` for
/// spaces and comments.
fn token(rest: &[char]) -> (usize, Option<Token>) {
    let ch = rest[0];
    if matches!(ch, ' ' | '\n' | '\r' | '\t' | '\x0b' | '\x0c') {
        (1, None)
    } else if rest.starts_with(&['-', '-']) {
        (rest.iter().position(|&c| c == '\n').unwrap_or(rest.len()), None)
    } else if rest.starts_with(&['/', '*']) {
        let end = rest.windows(2).skip(2).position(|pair| pair == ['*', '/']);
        let len = end.map_or(rest.len(), |end| end + 4);
        let nested = rest[2..len].windows(2).any(|pair| pair == ['/', '*']);
        (len, nested.then_some(Token::Nested))
    } else if ch == '\'' {
        (closed(rest, '\''), Some(Token::Literal))
    } else if let Some(len) = placeholder(rest) {
        (len, Some(Token::Input(rest[1..len - 1].iter().collect())))
    } else if ch == '"' {
        let (len, name) = quoted(rest);
        (len, Some(Token::Quoted(name)))
    } else if in_name(ch) {
        let len = rest.iter().position(|&c| !in_name(c)).unwrap_or(rest.len());
        (
            len,
            Some(Token::Word(rest[..len].iter().collect::<String>().to_ascii_lowercase())),
        )
    } else {
        (1, Some(Token::Mark(ch)))
    }
}

/// Whether PostgreSQL reads `ch` as part of a name: ASCII letters and
/// digits, `_`, `$` and every character outside ASCII, a no-break space
/// too. Only ASCII letters fold to lower case there.
const fn in_name(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' || !ch.is_ascii()
}

/// The length of the quoted name at the start of `rest` and the name; a
/// doubled `"` inside stands for one, and the name runs to the end if it
/// is never closed.
fn quoted(rest: &[char]) -> (usize, String) {
    let mut name = String::new();
    let mut at = 1;
    while let Some(&ch) = rest.get(at) {
        at += 1;
        if ch != '"' {
            name.push(ch);
        } else if rest.get(at) == Some(&'"') {
            name.push(ch);
            at += 1;
        } else {
            break;
        }
    }
    (at, name)
}

/// The length up to and with the first `close` after the opening
/// character, or the whole rest if it is never closed.
fn closed(rest: &[char], close: char) -> usize {
    rest[1..]
        .iter()
        .position(|&c| c == close)
        .map_or(rest.len(), |end| end + 2)
}

/// The length of a `{name}` at the start of `rest`, the only braces the
/// factory replaces; any other `{` is a mark.
fn placeholder(rest: &[char]) -> Option<usize> {
    if rest.first() != Some(&'{') {
        return None;
    }
    let end = rest.iter().position(|&c| c == '}')?;
    let name = &rest[1..end];
    let identifier = !name.is_empty()
        && name
            .iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    identifier.then_some(end + 1)
}
