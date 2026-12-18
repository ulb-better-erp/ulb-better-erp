//! A unit flagged "möglicherweise V4" (#116) is hidden everywhere (#600).
//!
//! `crate::org::hidden_by_flag` hides a flagged unit and its whole subtree
//! from every account without the review key. Hidden means hidden: for such
//! an account the unit must be indistinguishable from a unit id that does
//! not exist, at every command, over REST and MCP; the roles, assignments
//! and shares of a hidden unit and the spaces of a hidden team are hidden
//! with it. The reviewer keeps seeing everything.
//!
//! The fields are enumerated from the registry, not listed by hand: every
//! input field whose name or description speaks of a unit, a team or a
//! space is classified below (it holds a unit id, addresses an object of a
//! unit, or holds no unit, with the reason), so a new command with such a
//! field fails `every_org_unit_field_is_classified` until it is covered.

use std::collections::{BTreeMap, BTreeSet};

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember, OrgUnitShare};
use app::registry::{Command, Method};
use app::roles::{Role, RoleAssignment, RolePermission};
use app::spaces::Space;
use app::v4_flags::REVIEW;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_core::InformationClass;

mod doors;

/// Input fields (path parameters or properties) that hold the id of an
/// organisation unit.
const ORG_FIELDS: &[&str] = &[
    "from_unit_id",
    "org_unit",
    "org_unit_id",
    "owner_unit_id",
    "parent_id",
    "team_id",
    "to_unit_id",
    "unit_id",
];

/// Input fields that address an object belonging to a unit: a hidden unit's
/// object must answer like an object that does not exist.
const OBJECT_FIELDS: &[(&str, Object)] = &[
    ("assignment", Object::Assignment),
    ("org_unit_share", Object::Share),
    ("role", Object::Role),
    ("space", Object::Space),
    ("space_id", Object::Space),
    ("to_space_id", Object::Space),
];

/// Object fields of one command that carry unit ids inside (a map of
/// values): the command, the field and how the unit id goes in.
const NESTED_ORG_FIELDS: &[(&str, &str, Nested)] = &[
    ("software_catalog.meta.update", "values", Nested::OwningUnit),
    ("software_catalog.meta.update", "values", Nested::StakeholderUnit),
];

