//! Every command's input schema is enforced on both doors (#882): for every
//! registered command and every constraint a top-level property declares,
//! a value just outside it answers `422` naming that field, alike on REST
//! and MCP, and never repeats the value. Generic over the registry, so a
//! bundle that registers itself later is covered without a new test.
//!
//! The schema is checked last before the command runs, after the hooks and
//! switches (as Laravel answers route model binding before validation). A
//! command whose space hook loads the addressed object answers the hook's
//! refusal (`404` for the made-up id, `403`) first; for those the rule is checked on the
//! schema itself (`ulb_core::registry::input_errors`), since the dispatcher
//! calls the same check for every command.

use app::models::User;
use app::registry::{self, Command, Method, SpaceOf};
use laravel::http::Method as HttpMethod;
use laravel::testing::prelude::*;
use serde_json::{Map, Value};

mod doors;
use doors::tool;

/// The constraint keywords this test breaks, one case each.
const CONSTRAINTS: [&str; 10] = [
    "pattern",
    "minLength",
    "maxLength",
    "enum",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "minItems",
    "maxItems",
];

/// Strings tried, in order, to break a `pattern`; each holds a space or a
/// `!`, which no identifier-like pattern admits.
const PATTERN_BREAKERS: [&str; 5] = ["Bad Name!", "Bad Name", "B !", "a !", "!"];

/// The value every path parameter gets: an id that does not exist.
const PATH_VALUE: u64 = 999_999;

fn with_the_highest_write_limit() -> Application {
    app::testing::configure()
        .with_env("WRITE_LIMIT_PER_MINUTE", "10000")
        .create()
}

fn http_method(method: Method) -> HttpMethod {
    match method {
        Method::Get => HttpMethod::GET,
        Method::Post => HttpMethod::POST,
        Method::Put => HttpMethod::PUT,
        Method::Patch => HttpMethod::PATCH,
        Method::Delete => HttpMethod::DELETE,
    }
}

/// Percent-encodes everything but the unreserved characters (RFC 3986), so
/// a value with a space or `!` reaches the server as given.
fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// A JSON value as text in a URL: a string without its quotes.
fn url_text(value: &Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_owned)
}

/// `tests/doors` `rest`, with path and query values percent-encoded.
async fn rest(app: &Application, user: &User, command: &Command, input: &Value) -> (u16, Value, String) {
    let mut rest = input.as_object().cloned().unwrap_or_default();
    let path =
        ulb_core::registry::path_params(command.path)
            .into_iter()
            .fold(command.path.to_owned(), |path, param| {
                let value = rest
                    .remove(param)
                    .map(|value| encode(&url_text(&value)))
                    .unwrap_or_default();
                path.replace(&format!("{{{param}}}"), &value)
            });
    let request = if command.method.reads_query() {
        let query: Vec<String> = rest
            .iter()
            .map(|(name, value)| format!("{}={}", encode(name), encode(&url_text(value))))
            .collect();
        app.request(http_method(command.method), format!("{path}?{}", query.join("&")))
            .acting_as(user)
            .header("accept", "application/json")
    } else {
        app.request(http_method(command.method), path)
            .acting_as(user)
            .json(Value::Object(rest))
    };
    let response = request.await;
    let text = response.text();
    let body = serde_json::from_str(&text).unwrap_or(Value::Null);
    (response.status().as_u16(), body, text)
}

/// One case: `field` of `command` set to `value`, which breaks `keyword`.
#[derive(Debug)]
struct Case {
    command: &'static Command,
    field: String,
    keyword: &'static str,
    value: Value,
}

fn length_bounds(property: &Value) -> (usize, usize) {
    let bound = |name: &str| {
        property
            .get(name)
            .and_then(Value::as_u64)
            .and_then(|bound| usize::try_from(bound).ok())
    };
    (
        bound("minLength").unwrap_or(0),
        bound("maxLength").unwrap_or(usize::MAX),
    )
}

