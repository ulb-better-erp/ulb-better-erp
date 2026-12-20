//! Rules of the registry: bundle switches, command declarations, the input
//! that REST and MCP hand to a command, and the REST/MCP parity check.
//!
//! The application registers commands, views and bundles and stores the
//! switches; these pure functions decide (`okf/architecture/registry.md`).

use std::collections::BTreeSet;

use serde_json::{Map, Value};

#[path = "registry_input.rs"]
mod input;
pub use input::{InputError, input_errors, schema_problems};

/// The key of the always-on core. Its commands and views have no switch.
pub const CORE: &str = "core";

/// Space id that stands for "the whole instance" in stored switches.
pub const INSTANCE: u64 = 0;

/// One stored switch: a bundle on or off for the instance or one space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switch {
    /// Bundle key.
    pub bundle: String,
    /// [`INSTANCE`] or a space id.
    pub space: u64,
    /// Whether the bundle is on.
    pub enabled: bool,
}

/// The dependencies a bundle declares (`BundleEntry::depends_on`); an
/// unknown key has none.
pub type DependsOn<'a> = &'a dyn Fn(&str) -> &'static [&'static str];

/// Whether `bundle` is on in `space` (`None` = no space): its own stored
/// switches and those of every bundle it depends on, directly or through
/// another (#268). Switching off gitlab-sync switches off, in effect, every
/// bundle that cannot work without it; their own stored switches stay as
/// they are. An optional integration is not a dependency: its caller asks
/// `is_on` for the other bundle itself.
#[must_use]
pub fn is_on(bundle: &str, space: Option<u64>, switches: &[Switch], depends_on: DependsOn<'_>) -> bool {
    first_off(bundle, space, switches, depends_on).is_none()
}

/// The bundle that keeps `bundle` off in `space`: `bundle` itself when its
/// own switch is off, else the first switched-off bundle of its dependency
/// closure in key order; `None` when it is on. The core is always on and
/// has no dependencies. A cycle (refused at start)
/// ends the walk instead of looping.
#[must_use]
pub fn first_off(bundle: &str, space: Option<u64>, switches: &[Switch], depends_on: DependsOn<'_>) -> Option<String> {
    if bundle == CORE {
        return None;
    }
    if !stored_on(bundle, space, switches) {
        return Some(bundle.to_owned());
    }
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut next: BTreeSet<&str> = depends_on(bundle).iter().copied().collect();
    while let Some(dependency) = next.pop_first() {
        if !seen.insert(dependency) || dependency == bundle {
            continue;
        }
        if !stored_on(dependency, space, switches) {
            return Some(dependency.to_owned());
        }
        next.extend(depends_on(dependency).iter().copied().filter(|key| !seen.contains(key)));
    }
    None
}

/// Whether the stored switches of `bundle` alone leave it on in `space`.
///
/// The core is always on. Without a stored switch a bundle is on. An
/// instance switch that is off wins over every space; a space can only
/// switch off a bundle the instance has on.
#[must_use]
fn stored_on(bundle: &str, space: Option<u64>, switches: &[Switch]) -> bool {
    if bundle == CORE {
        return true;
    }
    let stored = |scope: u64| {
        switches
            .iter()
            .find(|switch| switch.bundle == bundle && switch.space == scope)
            .is_none_or(|switch| switch.enabled)
    };
    stored(INSTANCE) && space.filter(|space| *space != INSTANCE).is_none_or(stored)
}

/// What a command declares, as the registry checks it.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandSpec {
    /// Bundle key, or [`CORE`].
    pub bundle: String,
    /// Unique name, also the MCP tool name, such as `org.units.store`.
    pub name: String,
    /// HTTP method in upper case.
    pub method: String,
    /// REST path under `/api/`, with `{param}` placeholders.
    pub path: String,
    /// JSON Schema of the input object.
    pub input_schema: Value,
}

