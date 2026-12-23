//! The tables of a query and the names that stand for them (#865, P4).
//!
//! PostgreSQL reads `name.field` as the call `field(name)` when `name`
//! has no column `field`. For a table, a subquery or a `WITH` query the
//! argument is a whole row, which no function that reaches files takes.
//! A function in `FROM` whose result is a single value is different: its
//! name stands for that value, so `s.lo_import` would call `lo_import`
//! with a text the query chose, and no bracket shows the call.
//!
//! So this module follows every `FROM` clause and knows each thing it
//! reads. A `FROM` clause reads only inputs `{input}`, subqueries, `WITH`
//! queries of the same query and the functions of [`TABLE_FUNCTIONS`];
//! anything else there is refused, a `CAST` or a `current_user` as well,
//! whose table PostgreSQL would name by rules of its own. An input is
//! put into the text as `schema.table`, so it stands only where `FROM`
//! reads a table or before `.field`: anywhere else PostgreSQL would read
//! it as the field `table` of something named like the schema. And a name
//! before `.field` must be one that stands for whole rows wherever the
//! query declares it: an input's table, or the alias of an input, of a
//! subquery or of a `WITH` query. A name that anywhere stands for a
//! function's result is none, also when another part of the query
//! declares it for a table.

use std::collections::BTreeSet;

use super::calls::Token;

/// The functions `FROM` may call: they turn one value into rows. The
/// table of a call without an alias has the function's name.
const TABLE_FUNCTIONS: [&str; 9] = [
    "json_array_elements",
    "json_array_elements_text",
    "json_each",
    "json_each_text",
    "jsonb_array_elements",
    "jsonb_array_elements_text",
    "jsonb_each",
    "jsonb_each_text",
    "unnest",
];

/// Keywords that end a `FROM` clause, or start the next list of results.
const ENDS: [&str; 13] = [
    "except",
    "fetch",
    "for",
    "group",
    "having",
    "intersect",
    "limit",
    "offset",
    "order",
    "select",
    "union",
    "where",
    "window",
];

/// Keywords between the things a `FROM` clause reads that are no alias;
/// none of them can be one without quotes.
const BETWEEN: [&str; 10] = [
    "as", "cross", "full", "inner", "left", "natural", "outer", "right", "using", "with",
];

/// Functions whose brackets hold a `FROM` that starts no clause.
const FROM_INSIDE: [&str; 3] = ["extract", "substring", "trim"];

/// Where a token stands on its level.
#[derive(Default, PartialEq)]
enum Place {
    /// Outside a `FROM` clause.
    #[default]
    Outside,
    /// In a `FROM` clause, where the next token starts a thing it reads.
    Start,
    /// In a `FROM` clause, after a thing it reads.
    Between,
    /// In a join's `ON` condition.
    On,
}

/// What is known inside one pair of brackets, or outside all of them.
#[derive(Default)]
struct Level {
    place: Place,
    /// The last thing read gives whole rows.
    rows: bool,
    /// The brackets are those of a function of [`FROM_INSIDE`].
    call: bool,
}

/// The names declared for whole rows and for anything else.
#[derive(Default)]
struct Names {
    rows: BTreeSet<String>,
    other: BTreeSet<String>,
}

/// The first problem of the `FROM` clauses of `tokens` and of the names
/// before a `.field`.
pub(super) fn problem(tokens: &[Token]) -> Option<String> {
    let queries = with_queries(tokens);
    let mut names = Names::default();
    let mut levels = vec![Level::default()];
    for (at, token) in tokens.iter().enumerate() {
        match token {
            Token::Mark('(') => {
                let inner = opened(levels.last_mut()?, tokens, at);
                levels.push(inner);
            }
            Token::Mark(')') if levels.len() > 1 => {
                levels.pop();
            }
            _ => {
                if let Some(problem) = step(levels.last_mut()?, tokens, at, &queries, &mut names) {
                    return Some(problem);
                }
            }
        }
    }
    (0..tokens.len()).find_map(|at| unknown_table(tokens, at, &names))
}

/// The level of the bracket opened at `at`, inside `outer`. A bracket
/// where `FROM` expects a thing to read is a subquery, or it groups joins
/// and so continues the clause.
fn opened(outer: &mut Level, tokens: &[Token], at: usize) -> Level {
    let subquery = starts_query(tokens, at + 1);
    let read = outer.place == Place::Start;
    if read {
        outer.place = Place::Between;
        outer.rows = subquery;
    }
    let call = at
        .checked_sub(1)
        .is_some_and(|before| matches!(&tokens[before], Token::Word(word) if FROM_INSIDE.contains(&word.as_str())));
    Level {
        place: if read && !subquery {
            Place::Start
        } else {
            Place::Outside
        },
        rows: false,
        call,
    }
}

/// Reads the token at `at`, which is no bracket, on its `level`.
fn step(
    level: &mut Level,
    tokens: &[Token],
    at: usize,
    queries: &[(String, bool)],
    names: &mut Names,
) -> Option<String> {
    let token = &tokens[at];
    if is_word(token, "from") {
        if !level.call && !distinct_from(tokens, at) {
            level.place = Place::Start;
        }
        return None;
    }
    if matches!(token, Token::Word(word) if ENDS.contains(&word.as_str())) {
        level.place = Place::Outside;
        return None;
    }
    if level.place == Place::Start {
        return read(level, tokens, at, queries, names);
    }
    if matches!(token, Token::Input(_)) && tokens.get(at + 1) != Some(&Token::Mark('.')) {
        return Some(
            "an input stands for a table: read it in FROM, or name a field of it as `{input}.field`".to_owned(),
        );
    }
    if level.place != Place::Outside {
        between(level, tokens, at, names);
    }
    None
}

