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

use app::bundles::gitlab_sync::models::GitLabGroupLink;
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
mod fake_gitlab;
mod parts;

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
    ("role_id", Object::Role),
    ("space", Object::Space),
    ("space_id", Object::Space),
    ("to_space_id", Object::Space),
    ("in_space", Object::Space),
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
    let params = ulb_core::registry::path_params(command.path);
    for field in fields_of(command).into_keys() {
        if ORG_FIELDS.contains(&field.as_str()) {
            for (what, unit) in [("the flagged unit", world.hidden), ("a team below it", world.below)] {
                probes.push(Probe {
                    field: field.clone(),
                    what: format!("{what} ({unit})"),
                    hidden: json!(unit),
                    absent: json!(ABSENT),
                });
                // In a body the id may come as a numeric string ("12"): a
                // hidden one must still answer like an unknown one, also
                // when the command turns the string away (a path parameter
                // is text either way).
                if !params.contains(&field.as_str()) {
                    probes.push(Probe {
                        field: format!("{field} (as string)"),
                        what: format!("{what} ({unit})"),
                        hidden: json!(unit.to_string()),
                        absent: json!(ABSENT.to_string()),
                    });
                }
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
/// with every managing right. The walk over the commands runs in
/// [`FIELD_PARTS`] parts per account, each a test of its own.
#[laravel::test]
async fn a_hidden_unit_answers_like_an_unknown_one_at_every_field(app: Application) {
    probe_every_field(&app, Caller::Normal, 0).await;
}

#[laravel::test]
async fn a_hidden_unit_answers_like_an_unknown_one_at_every_field_part_2(app: Application) {
    probe_every_field(&app, Caller::Normal, 1).await;
}

#[laravel::test]
async fn a_hidden_unit_answers_like_an_unknown_one_at_every_field_part_3(app: Application) {
    probe_every_field(&app, Caller::Normal, 2).await;
}

#[laravel::test]
async fn a_hidden_unit_answers_like_an_unknown_one_at_every_field_part_4(app: Application) {
    probe_every_field(&app, Caller::Normal, 3).await;
}

#[laravel::test]
async fn a_hidden_unit_answers_a_manager_like_an_unknown_one_at_every_field(app: Application) {
    probe_every_field(&app, Caller::Manager, 0).await;
}

#[laravel::test]
async fn a_hidden_unit_answers_a_manager_like_an_unknown_one_at_every_field_part_2(app: Application) {
    probe_every_field(&app, Caller::Manager, 1).await;
}

#[laravel::test]
async fn a_hidden_unit_answers_a_manager_like_an_unknown_one_at_every_field_part_3(app: Application) {
    probe_every_field(&app, Caller::Manager, 2).await;
}

#[laravel::test]
async fn a_hidden_unit_answers_a_manager_like_an_unknown_one_at_every_field_part_4(app: Application) {
    probe_every_field(&app, Caller::Manager, 3).await;
}

/// The parts of the walk over every field, per account.
const FIELD_PARTS: usize = 4;

#[test]
fn every_part_of_the_field_walk_is_a_test() {
    let source = include_str!("hidden_org_units.rs");
    parts::assert_every_part_runs(source, "probe_every_field(&app, Caller::Normal, ", FIELD_PARTS);
    parts::assert_every_part_runs(source, "probe_every_field(&app, Caller::Manager, ", FIELD_PARTS);
}

/// Who probes the fields.
#[derive(Debug, Clone, Copy)]
enum Caller {
    /// An account without rights.
    Normal,
    /// An account with every managing right.
    Manager,
}

async fn probe_every_field(app: &Application, caller: Caller, part: usize) {
    let world = world(app, &format!("every-field-{caller:?}-{part}")).await;
    flag(app, &world).await;
    let mut counter = 0;
    let mut mismatches: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut probed = 0usize;
    let (who, user) = match caller {
        Caller::Normal => ("normal account", &world.normal),
        Caller::Manager => ("managing account", &world.manager),
    };
    for command in parts::part_of(app::registry::commands(), part, FIELD_PARTS) {
        let shape = fixtures(&world, &mut counter).await;
        for probe in probes(&world, command, &shape) {
            let field = input_field(&probe);
            for mcp in [false, true] {
                let door = if mcp { "MCP" } else { "REST" };
                // The absent id first: a call that leaks may change data.
                let other = scratch(&world, &mut counter).await;
                let absent = input_with(&world, command, field, probe.absent.clone(), &mut counter, other);
                let (expected, expected_body) = call(app, user, command, &absent, mcp).await;
                let fresh = fixtures(&world, &mut counter).await;
                let hidden_value = refresh(&probe, &shape, &fresh);
                let other = scratch(&world, &mut counter).await;
                let hidden = input_with(&world, command, field, hidden_value, &mut counter, other);
                let (status, body) = call(app, user, command, &hidden, mcp).await;
                probed += 1;
                let key = format!("{who}: {} `{}` = {}", command.name, probe.field, probe.what);
                if status != expected {
                    mismatches
                        .entry(key)
                        .or_default()
                        .push(format!("{door} {status} (absent id {expected}): {}", short(&body)));
                } else if status >= 400 {
                    // The refusal itself must not tell them apart either:
                    // with every value in which the two inputs differ
                    // masked, the bodies are the same.
                    let (masked_absent, masked_hidden) = masked_pair(&absent, &expected_body, &hidden, &body);
                    if masked_absent != masked_hidden {
                        mismatches.entry(key).or_default().push(format!(
                            "{door} {status} body differs: hidden {} / absent {}",
                            cut(&masked_hidden),
                            cut(&masked_absent)
                        ));
                    }
                }
            }
        }
    }
    assert!(
        probed > 20,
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
    cut(&body.to_string())
}

fn cut(text: &str) -> String {
    text.chars().take(160).collect()
}

/// A leaf of an input as a body would echo it.
fn leaf_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The leaves in which two inputs differ, pairwise: the probe's two ids and
/// the plausible values made afresh for each call.
fn differing(left: &Value, right: &Value, out: &mut Vec<(String, String)>) {
    match (left, right) {
        (Value::Object(a), Value::Object(b)) => {
            for (key, value) in a {
                differing(value, b.get(key).unwrap_or(&Value::Null), out);
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (x, y) in a.iter().zip(b) {
                differing(x, y, out);
            }
        }
        _ if left != right => out.push((leaf_text(left), leaf_text(right))),
        _ => {}
    }
}

/// `text` with every occurrence of each of `values` that is not part of a
/// longer word or number replaced by a placeholder.
fn mask(text: &str, values: &[String]) -> String {
    let mut values: Vec<&String> = values.iter().filter(|value| !value.is_empty()).collect();
    values.sort_by_key(|value| std::cmp::Reverse(value.len()));
    let mut text = text.to_owned();
    for value in values {
        let mut out = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(at) = rest.find(value.as_str()) {
            let before = rest[..at].chars().next_back();
            let after = rest[at + value.len()..].chars().next();
            let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            out.push_str(&rest[..at]);
            if word(before) || word(after) {
                out.push_str(value);
            } else {
                out.push_str("<id>");
            }
            rest = &rest[at + value.len()..];
        }
        out.push_str(rest);
        text = out;
    }
    text
}

/// Both bodies with every value in which their inputs differ masked, the
/// values of either input in both bodies: a small id (such as `1`) may also
/// stand in an error text of both answers ("at least 1 entry").
fn masked_pair(absent: &Value, absent_body: &Value, hidden: &Value, hidden_body: &Value) -> (String, String) {
    let mut pairs = Vec::new();
    differing(absent, hidden, &mut pairs);
    let values: Vec<String> = pairs
        .into_iter()
        .flat_map(|(absent, hidden)| [absent, hidden])
        .collect();
    (
        mask(&absent_body.to_string(), &values),
        mask(&hidden_body.to_string(), &values),
    )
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
    "team_id",
    "to_unit_id",
    "unit_id",
];

/// Output keys that hold the id of the parent of the object they sit in, of
/// the object's own kind: a unit id only in an org unit (a GitLab group's
/// `parent_id` is a GitLab id, which may equal a unit id by chance).
const ORG_PARENT_KEYS: &[&str] = &["parent_id"];

/// Whether `map`, found under `parent`, is an org unit: a stored unit
/// carries its level (`kind_id`), and a unit nested in another object sits
/// under one of [`ORG_OUTPUT_OBJECTS`].
fn is_org_unit(map: &Map<String, Value>, parent: Option<&str>) -> bool {
    map.contains_key("kind_id") || parent.is_some_and(|parent| ORG_OUTPUT_OBJECTS.contains(&parent))
}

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
            // A party of either kind, such as a stakeholder: a unit by its id.
            if map.get("kind").and_then(Value::as_str) == Some("unit")
                && let Some(id) = map.get("id").and_then(Value::as_u64)
                && hidden.units.contains(&id)
            {
                found.push(format!("{path}.id = {id} (a unit)"));
            }
            for (key, child) in map {
                let here = format!("{path}.{key}");
                // A map of units by id, such as the names of the units a
                // view names.
                if parent.is_some_and(names_a_unit) && key.parse::<u64>().is_ok_and(|id| hidden.units.contains(&id)) {
                    found.push(format!("{here} (a unit id as key)"));
                }
                let unit_key = ORG_OUTPUT_KEYS.contains(&key.as_str())
                    || (ORG_PARENT_KEYS.contains(&key.as_str()) && is_org_unit(map, parent))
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

/// A `parent_id` is a unit id only in an org unit: the GitLab group linked
/// to a unit carries GitLab's own parent id, which may equal a hidden unit's
/// id by chance (a fresh database hands out small ids to both).
#[test]
fn a_parent_id_counts_as_a_unit_only_in_an_org_unit() {
    let hidden = Hidden {
        units: BTreeSet::from([5]),
        names: BTreeSet::new(),
    };
    let found = |value: Value| {
        let mut found = Vec::new();
        shows(&value, &hidden, "$", None, &mut found);
        found
    };
    let group = json!({ "department": { "unit_id": 7, "group": { "id": 9, "parent_id": 5, "name": "IT" } } });
    assert_eq!(found(group), Vec::<String>::new());
    let stored = json!([{ "id": 8, "parent_id": 5, "kind_id": 2, "name": "Team" }]);
    assert_eq!(found(stored), vec!["$[0].parent_id = 5"]);
    let nested = json!({ "unit": { "id": 8, "parent_id": 5 } });
    assert_eq!(found(nested), vec!["$.unit.parent_id = 5"]);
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
            // The catalog entity of the world, whose extra information names
            // the hidden unit; any other parameter addresses another object.
            base.insert((*param).to_owned(), world.entity.get(*param)?.clone());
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

/// The inputs a page is visited with, as paths: its catalog entity, the
/// visible space, and once with each org parameter set to the hidden unit;
/// `None` for a page that addresses some other object.
fn page_paths(world: &World, uri: &str) -> Option<Vec<(String, String)>> {
    let parts: Vec<&str> = uri.split('/').collect();
    let params: Vec<&str> = parts
        .iter()
        .filter_map(|part| part.strip_prefix('{').and_then(|part| part.strip_suffix('}')))
        .collect();
    let fill = |org: Option<&str>| -> Option<String> {
        let mut out = Vec::new();
        for part in &parts {
            let Some(param) = part.strip_prefix('{').and_then(|part| part.strip_suffix('}')) else {
                out.push((*part).to_owned());
                continue;
            };
            let value = if param == "space_id" {
                world.visible_space.to_string()
            } else if ORG_FIELDS.contains(&param) {
                if Some(param) == org {
                    world.hidden
                } else {
                    world.visible
                }
                .to_string()
            } else {
                world.entity.get(param)?.as_str()?.to_owned()
            };
            out.push(value);
        }
        Some(out.join("/"))
    };
    let org: Vec<&str> = params
        .iter()
        .copied()
        .filter(|param| ORG_FIELDS.contains(param))
        .collect();
    if org.is_empty() {
        return Some(vec![("no filter".to_owned(), fill(None)?)]);
    }
    org.iter()
        .map(|param| Some((format!("{param} = flagged unit"), fill(Some(param))?)))
        .collect()
}

/// The routes that answer with a page: `GET`, not the API, MCP or the
/// framework's own.
fn page_uris(app: &Application) -> Vec<String> {
    app.routes()
        .iter()
        .filter(|route| route.methods.iter().any(|method| method == "GET" || method == "ANY"))
        .map(|route| route.uri.clone())
        .filter(|uri| {
            !uri.starts_with("/api") && !uri.starts_with("/mcp") && !uri.starts_with("/_") && !uri.contains("{fallback")
        })
        .collect()
}

/// What every read command (REST) and every page shows of the hidden unit
/// to `user`: per command (or `page:<route>`) and input, the places in its
/// answer. `only` limits the commands and pages.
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
    let wanted = |name: &str| only.is_none_or(|only| only.contains(&name));
    for command in app::registry::commands() {
        if command.method != Method::Get || !wanted(command.name) {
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
                seen.insert(format!("{} ({variant}, {status})", command.name), found);
            }
        }
    }
    for uri in page_uris(app) {
        let page = format!("page:{uri}");
        if !wanted(&page) {
            continue;
        }
        let Some(paths) = page_paths(world, &uri) else {
            continue;
        };
        for (variant, path) in paths {
            let response = app.get(path.as_str()).acting_as(user).await;
            let html = response
                .header("content-type")
                .is_some_and(|kind| kind.starts_with("text/html"));
            if response.header("location").is_some() || !html {
                continue;
            }
            let status = response.status().as_u16();
            let props = Value::Object(response.assert_inertia().page().props.clone());
            let mut found = Vec::new();
            shows(&props, hidden, "$", None, &mut found);
            if !found.is_empty() {
                seen.insert(format!("{page} ({variant}, {status})"), found);
            }
        }
    }
    seen
}

/// The commands and pages that must show the hidden unit to the managing
/// account before the flag and to the reviewer after it, each at a place
/// whose path contains the given part, so the scan proves something: the
/// world's catalog entity names the unit as owning team and as stakeholder,
/// a GitLab group is linked to it, and the unit owns services.
const MUST_SHOW: &[(&str, &str)] = &[
    ("core.roles.index", ""),
    ("org.shares.index", ""),
    ("spaces.index", ""),
    ("software_catalog.show", "owning_unit"),
    ("software_catalog.show", "units."),
    ("software_catalog.show", "stakeholders"),
    ("page:/catalog/{kind}/{namespace}/{name}", "owning_unit"),
    ("page:/catalog/{kind}/{namespace}/{name}", "stakeholders"),
    ("gitlab_sync.structure", "unit_id"),
    ("page:/services", "owners"),
    // The team below the flagged unit names it as its parent.
    ("org.units.index", "parent_id"),
];

fn shown_by(seen: &BTreeMap<String, Vec<String>>, command: &str, part: &str) -> bool {
    seen.iter()
        .any(|(key, places)| key.split(' ').next() == Some(command) && places.iter().any(|place| place.contains(part)))
}

/// A fake GitLab of the test's own, for `gitlab_sync.structure`.
fn with_gitlab() -> Application {
    fake_gitlab::fresh(&["healthy"])
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

/// The world's catalog entity with `extra` added, as a command's input.
fn entity_input(world: &World, extra: &[(&str, Value)]) -> Value {
    let mut input = world.entity.clone();
    for (key, value) in extra {
        input.insert((*key).to_owned(), value.clone());
    }
    Value::Object(input)
}

/// The values of a `meta` view as a form sends them back: the values, and
/// the stakeholders the view names by id.
fn values_as_seen(meta: &Value) -> Map<String, Value> {
    let mut values = meta["values"].as_object().cloned().unwrap_or_default();
    let stakeholders: Vec<Value> = meta["stakeholders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let id = entry["party"]["id"].as_u64()?;
            let kind = entry["party"]["kind"].as_str()?;
            Some(json!({ kind: id, "role": entry["role"] }))
        })
        .collect();
    values.insert("stakeholders".to_owned(), Value::Array(stakeholders));
    values
}

const STAKEHOLDER_ROLE: &str = "Fachverantwortung";

/// Before the flag, the managing account makes the flagged unit the owning
/// team of the world's catalog entity and the team below it a stakeholder.
async fn store_hidden_meta(app: &Application, world: &World) {
    let (status, shown) = call(
        app,
        &world.manager,
        command("software_catalog.show"),
        &entity_input(world, &[]),
        false,
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    let mut values = values_as_seen(&shown["meta"]);
    values.insert("owning_unit".to_owned(), json!(world.hidden));
    if let Some(Value::Array(stakeholders)) = values.get_mut("stakeholders") {
        stakeholders.push(json!({ "unit": world.below, "role": STAKEHOLDER_ROLE }));
    }
    let input = entity_input(world, &[("values", Value::Object(values))]);
    let (status, body) = call(
        app,
        &world.manager,
        command("software_catalog.meta.update"),
        &input,
        false,
    )
    .await;
    assert_eq!(status, 200, "store the hidden units in the meta: {body}");
}

/// The flagged unit linked to the root group of the fake GitLab (the
/// department) and the team below it to a team group; links the demo made
/// for either unit or group go first (one link per unit and per group).
async fn link_hidden_groups(world: &World) {
    for link in GitLabGroupLink::all().await.unwrap() {
        if [world.hidden, world.below].contains(&link.org_unit_id) || [10, 11].contains(&link.group_id) {
            link.delete().await.unwrap();
        }
    }
    for (unit, group, path, level) in [
        (world.hidden, 10_u64, "ulb/it", "department"),
        (world.below, 11_u64, "ulb/it/web", "team"),
    ] {
        create!(GitLabGroupLink {
            org_unit_id: unit,
            group_id: group,
            group_path: path,
            level: level
        })
        .await
        .unwrap();
    }
}

/// After the flag no read command and no page shows the hidden unit, its
/// subtree, their names or the names of their spaces to an account without
/// the review key, with or without managing rights; the reviewer still sees
/// them.
#[laravel::test(app = with_gitlab)]
async fn no_read_command_shows_a_hidden_unit(app: Application) {
    let world = world(&app, "read").await;
    let mut counter = 0;
    fixtures(&world, &mut counter).await;
    store_hidden_meta(&app, &world).await;
    link_hidden_groups(&world).await;
    let hidden = hidden_things(&world).await;
    let reviewer = reviewer(&world).await;

    let before = scan(&app, &world.manager, &world, &hidden, None).await;
    let mut missing = Vec::new();
    for (command, part) in MUST_SHOW {
        if !shown_by(&before, command, part) {
            missing.push(format!("{command} at `{part}`"));
        }
    }
    assert!(
        missing.is_empty(),
        "before the flag, these must show the unit {} to the managing account: {missing:#?}\nit showed: {before:#?}",
        world.hidden
    );

    flag(&app, &world).await;
    let mut failures = Vec::new();
    for (who, user) in [("normal account", &world.normal), ("managing account", &world.manager)] {
        for (command, mut places) in scan(&app, user, &world, &hidden, None).await {
            places.truncate(5);
            failures.push(format!("{who}: {command} shows {places:?}"));
        }
    }
    let names: Vec<&str> = MUST_SHOW.iter().map(|(name, _)| *name).collect();
    let reviewed = scan(&app, &reviewer, &world, &hidden, Some(&names)).await;
    for (command, part) in MUST_SHOW {
        if !shown_by(&reviewed, command, part) {
            failures.push(format!(
                "reviewer: {command} no longer shows the flagged unit at `{part}`"
            ));
        }
    }
    assert!(failures.is_empty(), "{} leaks:\n{failures:#?}", failures.len());
}

// ---------------------------------------------------------------------------
// Editing what names a hidden unit
// ---------------------------------------------------------------------------

/// Whether the stored extra information, as the reviewer sees it, still
/// names the flagged unit as owning team and the team below it as
/// stakeholder.
async fn hidden_units_kept(app: &Application, reviewer: &User, world: &World) -> Result<(), String> {
    let (status, shown) = call(
        app,
        reviewer,
        command("software_catalog.show"),
        &entity_input(world, &[]),
        false,
    )
    .await;
    if status != 200 {
        return Err(format!("reviewer show {status}: {}", short(&shown)));
    }
    let meta = &shown["meta"];
    let owner = meta["values"]["owning_unit"].as_u64() == Some(world.hidden);
    let stakeholder = meta["stakeholders"].as_array().into_iter().flatten().any(|entry| {
        entry["party"]["kind"] == "unit"
            && entry["party"]["id"].as_u64() == Some(world.below)
            && entry["role"] == STAKEHOLDER_ROLE
    });
    if owner && stakeholder {
        Ok(())
    } else {
        Err(format!(
            "owning unit kept: {owner}, stakeholder unit kept: {stakeholder}; stored now: values {} stakeholders {}",
            meta["values"], meta["stakeholders"]
        ))
    }
}

/// The world's input for `software_catalog.meta.update` with `values`.
fn meta_update(world: &World, values: Map<String, Value>) -> Value {
    entity_input(world, &[("values", Value::Object(values))])
}

/// An edit by an account without the review key keeps the hidden units the
/// extra information names, and does not tell them apart from unknown ids.
///
/// The rule this test fixes (#600): a stored unit hidden from the editor is
/// kept untouched and never shown to them. Sending back the values as the
/// editor sees them (without the hidden units) changes the other fields
/// and keeps the hidden ones; leaving the units out keeps them too. A
/// submitted hidden id answers exactly like an unknown id (same status,
/// same body but for the id) even when it is the stored one: accepting the
/// stored id alone would tell which hidden unit owns the entity.
#[laravel::test]
async fn an_edit_keeps_the_hidden_units_the_editor_cannot_see(app: Application) {
    let world = world(&app, "meta-edit").await;
    store_hidden_meta(&app, &world).await;
    let reviewer = reviewer(&world).await;
    hidden_units_kept(&app, &reviewer, &world)
        .await
        .expect("before the flag the units are stored");
    let (status, stored) = call(
        &app,
        &reviewer,
        command("software_catalog.show"),
        &entity_input(&world, &[]),
        false,
    )
    .await;
    assert_eq!(status, 200, "{stored}");
    let stored = meta_update(&world, values_as_seen(&stored["meta"]));
    flag(&app, &world).await;
    // Each step starts from the stored units: a step that loses them is
    // reported, then the reviewer puts them back for the next one.
    let kept = async |failures: &mut Vec<String>, step: String| {
        if let Err(problem) = hidden_units_kept(&app, &reviewer, &world).await {
            failures.push(format!("{step}: {problem}"));
            let (status, body) = call(&app, &reviewer, command("software_catalog.meta.update"), &stored, false).await;
            assert_eq!(status, 200, "the reviewer restores the units: {body}");
        }
    };
    let update = command("software_catalog.meta.update");
    let mut failures = Vec::new();

    for mcp in [false, true] {
        let door = if mcp { "MCP" } else { "REST" };

        // The values as the managing account sees them, one other field changed.
        let (status, shown) = call(
            &app,
            &world.manager,
            command("software_catalog.show"),
            &entity_input(&world, &[]),
            mcp,
        )
        .await;
        assert_eq!(status, 200, "{shown}");
        let mut values = values_as_seen(&shown["meta"]);
        let docs = if values.get("confidentiality_docs") == Some(&json!("V1")) {
            "V2"
        } else {
            "V1"
        };
        values.insert("confidentiality_docs".to_owned(), json!(docs));
        let (status, body) = call(&app, &world.manager, update, &meta_update(&world, values), mcp).await;
        if status == 200 {
            if body["meta"]["values"]["confidentiality_docs"] != json!(docs) {
                failures.push(format!(
                    "{door} the values as seen: the other field did not change: {}",
                    short(&body)
                ));
            }
        } else {
            failures.push(format!("{door} the values as seen: {status} {}", short(&body)));
        }
        kept(&mut failures, format!("{door} after sending back the values as seen")).await;

        // The hidden units left out explicitly.
        let mut values = values_as_seen(&shown["meta"]);
        values.remove("owning_unit");
        if let Some(Value::Array(stakeholders)) = values.get_mut("stakeholders") {
            stakeholders.retain(|entry| entry.get("unit").is_none());
        }
        let (status, body) = call(&app, &world.manager, update, &meta_update(&world, values.clone()), mcp).await;
        if status != 200 {
            failures.push(format!("{door} without the units: {status} {}", short(&body)));
        }
        kept(&mut failures, format!("{door} after leaving the units out")).await;

        // The stored hidden id itself answers like an unknown one.
        for (what, hidden_value, absent_value) in [
            ("owning_unit", json!(world.hidden), json!(ABSENT)),
            (
                "stakeholder unit",
                json!({ "unit": world.below, "role": STAKEHOLDER_ROLE }),
                json!({ "unit": ABSENT, "role": STAKEHOLDER_ROLE }),
            ),
        ] {
            let with = |value: &Value| {
                let mut values = values.clone();
                if what == "owning_unit" {
                    values.insert("owning_unit".to_owned(), value.clone());
                } else if let Some(Value::Array(stakeholders)) = values.get_mut("stakeholders") {
                    stakeholders.push(value.clone());
                }
                meta_update(&world, values)
            };
            let absent = with(&absent_value);
            let (expected, expected_body) = call(&app, &world.manager, update, &absent, mcp).await;
            let hidden = with(&hidden_value);
            let (status, body) = call(&app, &world.manager, update, &hidden, mcp).await;
            let (masked_absent, masked_hidden) = masked_pair(&absent, &expected_body, &hidden, &body);
            if status != expected || masked_absent != masked_hidden {
                failures.push(format!(
                    "{door} the stored hidden {what}: {status} {} (unknown id: {expected} {})",
                    cut(&masked_hidden),
                    cut(&masked_absent)
                ));
            }
            kept(
                &mut failures,
                format!("{door} after submitting the stored hidden {what}"),
            )
            .await;
        }
    }
    assert!(failures.is_empty(), "{} failures:\n{failures:#?}", failures.len());
}