/// A declaration the registry refuses; the application does not start.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    /// Name breaks the naming rule.
    #[error("command `{0}`: name must be 3 to 64 characters of a-z, 0-9, '_' or '.', with at least one '.'")]
    InvalidName(String),
    /// Two commands share a name.
    #[error("command `{0}` is registered twice")]
    DuplicateName(String),
    /// Two commands share method and path.
    #[error("commands `{0}` and `{1}` share method and path")]
    DuplicateRoute(String, String),
    /// Method is not one of GET, POST, PUT, PATCH, DELETE.
    #[error("command `{0}`: method `{1}` is not GET, POST, PUT, PATCH or DELETE")]
    InvalidMethod(String, String),
    /// Path does not start with `/api/`.
    #[error("command `{0}`: path `{1}` must start with /api/")]
    InvalidPath(String, String),
    /// Input schema is not an object schema.
    #[error("command `{0}`: input schema must have \"type\": \"object\"")]
    InvalidSchema(String),
    /// A path parameter is not a required property of the input schema.
    #[error("command `{0}`: path parameter `{1}` must be a required property of the input schema")]
    PathParameterNotInSchema(String, String),
    /// An input property is no schema of a JSON type, so callers and
    /// models learn nothing about the field (a property built as `null`).
    #[error(
        "command `{0}`: input property `{1}` must be an object with \"type\" of string, integer, number, boolean, object, array or null"
    )]
    UntypedProperty(String, String),
    /// The input schema uses a keyword the input check does not enforce,
    /// or a `pattern` that does not compile (#882).
    #[error("command `{0}`: input schema cannot be enforced: {1}")]
    UnenforcedSchema(String, String),
    /// Command names a bundle that is not registered.
    #[error("command `{0}`: bundle `{1}` is not registered")]
    UnknownBundle(String, String),
    /// A views prefix is not a path of its own outside `/api` and `/mcp`.
    #[error("views of `{0}`: prefix `{1}` must be `/` plus a-z, 0-9, '-', '/' and not start with /api or /mcp")]
    InvalidPrefix(String, String),
    /// Two views entries share a prefix, or one lies inside the other.
    #[error("views of `{0}` and `{1}` overlap")]
    OverlappingPrefix(String, String),
    /// Views name a bundle that is not registered.
    #[error("views of `{0}` at `{1}`: bundle is not registered")]
    UnknownViewsBundle(String, String),
    /// `space_id` is an input field but not a path parameter, so a caller
    /// could leave it out and pass a space switch.
    #[error("command `{0}`: `space_id` must be the path parameter {{space_id}}, not a free input field")]
    SpaceOutsidePath(String),
    /// A bundle command does not declare how its space is found (#205).
    #[error("command `{0}`: declare how its space is found (`CommandSpace` with Path, Object or Instance)")]
    MissingSpaceSource(String),
    /// A space declaration names a command that is not registered.
    #[error("space declaration for `{0}`: no such command")]
    UnknownSpaceSource(String),
    /// A command has two space declarations.
    #[error("command `{0}`: space is declared twice")]
    DuplicateSpaceSource(String),
    /// A core command has a space declaration; the core has no switch.
    #[error("command `{0}`: core commands have no switch and declare no space")]
    SpaceSourceForCore(String),
    /// The path has `{space_id}` but the declaration is not `Path`, or the
    /// declaration is `Path` but the path has no `{space_id}`.
    #[error("command `{0}`: the space comes from the path exactly when the path has {{space_id}}")]
    SpacePathMismatch(String),
    /// An instance-wide command takes an object id, so the object's space
    /// would go unchecked.
    #[error("command `{0}`: addresses an object by `{1}`; declare `Object` with a hook that finds its space")]
    InstanceWithObject(String, String),
    /// An `Object` declaration without any id field to load the object by.
    #[error("command `{0}`: declares `Object` but takes no object id (path parameter, `id` or `*_id` field)")]
    ObjectWithoutId(String),
}