/// A string that breaks `property`'s pattern and fits its length limits.
/// `None` when no candidate breaks it (with the stub of #882 none does).
fn pattern_breaker(property: &Value) -> Option<Value> {
    let (min, max) = length_bounds(property);
    let pattern = property.get("pattern")?;
    let only_pattern = json!({ "type": "object", "properties": { "x": { "type": "string", "pattern": pattern } } });
    PATTERN_BREAKERS
        .iter()
        .filter(|text| (min..=max).contains(&text.chars().count()))
        .map(|text| json!({ "x": text }))
        .find(|input| {
            let input = input.as_object().cloned().unwrap_or_default();
            !ulb_core::registry::input_errors(&only_pattern, &input).is_empty()
        })
        .map(|input| input["x"].clone())
}

/// Item number `index` of a list declared as `property`, distinct per index.
fn item(property: &Value, index: usize) -> Value {
    match property.pointer("/items/type").and_then(Value::as_str) {
        Some("string") => json!(format!("item{index}")),
        Some("object") => json!({}),
        _ => json!(index),
    }
}

fn items(property: &Value, count: u64) -> Value {
    let count = usize::try_from(count).unwrap_or_default();
    Value::Array((0..count).map(|index| item(property, index)).collect())
}

/// A number `step` away from `bound`: an integer when the bound is one.
fn beside(bound: &Value, step: i64) -> Option<Value> {
    if let Some(bound) = bound.as_i64() {
        return Some(json!(bound + step));
    }
    #[allow(clippy::cast_precision_loss)]
    bound.as_f64().map(|bound| json!(bound + step as f64))
}

/// A value just outside `keyword` of `property`; `None` when the keyword
/// cannot be broken (a minimum length or item count of zero).
fn breaking(property: &Value, keyword: &str) -> Option<Value> {
    let bound = property.get(keyword)?;
    match keyword {
        "pattern" => pattern_breaker(property),
        // Blank text is the command's to name (REST turns it into null), so
        // a minimum length of one cannot be broken through the schema.
        "minLength" => bound
            .as_u64()
            .filter(|min| *min > 1)
            .map(|min| json!("q".repeat(usize::try_from(min - 1).unwrap_or_default()))),
        "maxLength" => bound
            .as_u64()
            .map(|max| json!("q".repeat(usize::try_from(max + 1).unwrap_or_default()))),
        "enum" => {
            let values = bound.as_array()?;
            let integers: Vec<i64> = values.iter().filter_map(Value::as_i64).collect();
            if !integers.is_empty() && integers.len() == values.len() {
                integers.iter().max().map(|max| json!(max + 1))
            } else {
                Some(json!("zz-not-in-the-enum"))
            }
        }
        "minimum" => beside(bound, -1),
        "maximum" => beside(bound, 1),
        "exclusiveMinimum" | "exclusiveMaximum" => Some(bound.clone()),
        "minItems" => bound
            .as_u64()
            .filter(|min| *min > 0)
            .map(|min| items(property, min - 1)),
        "maxItems" => bound.as_u64().map(|max| items(property, max + 1)),
        _ => None,
    }
}

/// Every case of every registered command. Path parameters are skipped:
/// their REST value is a segment of the URL, and a value outside the
/// constraint may not reach the route at all (`/` in it, an empty segment).
fn cases() -> (Vec<Case>, Vec<String>, Vec<&'static str>) {
    let mut cases = Vec::new();
    let mut unbroken = Vec::new();
    let mut declared = Vec::new();
    for command in registry::commands() {
        let schema = (command.input_schema)();
        let params = ulb_core::registry::path_params(command.path);
        let properties = schema
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for (field, property) in properties {
            if params.contains(&field.as_str()) {
                continue;
            }
            for keyword in CONSTRAINTS
                .into_iter()
                .filter(|keyword| property.get(*keyword).is_some())
            {
                declared.push(keyword);
                match breaking(&property, keyword) {
                    Some(value) => cases.push(Case {
                        command,
                        field: field.clone(),
                        keyword,
                        value,
                    }),
                    None if keyword == "pattern" => {
                        unbroken.push(format!("{} `{field}`: no candidate breaks its pattern", command.name));
                    }
                    None => {}
                }
            }
        }
    }
    (cases, unbroken, declared)
}