/// Reads the token at `at` after a thing a `FROM` clause reads: the next
/// thing follows a comma or `JOIN`, a condition follows `ON`, and a name
/// that is no keyword is the alias of the thing before it.
fn between(level: &mut Level, tokens: &[Token], at: usize, names: &mut Names) {
    let token = &tokens[at];
    if *token == Token::Mark(',') || is_word(token, "join") {
        level.place = Place::Start;
        return;
    }
    if is_word(token, "on") {
        level.place = Place::On;
    }
    let keyword = matches!(token, Token::Word(word) if BETWEEN.contains(&word.as_str()));
    let ordinality =
        is_word(token, "ordinality") && at.checked_sub(1).is_some_and(|before| is_word(&tokens[before], "with"));
    if level.place == Place::On || keyword || ordinality {
        return;
    }
    if let Some(alias) = name(token) {
        let declared = if level.rows { &mut names.rows } else { &mut names.other };
        declared.insert(alias.to_owned());
    }
}

/// Reads the token at `at`, where a `FROM` clause expects a thing to read
/// (a bracket there is read by [`opened`]).
fn read(
    level: &mut Level,
    tokens: &[Token],
    at: usize,
    queries: &[(String, bool)],
    names: &mut Names,
) -> Option<String> {
    let token = &tokens[at];
    if is_word(token, "lateral") {
        return None;
    }
    level.place = Place::Between;
    let after = tokens.get(at + 1);
    let table = match token {
        Token::Input(input) => Some(input.split_once('_').map_or(input.as_str(), |(_, table)| table)),
        Token::Word(word) if after == Some(&Token::Mark('(')) && TABLE_FUNCTIONS.contains(&word.as_str()) => {
            level.rows = false;
            return None;
        }
        Token::Word(word) if with_query(queries, word, false) && !follows(after) => Some(word.as_str()),
        Token::Quoted(word) if with_query(queries, word, true) && !follows(after) => Some(word.as_str()),
        _ => None,
    };
    let Some(table) = table else {
        return Some(format!(
            "FROM reads inputs `{{input}}`, subqueries, WITH queries and the functions {}; nothing else",
            TABLE_FUNCTIONS.join(", ")
        ));
    };
    level.rows = true;
    names.rows.insert(table.to_owned());
    None
}

/// Whether `after` a name makes it a call or the first part of a longer
/// name.
fn follows(after: Option<&Token>) -> bool {
    matches!(after, Some(Token::Mark('(' | '.')))
}

/// The problem of the name at `at` if a `.field` follows it and it does
/// not stand for whole rows everywhere. A number is no name.
fn unknown_table(tokens: &[Token], at: usize, names: &Names) -> Option<String> {
    let table = name(&tokens[at])?;
    let field = tokens.get(at + 2).and_then(name)?;
    if tokens[at + 1] != Token::Mark('.') || number(&tokens[at]) {
        return None;
    }
    let rows = names.rows.contains(table) && !names.other.contains(table) && !TABLE_FUNCTIONS.contains(&table);
    (!rows).then(|| {
        format!(
            "`{table}.{field}`: `{table}` is no input's table and no alias of an input, a subquery or a WITH query \
             everywhere in the query; the result of a function in FROM has no fields, read it by its alias alone"
        )
    })
}

/// The names of the `WITH` queries, `name AS (SELECT …`, and whether
/// each is written in quotes.
fn with_queries(tokens: &[Token]) -> Vec<(String, bool)> {
    let mut queries = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let Some(query) = name(token) else { continue };
        if !tokens.get(at + 1).is_some_and(|next| is_word(next, "as")) {
            continue;
        }
        let mut next = at + 2;
        for skipped in ["not", "materialized"] {
            if tokens.get(next).is_some_and(|token| is_word(token, skipped)) {
                next += 1;
            }
        }
        if tokens.get(next) == Some(&Token::Mark('(')) && starts_query(tokens, next + 1) {
            queries.push((query.to_owned(), matches!(token, Token::Quoted(_))));
        }
    }
    queries
}

/// Whether a `WITH` query `name` is declared. A name without quotes
/// needs a declaration without quotes: `"current_user"` is a name,
/// `current_user` is a function.
fn with_query(queries: &[(String, bool)], name: &str, quoted: bool) -> bool {
    queries
        .iter()
        .any(|(query, in_quotes)| query == name && (quoted || !in_quotes))
}

/// Whether a query starts at `at`.
fn starts_query(tokens: &[Token], at: usize) -> bool {
    tokens
        .get(at)
        .is_some_and(|token| ["select", "values", "with"].iter().any(|word| is_word(token, word)))
}

/// Whether the `FROM` at `at` belongs to `IS [NOT] DISTINCT FROM`.
fn distinct_from(tokens: &[Token], at: usize) -> bool {
    let before = |back: usize, word: &str| at.checked_sub(back).is_some_and(|at| is_word(&tokens[at], word));
    before(1, "distinct") && (before(2, "is") || (before(2, "not") && before(3, "is")))
}

fn is_word(token: &Token, word: &str) -> bool {
    matches!(token, Token::Word(found) if found == word)
}

/// The name a token is, with or without quotes.
fn name(token: &Token) -> Option<&str> {
    match token {
        Token::Word(name) | Token::Quoted(name) => Some(name),
        _ => None,
    }
}

/// Whether the token starts with a digit and so is a number.
fn number(token: &Token) -> bool {
    matches!(token, Token::Word(word) if word.starts_with(|ch: char| ch.is_ascii_digit()))
}