/// How a bundle command finds the space whose switch decides whether it
/// runs (#205). The core declares none: it has no switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceSource {
    /// The path parameter `{space_id}`.
    Path,
    /// A hook loads the addressed object and returns its space.
    Object,
    /// The command touches no object of a space; only the instance switch
    /// counts.
    Instance,
}

/// Checks the space declarations, given as (command name, source): every
/// bundle command has exactly one, the core none, and the source fits the
/// path and input (#205).
#[must_use]
pub fn check_spaces(commands: &[CommandSpec], sources: &[(&str, SpaceSource)]) -> Vec<RegistryError> {
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    for (name, _) in sources {
        if !seen.insert(*name) {
            errors.push(RegistryError::DuplicateSpaceSource((*name).to_owned()));
        }
        if !commands.iter().any(|command| command.name == *name) {
            errors.push(RegistryError::UnknownSpaceSource((*name).to_owned()));
        }
    }
    for command in commands {
        let name = command.name.clone();
        let source = sources
            .iter()
            .find(|(declared, _)| *declared == command.name)
            .map(|(_, source)| *source);
        let Some(source) = source else {
            if command.bundle != CORE {
                errors.push(RegistryError::MissingSpaceSource(name));
            }
            continue;
        };
        if command.bundle == CORE {
            errors.push(RegistryError::SpaceSourceForCore(name));
            continue;
        }
        if (source == SpaceSource::Path) != path_params(&command.path).contains(&SPACE) {
            errors.push(RegistryError::SpacePathMismatch(name));
            continue;
        }
        let ids = id_fields(command);
        match (source, ids.first()) {
            (SpaceSource::Instance, Some(field)) => {
                errors.push(RegistryError::InstanceWithObject(name, (*field).to_owned()));
            }
            (SpaceSource::Object, None) => errors.push(RegistryError::ObjectWithoutId(name)),
            _ => {}
        }
    }
    errors
}

/// The fields by which a command can address an object, other than
/// `space_id`: every path parameter, and every input property called `id`
/// or ending in `_id`. Path parameters first, then properties by name.
#[must_use]
pub fn id_fields(command: &CommandSpec) -> Vec<&str> {
    let mut fields: Vec<&str> = path_params(&command.path)
        .into_iter()
        .filter(|param| *param != SPACE)
        .collect();
    let mut properties: Vec<&str> = command
        .input_schema
        .get("properties")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|props| props.keys())
        .map(String::as_str)
        .filter(|key| *key != SPACE && (*key == "id" || key.ends_with("_id")))
        .collect();
    // Sorted: the map's order depends on serde_json's `preserve_order`.
    properties.sort_unstable();
    for property in properties {
        if !fields.contains(&property) {
            fields.push(property);
        }
    }
    fields
}

/// Checks the views entries, given as (bundle, prefix). Every view of a
/// bundle lives under its prefix, so the switch covers all of them and a
/// test can find them.
#[must_use]
pub fn check_views(views: &[(&str, &str)], bundles: &[&str]) -> Vec<RegistryError> {
    let mut errors = Vec::new();
    for (index, (bundle, prefix)) in views.iter().enumerate() {
        let reserved = ["/api", "/mcp"]
            .iter()
            .any(|reserved| prefix_contains(reserved, prefix) || prefix_contains(prefix, reserved));
        // "/" alone fails on the trailing slash, so no length check is needed.
        let shape = prefix.starts_with('/')
            && !prefix.ends_with('/')
            && prefix
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'/');
        if reserved || !shape {
            errors.push(RegistryError::InvalidPrefix((*bundle).to_owned(), (*prefix).to_owned()));
        }
        if *bundle != CORE && !bundles.contains(bundle) {
            errors.push(RegistryError::UnknownViewsBundle(
                (*bundle).to_owned(),
                (*prefix).to_owned(),
            ));
        }
        for (other, other_prefix) in &views[..index] {
            if prefix_contains(other_prefix, prefix) || prefix_contains(prefix, other_prefix) {
                errors.push(RegistryError::OverlappingPrefix(
                    (*other).to_owned(),
                    (*bundle).to_owned(),
                ));
            }
        }
    }
    errors
}