fn input_of(case: &Case) -> Value {
    let mut input: Map<String, Value> = ulb_core::registry::path_params(case.command.path)
        .into_iter()
        .map(|param| (param.to_owned(), json!(PATH_VALUE)))
        .collect();
    input.insert(case.field.clone(), case.value.clone());
    Value::Object(input)
}

/// The field names of a `422` body's `errors`, sorted.
fn error_fields(body: &Value) -> Vec<String> {
    let mut fields: Vec<String> = body["errors"]
        .as_object()
        .into_iter()
        .flat_map(|errors| errors.keys().cloned())
        .collect();
    fields.sort();
    fields
}

/// A value for a failure message: long strings and lists by their length.
fn shown(value: &Value) -> String {
    match value {
        Value::String(text) if text.chars().count() > 20 => format!("<{} characters>", text.chars().count()),
        Value::Array(list) if list.len() > 3 => format!("<{} items>", list.len()),
        _ => value.to_string(),
    }
}

/// What is wrong with the answers to one case; empty when both doors refuse
/// alike with `422` for the field and neither repeats the value.
async fn problems_of(app: &Application, user: &User, case: &Case) -> Vec<String> {
    let input = input_of(case);
    let (rest_status, rest_body, rest_text) = rest(app, user, case.command, &input).await;
    let (mcp_status, mcp_body) = tool(app, user, case.command, &input).await;
    let label = format!(
        "{} `{}` {} {}",
        case.command.name,
        case.field,
        case.keyword,
        shown(&case.value)
    );
    let mut problems = Vec::new();
    if rest_status == mcp_status
        && [403, 404].contains(&rest_status)
        && matches!(registry::space_of(case.command.name), Some(SpaceOf::Object(_)))
    {
        // The hook refused first (no object with the made-up id, or no
        // organisation yet); the rule is pinned on the schema instead.
        let schema = (case.command.input_schema)();
        let input = input.as_object().cloned().unwrap_or_default();
        if !ulb_core::registry::input_errors(&schema, &input)
            .iter()
            .any(|error| error.field == case.field)
        {
            problems.push(format!("{label}: the schema check does not name the field"));
        }
        return problems;
    }
    if rest_status != 422 || mcp_status != 422 {
        problems.push(format!(
            "{label}: REST {rest_status} {rest_body}, MCP {mcp_status} {mcp_body}"
        ));
        return problems;
    }
    for (door, body) in [("REST", &rest_body), ("MCP", &mcp_body)] {
        if body["errors"].get(&case.field).is_none() {
            problems.push(format!("{label}: {door} names no error for the field: {body}"));
        }
    }
    // A query carries text only, so a list or a negative number reaches REST
    // as a string: the fields agree, the rule named may differ.
    if case.command.method.reads_query() {
        if error_fields(&rest_body) != error_fields(&mcp_body) {
            problems.push(format!("{label}: fields differ: REST {rest_body} MCP {mcp_body}"));
        }
    } else if rest_body["errors"] != mcp_body["errors"] {
        problems.push(format!("{label}: errors differ: REST {rest_body} MCP {mcp_body}"));
    }
    if let Some(text) = case.value.as_str().filter(|text| text.chars().count() >= 3) {
        if rest_text.contains(text) {
            problems.push(format!("{label}: REST repeats the value: {rest_text}"));
        }
        if mcp_body.to_string().contains(text) {
            problems.push(format!("{label}: MCP repeats the value: {mcp_body}"));
        }
    }
    problems
}