/// Fields whose name or description speaks of a unit, team or space but
/// that hold no unit and address no object of one, with the reason.
const NOT_ORG_FIELDS: &[(&str, &str)] = &[
    (
        "key",
        "a BI dataset key; its description names a team only in an example key",
    ),
    ("unit", "the unit of measure of a key result, free text"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Object {
    /// A role assignment at the unit.
    Assignment,
    /// A share between the unit and another one; both directions are tried.
    Share,
    /// A role owned by the unit.
    Role,
    /// The space of a team in the unit's subtree.
    Space,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Nested {
    OwningUnit,
    StakeholderUnit,
}

impl Nested {
    fn value(self, unit: u64) -> Value {
        match self {
            Self::OwningUnit => json!({ "owning_unit": unit }),
            Self::StakeholderUnit => json!({ "stakeholders": [{ "unit": unit, "role": "Fachverantwortung" }] }),
        }
    }
}

fn object_of(field: &str) -> Option<Object> {
    OBJECT_FIELDS
        .iter()
        .find(|(name, _)| *name == field)
        .map(|(_, object)| *object)
}

/// Every input field of `command`: path parameters and schema properties,
/// with the property's schema (`Null` for a path parameter without one).
fn fields_of(command: &Command) -> BTreeMap<String, Value> {
    let schema = (command.input_schema)();
    let mut fields: BTreeMap<String, Value> = schema["properties"]
        .as_object()
        .map(|properties| properties.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    for param in ulb_core::registry::path_params(command.path) {
        fields.entry(param.to_owned()).or_insert(Value::Null);
    }
    fields
}

/// Whether a field must be classified: its name speaks of a unit, team or
/// space, or its description of a unit id or a team.
fn speaks_of_units(name: &str, schema: &Value) -> bool {
    let description = schema["description"].as_str().unwrap_or_default().to_lowercase();
    name.contains("unit")
        || name.contains("team")
        || name.split('_').any(|part| part == "space")
        || name == "parent_id"
        || description.contains("unit id")
        || description.contains("unit's id")
        || description.contains("organisation unit")
        || description.contains("team")
}

/// Every field that speaks of a unit is classified, so the tests below
/// reach every field a new command adds.
#[test]
fn every_org_unit_field_is_classified() {
    let mut problems = Vec::new();
    let mut used: BTreeSet<&str> = BTreeSet::new();
    for command in app::registry::commands() {
        for (field, schema) in fields_of(command) {
            if !speaks_of_units(&field, &schema) {
                continue;
            }
            let org = ORG_FIELDS.contains(&field.as_str());
            let object = object_of(&field).is_some();
            let nested = NESTED_ORG_FIELDS
                .iter()
                .any(|(name, nested, _)| *name == command.name && *nested == field);
            let not = NOT_ORG_FIELDS.iter().any(|(name, _)| *name == field);
            let classes = [org, object, nested, not].iter().filter(|class| **class).count();
            if classes == 0 {
                problems.push(format!(
                    "{} {}: field `{field}` speaks of a unit, team or space; add it to ORG_FIELDS, OBJECT_FIELDS or NESTED_ORG_FIELDS (and so to the hidden-unit tests), or to NOT_ORG_FIELDS with the reason",
                    command.name, command.path
                ));
            } else if classes > 1 && !(nested && !org && !object && !not) {
                problems.push(format!(
                    "{}: field `{field}` is classified more than once",
                    command.name
                ));
            }
            used.insert(command.name);
        }
    }
    for (name, reason) in NOT_ORG_FIELDS {
        if reason.trim().is_empty() {
            problems.push(format!("NOT_ORG_FIELDS: `{name}` has no reason"));
        }
    }
    for (command, field, _) in NESTED_ORG_FIELDS {
        match app::registry::command(command) {
            Some(found) if fields_of(found).contains_key(*field) => {}
            _ => problems.push(format!(
                "NESTED_ORG_FIELDS names {command}.{field}, which is no registered field"
            )),
        }
    }
    let every: BTreeSet<String> = app::registry::commands()
        .into_iter()
        .flat_map(|command| fields_of(command).into_keys())
        .collect();
    for name in ORG_FIELDS
        .iter()
        .chain(OBJECT_FIELDS.iter().map(|(name, _)| name))
        .chain(NOT_ORG_FIELDS.iter().map(|(name, _)| name))
    {
        if !every.contains(*name) {
            problems.push(format!("`{name}` is classified but no command has such a field"));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

// ---------------------------------------------------------------------------
// The demo organisation, a flagged unit and who looks at it.
// ---------------------------------------------------------------------------

/// A number no unit, role, share or space has.
const ABSENT: u64 = 999_999_999;

fn password_file(name: &str) -> String {
    let path = std::env::temp_dir().join(format!("ulb-hidden-units-{name}-{}", std::process::id()));
    // Built at run time: a literal password reads as a hard-coded secret to CodeQL.
    std::fs::write(&path, format!("demo-{}-{}", std::process::id(), laravel::now())).unwrap();
    path.to_string_lossy().into_owned()
}

/// The demo data with a unit `hidden` that will be flagged and the accounts
/// that look at it.
struct World {
    root: u64,
    /// The unit that is flagged: not the root, with a team below it that
    /// has a space.
    hidden: u64,
    /// A team below `hidden` with a space.
    below: u64,
    /// The space of `below`.
    hidden_space: u64,
    /// A team outside `hidden` with a space, which both callers belong to.
    visible: u64,
    visible_space: u64,
    /// The kind of a team, for scratch units.
    team_kind: u64,
    /// A role at the root without the review key, which callers may assign.
    plain_role: u64,
    /// A member of `below` without any role and without the review key.
    normal: User,
    /// An account with every key of the catalogue but the review key, on
    /// the root.
    manager: User,
    /// Kind, namespace and name of a software catalog entity, for the path
    /// of the commands that address one.
    entity: Map<String, Value>,
}

async fn world(app: &Application, test: &str) -> World {
    let file = password_file(test);
    app.command_args(["demo:seed", "--password-file", &file])
        .await
        .assert_successful();
    std::fs::remove_file(&file).unwrap();
    let tree = app::org::load_tree().await.unwrap();
    let root = tree.root().expect("demo organisation");
    let units = OrgUnit::all().await.unwrap();
    let kinds = OrgUnitKind::all().await.unwrap();
    let isolated = |unit: u64| {
        let kind = units.iter().find(|u| u.id == unit).map(|u| u.kind_id);
        kinds.iter().any(|k| Some(k.id) == kind && k.isolated)
    };
    let team_kind = kinds
        .iter()
        .find(|kind| kind.owns_services && !kind.isolated)
        .expect("a level that owns services")
        .id;

    // A space whose team lies below a unit that is neither the root nor an
    // institute: that unit is flagged, so a descendant is covered too.
    let mut found = None;
    for space in Space::query().order_by(Space::id).get().await.unwrap() {
        let parent = units.iter().find(|u| u.id == space.team_id).and_then(|u| u.parent_id);
        if let Some(parent) = parent
            && parent != root
            && !isolated(parent)
        {
            found = Some((parent, space.team_id, space.id));
            break;
        }
    }
    let (hidden, below, hidden_space) = found.expect("a demo space whose team lies below a unit other than the root");

    let mut normal = None;
    for member in OrgUnitMember::query()
        .filter(OrgUnitMember::org_unit_id.eq(below))
        .get()
        .await
        .unwrap()
    {
        let roles = RoleAssignment::query()
            .filter(RoleAssignment::user_id.eq(member.user_id))
            .get()
            .await
            .unwrap();
        if roles.is_empty() {
            normal = User::find(member.user_id).await.unwrap();
            break;
        }
    }
    let normal = normal.expect("a demo member of the team without roles");

    let visible = create!(OrgUnit {
        parent_id: Some(root),
        kind_id: team_kind,
        name: "Sichtbares Team (Test)"
    })
    .await
    .unwrap();
    let visible_space = app::spaces::create_space(visible.id, "Sichtbarer Raum (Test)", InformationClass::V2)
        .await
        .unwrap();

    let all_but_review = create!(Role {
        org_unit_id: root,
        name: "Alles außer Prüfung (Test)"
    })
    .await
    .unwrap();
    for entry in app::roles::permissions() {
        if entry.key != REVIEW {
            create!(RolePermission {
                role_id: all_but_review.id,
                permission: entry.key
            })
            .await
            .unwrap();
        }
    }
    let plain_role = create!(Role {
        org_unit_id: root,
        name: "Schlichte Rolle (Test)"
    })
    .await
    .unwrap();
    create!(RolePermission {
        role_id: plain_role.id,
        permission: "wiki.edit"
    })
    .await
    .unwrap();

    let manager = User::factory().create().await.unwrap();
    for unit in [root, visible.id] {
        create!(OrgUnitMember {
            org_unit_id: unit,
            user_id: manager.id
        })
        .await
        .unwrap();
    }
    create!(RoleAssignment {
        role_id: all_but_review.id,
        user_id: manager.id,
        org_unit_id: root
    })
    .await
    .unwrap();
    create!(OrgUnitMember {
        org_unit_id: visible.id,
        user_id: normal.id
    })
    .await
    .unwrap();
    assert!(!app::v4_flags::is_reviewer(manager.id).await.unwrap());
    assert!(!app::v4_flags::is_reviewer(normal.id).await.unwrap());
    let index = app::registry::command("software_catalog.index").expect("registered");
    let (status, listing) = doors::rest(app, &manager, index, &json!({})).await;
    assert_eq!(status, 200, "{listing}");
    let first = &listing["entities"][0];
    let entity: Map<String, Value> = ["kind", "namespace", "name"]
        .iter()
        .map(|part| ((*part).to_owned(), first[*part].clone()))
        .collect();
    assert!(
        entity.values().all(Value::is_string),
        "a demo catalog entity: {listing}"
    );

    World {
        root,
        hidden,
        below,
        hidden_space,
        visible: visible.id,
        visible_space: visible_space.id,
        team_kind,
        plain_role: plain_role.id,
        normal,
        manager,
        entity,
    }
}

/// A fresh account like the manager with the review key on the root.
async fn reviewer(world: &World) -> User {
    let reviewer = User::factory().create().await.unwrap();
    for unit in [world.root, world.visible] {
        create!(OrgUnitMember {
            org_unit_id: unit,
            user_id: reviewer.id
        })
        .await
        .unwrap();
    }
    for role in RoleAssignment::query()
        .filter(RoleAssignment::user_id.eq(world.manager.id))
        .get()
        .await
        .unwrap()
    {
        create!(RoleAssignment {
            role_id: role.role_id,
            user_id: reviewer.id,
            org_unit_id: role.org_unit_id
        })
        .await
        .unwrap();
    }
    let review = create!(Role {
        org_unit_id: world.root,
        name: "Prüfung V4 (Test)"
    })
    .await
    .unwrap();
    create!(RolePermission {
        role_id: review.id,
        permission: REVIEW
    })
    .await
    .unwrap();
    create!(RoleAssignment {
        role_id: review.id,
        user_id: reviewer.id,
        org_unit_id: world.root
    })
    .await
    .unwrap();
    assert!(app::v4_flags::is_reviewer(reviewer.id).await.unwrap());
    reviewer
}

/// Objects of the hidden unit, created afresh for every call, so a call
/// that deletes one (a leak) does not change what the next call finds.
struct Fixtures {
    role: u64,
    assignment: u64,
    share_from: u64,
    share_to: u64,
}

async fn fixtures(world: &World, counter: &mut u64) -> Fixtures {
    *counter += 1;
    let role = create!(Role {
        org_unit_id: world.hidden,
        name: format!("Rolle der verborgenen Einheit {counter} (Test)")
    })
    .await
    .unwrap();
    create!(RolePermission {
        role_id: role.id,
        permission: "wiki.edit"
    })
    .await
    .unwrap();
    let assignment = create!(RoleAssignment {
        role_id: role.id,
        user_id: world.normal.id,
        org_unit_id: world.hidden
    })
    .await
    .unwrap();
    let other = scratch(world, counter).await;
    let share_from = create!(OrgUnitShare {
        from_unit_id: world.hidden,
        to_unit_id: other
    })
    .await
    .unwrap();
    let share_to = create!(OrgUnitShare {
        from_unit_id: other,
        to_unit_id: world.hidden
    })
    .await
    .unwrap();
    Fixtures {
        role: role.id,
        assignment: assignment.id,
        share_from: share_from.id,
        share_to: share_to.id,
    }
}

/// A fresh visible team outside the hidden unit, for the unit fields not
/// under test: a call that leaks may move or change it, so it is never
/// reused.
async fn scratch(world: &World, counter: &mut u64) -> u64 {
    *counter += 1;
    create!(OrgUnit {
        parent_id: Some(world.root),
        kind_id: world.team_kind,
        name: format!("Hilfsteam {counter} (Test)")
    })
    .await
    .unwrap()
    .id
}

async fn flag(app: &Application, world: &World) {
    let response = app
        .post("/api/v4-flags")
        .acting_as(&world.manager)
        .header("accept", "application/json")
        .json(json!({ "reference": format!("ORG-{}", world.hidden) }))
        .await;
    assert_eq!(
        response.status().as_u16(),
        201,
        "flag ORG-{}: {}",
        world.hidden,
        response.text()
    );
    let hidden = app::org::hidden_by_flag(world.manager.id).await.unwrap();
    assert!(
        hidden.contains(&world.hidden) && hidden.contains(&world.below),
        "{hidden:?}"
    );
}

/// Calls `command` over REST or MCP; waits out the write limit (60 writes a
/// minute per account) with the framework clock.
async fn call(app: &Application, user: &User, command: &Command, input: &Value, mcp: bool) -> (u16, Value) {
    loop {
        let (status, body) = if mcp {
            doors::tool(app, user, command, input).await
        } else {
            doors::rest(app, user, command, input).await
        };
        if status != 429 {
            return (status, body);
        }
        app.travel(61.seconds());
    }
}

/// A plausible value for a field not under test, from its name and schema:
/// one valid for the caller where the test knows one.
fn plausible(world: &World, name: &str, schema: &Value, counter: &mut u64, other_unit: u64) -> Value {
    *counter += 1;
    if ORG_FIELDS.contains(&name) {
        return json!(other_unit);
    }
    if object_of(name) == Some(Object::Space) {
        return json!(world.visible_space);
    }
    match name {
        "role_id" => return json!(world.plain_role),
        "user_id" | "user" => return json!(world.normal.id),
        "kind_id" => return json!(world.team_kind),
        "permissions" => return json!(["wiki.edit"]),
        "period" => return json!("2027"),
        _ => {}
    }
    if let Some(first) = schema["enum"].as_array().and_then(|values| values.first()) {
        return first.clone();
    }
    let kind = match &schema["type"] {
        Value::Array(kinds) => kinds
            .iter()
            .find(|kind| *kind != "null")
            .cloned()
            .unwrap_or(Value::Null),
        kind => kind.clone(),
    };
    match kind.as_str() {
        Some("integer" | "number") => json!(1),
        Some("boolean") => json!(false),
        Some("array") => json!([]),
        Some("object") => json!({}),
        _ if schema["pattern"].as_str().is_some_and(|p| p.starts_with("^[a-z")) => {
            json!(format!("probe{counter}"))
        }
        _ => json!(format!("Probe-{counter}")),
    }
}

/// The input for `command` with `field` set to `value` and every other
/// required field (and every path parameter) filled plausibly.
fn input_with(world: &World, command: &Command, field: &str, value: Value, counter: &mut u64, other: u64) -> Value {
    let schema = (command.input_schema)();
    let required: BTreeSet<String> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|name| name.as_str().map(ToOwned::to_owned))
        .collect();
    let params: BTreeSet<String> = ulb_core::registry::path_params(command.path)
        .into_iter()
        .map(ToOwned::to_owned)
        .collect();
    let mut input = Map::new();
    for (name, property) in fields_of(command) {
        if name == field || !(required.contains(&name) || params.contains(&name)) {
            continue;
        }
        if params.contains(&name)
            && let Some(part) = world.entity.get(&name)
        {
            input.insert(name.clone(), part.clone());
            continue;
        }
        input.insert(name.clone(), plausible(world, &name, &property, counter, other));
    }
    input.insert(field.to_owned(), value);
    Value::Object(input)
}

/// One way a command reaches the hidden unit: the field, the value naming
/// something of the hidden unit, and the value naming nothing.
struct Probe {
    field: String,
    what: String,
    hidden: Value,
    absent: Value,
}

/// The probes of `command`: one per org field and value of the hidden
/// subtree, one per object field and object of the hidden unit.
fn probes(world: &World, command: &Command, fixtures: &Fixtures) -> Vec<Probe> {
    let mut probes = Vec::new();
    for field in fields_of(command).into_keys() {
        if ORG_FIELDS.contains(&field.as_str()) {
            for (what, unit) in [("the flagged unit", world.hidden), ("a team below it", world.below)] {
                probes.push(Probe {
                    field: field.clone(),
                    what: format!("{what} ({unit})"),
                    hidden: json!(unit),
                    absent: json!(ABSENT),
                });
            }
        }
        for (name, nested_field, nested) in NESTED_ORG_FIELDS {
            if *name == command.name && *nested_field == field {
                probes.push(Probe {
                    field: format!("{field} ({nested:?})"),
                    what: format!("the flagged unit ({})", world.hidden),
                    hidden: nested.value(world.hidden),
                    absent: nested.value(ABSENT),
                });
            }
        }
        let objects: Vec<(String, u64)> = match object_of(&field) {
            Some(Object::Assignment) => vec![("an assignment at the flagged unit".into(), fixtures.assignment)],
            Some(Object::Role) => vec![("a role of the flagged unit".into(), fixtures.role)],
            Some(Object::Share) => vec![
                ("a share from the flagged unit".into(), fixtures.share_from),
                ("a share to the flagged unit".into(), fixtures.share_to),
            ],
            Some(Object::Space) => vec![("the space of a team below the flagged unit".into(), world.hidden_space)],
            None => Vec::new(),
        };
        for (what, id) in objects {
            probes.push(Probe {
                field: field.clone(),
                what: format!("{what} ({id})"),
                hidden: json!(id),
                absent: json!(ABSENT),
            });
        }
    }
    probes
}

/// A field `nested` that holds a map: the probe replaces it whole; its
/// name in the input is the plain field name.
fn input_field(probe: &Probe) -> &str {
    probe.field.split(' ').next().unwrap_or(&probe.field)
}

/// For an account without the review key, every field that names a hidden
/// unit, or an object of one, answers exactly like an id that does not
/// exist, over REST and MCP, for an account without rights and for one
/// with every managing right.
#[laravel::test]
async fn a_hidden_unit_answers_like_an_unknown_one_at_every_field(app: Application) {
    let world = world(&app, "every-field").await;
    flag(&app, &world).await;
    let mut counter = 0;
    let mut mismatches: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut probed = 0usize;
    for (who, user) in [("normal account", &world.normal), ("managing account", &world.manager)] {
        for command in app::registry::commands() {
            let shape = fixtures(&world, &mut counter).await;
            for probe in probes(&world, command, &shape) {
                let field = input_field(&probe);
                for mcp in [false, true] {
                    let door = if mcp { "MCP" } else { "REST" };
                    // The absent id first: a call that leaks may change data.
                    let other = scratch(&world, &mut counter).await;
                    let absent = input_with(&world, command, field, probe.absent.clone(), &mut counter, other);
                    let (expected, _) = call(&app, user, command, &absent, mcp).await;
                    let fresh = fixtures(&world, &mut counter).await;
                    let hidden_value = refresh(&probe, &shape, &fresh);
                    let other = scratch(&world, &mut counter).await;
                    let hidden = input_with(&world, command, field, hidden_value, &mut counter, other);
                    let (status, body) = call(&app, user, command, &hidden, mcp).await;
                    probed += 1;
                    if status != expected {
                        mismatches
                            .entry(format!("{who}: {} `{}` = {}", command.name, probe.field, probe.what))
                            .or_default()
                            .push(format!("{door} {status} (absent id {expected}): {}", short(&body)));
                    }
                }
            }
        }
    }
    assert!(
        probed > 100,
        "only {probed} probes ran: the registry walk found too few fields"
    );
    let report: Vec<String> = mismatches
        .iter()
        .map(|(probe, doors)| format!("{probe}: {}", doors.join("; ")))
        .collect();
    assert!(
        report.is_empty(),
        "{} probes answer otherwise than for an absent id:\n{report:#?}",
        report.len()
    );
}

/// The hidden value of `probe` for the fixtures made just before the call
/// (`fresh`) instead of the ones the probe was built from (`shape`).
fn refresh(probe: &Probe, shape: &Fixtures, fresh: &Fixtures) -> Value {
    let pairs = [
        (shape.role, fresh.role),
        (shape.assignment, fresh.assignment),
        (shape.share_from, fresh.share_from),
        (shape.share_to, fresh.share_to),
    ];
    if object_of(input_field(probe)).is_some_and(|object| object != Object::Space)
        && let Some(id) = probe.hidden.as_u64()
        && let Some((_, fresh)) = pairs.iter().find(|(old, _)| *old == id)
    {
        return json!(fresh);
    }
    probe.hidden.clone()
}

/// The start of a body, for a failure message.
fn short(body: &Value) -> String {
    let text = body.to_string();
    text.chars().take(90).collect()
}

// ---------------------------------------------------------------------------
// Read commands
// ---------------------------------------------------------------------------

/// Output keys that hold a unit id.
const ORG_OUTPUT_KEYS: &[&str] = &[
    "from_unit_id",
    "org_unit_id",
    "owner_unit_id",
    "owning_unit",
    "parent_id",
    "team_id",
    "to_unit_id",
    "unit_id",
];

/// Output keys whose object's `id` is a unit id.
const ORG_OUTPUT_OBJECTS: &[&str] = &["org_unit", "team", "unit"];

/// What a hidden unit leaves visible: its id and its subtree's, their names
/// and the names of their spaces.
struct Hidden {
    units: BTreeSet<u64>,
    names: BTreeSet<String>,
}

async fn hidden_things(world: &World) -> Hidden {
    let units = OrgUnit::all().await.unwrap();
    let parents: BTreeMap<u64, Option<u64>> = units.iter().map(|unit| (unit.id, unit.parent_id)).collect();
    let below = |id: u64| {
        let mut current = Some(id);
        for _ in 0..=parents.len() {
            let Some(unit) = current else { return false };
            if unit == world.hidden {
                return true;
            }
            current = parents.get(&unit).copied().flatten();
        }
        false
    };
    let ids: BTreeSet<u64> = units.iter().map(|unit| unit.id).filter(|id| below(*id)).collect();
    let mut names: BTreeSet<String> = units
        .iter()
        .filter(|unit| ids.contains(&unit.id))
        .map(|unit| unit.name.clone())
        .collect();
    for space in Space::all().await.unwrap() {
        if ids.contains(&space.team_id) {
            names.insert(space.name);
        }
    }
    Hidden { units: ids, names }
}

/// Whether a string under `key` is the name of a unit or space (an
/// artifact's own title that happens to repeat one is not).
fn names_a_unit(key: &str) -> bool {
    key == "name" || ["unit", "team", "space", "owner"].iter().any(|word| key.contains(word))
}

/// Every place in `value` that shows a hidden unit, as a JSON path.
fn shows(value: &Value, hidden: &Hidden, path: &str, parent: Option<&str>, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let here = format!("{path}.{key}");
                let unit_key = ORG_OUTPUT_KEYS.contains(&key.as_str())
                    || (key == "id" && parent.is_some_and(|parent| ORG_OUTPUT_OBJECTS.contains(&parent)));
                if unit_key && child.as_u64().is_some_and(|id| hidden.units.contains(&id)) {
                    found.push(format!("{here} = {child}"));
                }
                shows(child, hidden, &here, Some(key), found);
            }
        }
        Value::Array(items) => {
            for (index, child) in items.iter().enumerate() {
                shows(child, hidden, &format!("{path}[{index}]"), parent, found);
            }
        }
        Value::String(text) if parent.is_some_and(names_a_unit) && hidden.names.contains(text) => {
            found.push(format!("{path} = {text:?}"));
        }
        _ => {}
    }
}

/// The inputs a read command is scanned with: none, or the visible space,
/// and once with each org field set to the hidden unit; `None` for a read
/// command that addresses some other object.
fn read_inputs(world: &World, command: &Command, query: &str, counter: &mut u64) -> Option<Vec<(String, Value)>> {
    let params = ulb_core::registry::path_params(command.path);
    let fields = fields_of(command);
    let schema = (command.input_schema)();
    let required: BTreeSet<&str> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut base = Map::new();
    let mut org_path = false;
    for param in &params {
        if *param == "space_id" {
            base.insert((*param).to_owned(), json!(world.visible_space));
        } else if ORG_FIELDS.contains(param) {
            org_path = true;
        } else {
            return None;
        }
    }
    for (name, property) in &fields {
        if required.contains(name.as_str()) && !base.contains_key(name) && !ORG_FIELDS.contains(&name.as_str()) {
            let value = if name == "q" {
                json!(query)
            } else {
                plausible(world, name, property, counter, world.visible)
            };
            base.insert(name.clone(), value);
        }
    }
    let mut inputs = Vec::new();
    if !org_path {
        inputs.push(("no filter".to_owned(), Value::Object(base.clone())));
    }
    for name in fields.keys() {
        if ORG_FIELDS.contains(&name.as_str()) {
            let mut input = base.clone();
            for other in &params {
                if ORG_FIELDS.contains(other) && other != name {
                    input.insert((*other).to_owned(), json!(world.visible));
                }
            }
            input.insert(name.clone(), json!(world.hidden));
            inputs.push((format!("{name} = flagged unit"), Value::Object(input)));
        }
    }
    Some(inputs)
}

/// `text` as a query value: every byte but letters and digits encoded.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// What every read command (REST) shows of the hidden unit to `user`: per
/// command and input, the places in its answer. `only` limits the commands.
async fn scan(
    app: &Application,
    user: &User,
    world: &World,
    hidden: &Hidden,
    only: Option<&[&str]>,
) -> BTreeMap<String, Vec<String>> {
    let name = OrgUnit::find(world.hidden)
        .await
        .unwrap()
        .expect("the flagged unit")
        .name;
    let query = encoded(&name);
    let mut counter = 0;
    let mut seen = BTreeMap::new();
    for command in app::registry::commands() {
        if command.method != Method::Get || only.is_some_and(|only| !only.contains(&command.name)) {
            continue;
        }
        let Some(inputs) = read_inputs(world, command, &query, &mut counter) else {
            continue;
        };
        for (variant, input) in inputs {
            let (status, body) = call(app, user, command, &input, false).await;
            let mut found = Vec::new();
            shows(&body, hidden, "$", None, &mut found);
            if !found.is_empty() {
                found.truncate(5);
                seen.insert(format!("{} ({variant}, {status})", command.name), found);
            }
        }
    }
    seen
}

/// The commands that must show the hidden unit to the managing account
/// before the flag and to the reviewer after it, so the scan proves
/// something.
const MUST_SHOW: &[&str] = &["core.roles.index", "org.shares.index", "spaces.index"];

fn shown_by(seen: &BTreeMap<String, Vec<String>>, command: &str) -> bool {
    seen.keys().any(|key| key.split(' ').next() == Some(command))
}

/// After the flag no read command shows the hidden unit, its subtree, their
/// names or the names of their spaces to an account without the review key,
/// with or without managing rights; the reviewer still sees them.
#[laravel::test]
async fn no_read_command_shows_a_hidden_unit(app: Application) {
    let world = world(&app, "read").await;
    let mut counter = 0;
    fixtures(&world, &mut counter).await;
    let hidden = hidden_things(&world).await;
    let reviewer = reviewer(&world).await;

    let before = scan(&app, &world.manager, &world, &hidden, None).await;
    for command in MUST_SHOW {
        assert!(
            shown_by(&before, command),
            "before the flag, {command} must show the unit {} to the managing account; it showed: {before:#?}",
            world.hidden
        );
    }

    flag(&app, &world).await;
    let mut failures = Vec::new();
    for (who, user) in [("normal account", &world.normal), ("managing account", &world.manager)] {
        for (command, places) in scan(&app, user, &world, &hidden, None).await {
            failures.push(format!("{who}: {command} shows {places:?}"));
        }
    }
    let reviewed = scan(&app, &reviewer, &world, &hidden, Some(MUST_SHOW)).await;
    for command in MUST_SHOW {
        if !shown_by(&reviewed, command) {
            failures.push(format!("reviewer: {command} no longer shows the flagged unit"));
        }
    }
    assert!(failures.is_empty(), "{} leaks:\n{failures:#?}", failures.len());
}