/// Whether every path under `inner` is also under `outer` (`/a` contains
/// `/a` and `/a/b`, not `/ab`).
#[must_use]
pub fn prefix_contains(outer: &str, inner: &str) -> bool {
    inner == outer || inner.strip_prefix(outer).is_some_and(|rest| rest.starts_with('/'))
}

/// Checks every declaration; returns all problems, in declaration order.
#[must_use]
pub fn check(commands: &[CommandSpec], bundles: &[&str]) -> Vec<RegistryError> {
    let mut errors = Vec::new();
    let mut names = BTreeSet::new();
    let mut routes: Vec<(&str, String, &str)> = Vec::new();
    for command in commands {
        let name = &command.name;
        if !name_is_valid(name) {
            errors.push(RegistryError::InvalidName(name.clone()));
        }
        if !names.insert(name.as_str()) {
            errors.push(RegistryError::DuplicateName(name.clone()));
        }
        if !["GET", "POST", "PUT", "PATCH", "DELETE"].contains(&command.method.as_str()) {
            errors.push(RegistryError::InvalidMethod(name.clone(), command.method.clone()));
        }
        if !command.path.starts_with("/api/") {
            errors.push(RegistryError::InvalidPath(name.clone(), command.path.clone()));
        }
        let shape = route_shape(&command.path);
        if let Some((_, _, other)) = routes
            .iter()
            .find(|(method, path, _)| *method == command.method && *path == shape)
        {
            errors.push(RegistryError::DuplicateRoute((*other).to_owned(), name.clone()));
        }
        routes.push((&command.method, shape, name));
        errors.extend(check_schema(command));
        if command.bundle != CORE && !bundles.contains(&command.bundle.as_str()) {
            errors.push(RegistryError::UnknownBundle(name.clone(), command.bundle.clone()));
        }
    }
    errors
}

fn check_schema(command: &CommandSpec) -> Vec<RegistryError> {
    let schema = &command.input_schema;
    if schema.get("type").and_then(Value::as_str) != Some("object") {
        return vec![RegistryError::InvalidSchema(command.name.clone())];
    }
    let required: Vec<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let properties = schema.get("properties").and_then(Value::as_object);
    let params = path_params(&command.path);
    let mut errors: Vec<RegistryError> = params
        .iter()
        .filter(|param| !required.contains(param) || properties.is_none_or(|props| !props.contains_key(**param)))
        .map(|param| RegistryError::PathParameterNotInSchema(command.name.clone(), (*param).to_owned()))
        .collect();
    if properties.is_some_and(|props| props.contains_key(SPACE)) && !params.contains(&SPACE) {
        errors.push(RegistryError::SpaceOutsidePath(command.name.clone()));
    }
    errors.extend(
        properties
            .into_iter()
            .flatten()
            .filter(|(_, property)| !is_typed(property))
            .map(|(key, _)| RegistryError::UntypedProperty(command.name.clone(), key.clone())),
    );
    errors.extend(
        schema_problems(schema)
            .into_iter()
            .map(|problem| RegistryError::UnenforcedSchema(command.name.clone(), problem)),
    );
    errors
}

/// Whether `property` declares its JSON type: `"type"` is one type name or
/// a non-empty list of them.
fn is_typed(property: &Value) -> bool {
    const TYPES: [&str; 7] = ["string", "integer", "number", "boolean", "object", "array", "null"];
    let known = |name: &Value| name.as_str().is_some_and(|name| TYPES.contains(&name));
    match property.get("type") {
        Some(Value::Array(names)) => !names.is_empty() && names.iter().all(known),
        Some(name) => known(name),
        None => false,
    }
}

fn name_is_valid(name: &str) -> bool {
    (3..=64).contains(&name.len())
        && name.contains('.')
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'.')
}