#[laravel::test(app = with_the_highest_write_limit)]
async fn every_declared_constraint_is_enforced_alike_on_both_doors(app: Application) {
    let user = User::factory().create().await.unwrap();
    let (cases, mut problems, declared) = cases();
    // The real registry declares far more; this guards against a walk that
    // silently finds nothing.
    assert!(declared.len() >= 50, "only {} constraints found", declared.len());
    for keyword in CONSTRAINTS {
        if !["exclusiveMinimum", "exclusiveMaximum"].contains(&keyword) {
            assert!(
                declared.contains(&keyword),
                "no command declares `{keyword}` any more; drop it from CONSTRAINTS"
            );
        }
    }
    for case in &cases {
        problems.extend(problems_of(&app, &user, case).await);
    }
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The regression of #882: a key against `^[a-z][a-z0-9_]{0,63}$` in the
/// body of `bi_platform.datasets.store` was accepted.
#[laravel::test]
async fn a_key_outside_its_pattern_is_refused_on_both_doors(app: Application) {
    let user = User::factory().create().await.unwrap();
    let command = registry::command("bi_platform.datasets.store").unwrap();
    assert_eq!(
        (command.input_schema)()["properties"]["key"]["pattern"],
        "^[a-z][a-z0-9_]{0,63}$"
    );
    let input = json!({ "key": "Bad Name!" });
    let (status, body, text) = rest(&app, &user, command, &input).await;
    assert_eq!(status, 422, "{text}");
    assert!(body["errors"].get("key").is_some(), "{body}");
    assert!(!text.contains("Bad Name!"), "{text}");
    let (status, body) = tool(&app, &user, command, &input).await;
    assert_eq!(status, 422, "{body}");
    assert!(body["errors"].get("key").is_some(), "{body}");
    assert!(!body.to_string().contains("Bad Name!"), "{body}");
}

/// A path parameter outside its pattern answers like a route whose
/// parameter does not match its constraint: `404`, and the value is not
/// repeated.
#[laravel::test]
async fn a_path_parameter_outside_its_pattern_is_not_found(app: Application) {
    let user = User::factory().create().await.unwrap();
    let command = registry::command("bi_platform.models.show").unwrap();
    assert_eq!(
        (command.input_schema)()["properties"]["name"]["pattern"],
        "^[a-z][a-z0-9_]{0,62}$"
    );
    let response = app
        .get("/api/bi/models/Bad%20Name!")
        .acting_as(&user)
        .header("accept", "application/json")
        .await;
    assert_eq!(response.status().as_u16(), 404, "{}", response.text());
    assert!(!response.text().contains("Bad Name!"), "{}", response.text());
    let (status, body) = tool(&app, &user, command, &json!({ "name": "Bad Name!" })).await;
    assert_eq!(status, 404, "{body}");
    assert!(!body.to_string().contains("Bad Name!"), "{body}");
}

/// A name inside the pattern still reaches the command: `404` for a model
/// that does not exist, not a refusal of the input.
#[laravel::test]
async fn a_name_inside_its_pattern_reaches_the_command(app: Application) {
    let user = User::factory().create().await.unwrap();
    let response = app
        .get("/api/bi/models/no_such_model")
        .acting_as(&user)
        .header("accept", "application/json")
        .await;
    assert_eq!(response.status().as_u16(), 404, "{}", response.text());
}

/// The start check refuses a schema with a keyword the checker does not
/// enforce; every real schema passes it.
#[laravel::test]
async fn every_real_schema_uses_only_enforced_keywords(_app: Application) {
    assert_eq!(registry::check(), Ok(()));
}

/// `uniqueItems` needs `maxItems` (#882); the role's bound must still let a
/// role hold every permission the code declares (the administrator does).
#[laravel::test]
async fn a_role_can_hold_every_declared_permission(_app: Application) {
    let declared = app::roles::permissions().len();
    for name in ["core.roles.store", "core.roles.update"] {
        let schema = (registry::command(name).unwrap().input_schema)();
        let max = schema["properties"]["permissions"]["maxItems"]
            .as_u64()
            .unwrap_or_default();
        assert!(
            usize::try_from(max).unwrap_or_default() >= declared,
            "{name}: {max} < {declared}"
        );
    }
}