/// The `{param}` names of a path, in order.
#[must_use]
pub fn path_params(path: &str) -> Vec<&str> {
    path.split('/')
        .filter_map(|segment| segment.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')))
        .collect()
}

/// A path with every placeholder replaced by `{}`, so `/a/{x}` and `/a/{y}`
/// count as the same route.
#[must_use]
pub fn route_shape(path: &str) -> String {
    path.split('/')
        .map(|segment| {
            if segment.starts_with('{') && segment.ends_with('}') {
                "{}"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// Builds a command's input from a REST request: the JSON body (or the query
/// for GET and DELETE) plus the path parameters. A path parameter made of
/// digits becomes a number, as the input schema declares ids. A body field
/// that names a path parameter must agree with it.
///
/// # Errors
///
/// A message for `422` when the body is not an object or contradicts the
/// path.
pub fn rest_input(path_params: &[(String, String)], body: Option<Value>) -> Result<Map<String, Value>, String> {
    let mut input = match body {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(input)) => input,
        Some(_) => return Err("the request body must be a JSON object".to_owned()),
    };
    for (name, raw) in path_params {
        let value = scalar(raw);
        match input.get(name) {
            Some(given) if *given != value => {
                return Err(format!("`{name}` in the body does not match the path"));
            }
            _ => {
                input.insert(name.clone(), value);
            }
        }
    }
    Ok(input)
}

/// The input of a GET or DELETE request: the query pairs, a later pair
/// wins; digits become numbers as in [`rest_input`].
#[must_use]
pub fn query_input(query: &str) -> Value {
    Value::Object(
        parse_query(query)
            .into_iter()
            .map(|(name, raw)| {
                let value = scalar(&raw);
                (name, value)
            })
            .collect(),
    )
}

fn scalar(raw: &str) -> Value {
    raw.parse::<u64>()
        .map_or_else(|_| Value::String(raw.to_owned()), Value::from)
}

/// Splits a query string into decoded pairs (`+` is a space, `%XX` a byte);
/// pairs that do not decode to UTF-8 are dropped.
#[must_use]
pub fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .filter_map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            Some((percent_decode(name)?, percent_decode(value)?))
        })
        .collect()
}

fn percent_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        match byte {
            b'+' => bytes.push(b' '),
            b'%' if tail.len() >= 2 => {
                let hex = std::str::from_utf8(&tail[..2]).ok()?;
                bytes.push(u8::from_str_radix(hex, 16).ok()?);
                rest = &tail[2..];
                continue;
            }
            b'%' => return None,
            _ => bytes.push(byte),
        }
        rest = tail;
    }
    String::from_utf8(bytes).ok()
}

/// The field that names a space. A space-scoped command has it as path
/// parameter `{space_id}` (checked by [`check`]), so it is never optional
/// and a space switch cannot be passed by leaving it out; the command must
/// check that the resource it touches lies in that space (else `404`).
pub const SPACE: &str = "space_id";

/// The space of a command declared [`SpaceSource::Path`]: the input field
/// `space_id`, if it is a number.
#[must_use]
pub fn space_of(input: &Map<String, Value>) -> Option<u64> {
    input.get(SPACE).and_then(Value::as_u64)
}

/// REST routes under `/api/` that no command backs: each of them is an
/// action that MCP cannot reach (parity gap). `routes` are (method, path)
/// pairs as the router lists them; `HEAD` routes are ignored.
#[must_use]
pub fn parity_gaps(routes: &[(String, String)], commands: &[CommandSpec]) -> Vec<(String, String)> {
    let backed: BTreeSet<(&str, String)> = commands
        .iter()
        .map(|command| (command.method.as_str(), route_shape(&command.path)))
        .collect();
    routes
        .iter()
        .filter(|(method, path)| method != "HEAD" && path.starts_with("/api/"))
        .filter(|(method, path)| !backed.contains(&(method.as_str(), route_shape(path))))
        .cloned()
        .collect()
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
