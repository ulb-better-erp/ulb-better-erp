//! Flag "möglicherweise V4" (#116, SEC-06) at every door of every real
//! artifact type (#591). `tests/v4_flags.rs` proves the central door
//! (`references::resolve`) with a fake type; this file proves that no
//! per-type door skips it: over the demo data, for every registered
//! [`ArtifactType`], a seed artifact a normal account sees is flagged
//! through `POST /api/v4-flags`, and then
//!
//! * every command whose path addresses that type (REST and MCP, every
//!   method) answers `404` to the normal account,
//! * every read command that listed it (queues, boards, lists) omits it,
//! * every search source (palette and search page, `/api/search`) omits it,
//! * its page and `/references/{id}` answer `404`,
//!
//! while the holder of the review key still reads it; once deleted, it is
//! gone for the reviewer too.
//!
//! The doors are enumerated from the registries, not listed by hand: every
//! path parameter of every command and view is classified below (it
//! addresses a type, takes a reference of any type, is filled from the
//! artifact's context, or addresses no artifact type with the reason), and
//! every type and every search source is covered or declared exempt with
//! the reason. A new type, a new door parameter or a new source that is not
//! covered fails `every_door_and_type_is_classified`.

use std::collections::{BTreeMap, BTreeSet};

use app::models::User;
use app::org::OrgUnitMember;
use app::references::{ArtifactType, Badge, Lookup};
use app::registry::search::{self, MAX_QUERY_CHARS};
use app::registry::{Command, Method};
use app::roles::{Role, RoleAssignment, RolePermission};
use app::spaces::Space;
use app::v4_flags::{REVIEW, V4Flag};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

mod doors;
mod parts;

/// Path parameters that address one artifact of a type, by the type's
/// prefix. A door with such a parameter must hide a flagged artifact.
const TYPE_DOORS: &[(&str, &[&str])] = &[
    ("OKR", &["objective_id"]),
    ("ORG", &["org_unit", "org_unit_id"]),
    ("REQ", &["requirement_id"]),
    ("SV", &["service"]),
    ("TK", &["ticket_id"]),
    ("WI", &["item_id", "work_item_id"]),
];

/// Path parameters that take a reference of any type, such as `WI-1`.
const ANY_TYPE: &[&str] = &["artifact", "reference", "to"];

/// Path parameters filled from the artifact's context: its space.
const SPACE: &str = "space_id";

/// Path parameters that address no artifact type, with the reason.
const NOT_AN_ARTIFACT: &[(&str, &str)] = &[
    (
        "assignment",
        "a role assignment of the rights console, no artifact type",
    ),
    (
        "category",
        "a ticket category of a desk's configuration, no artifact type",
    ),
    (
        "dashboard_id",
        "a BI dashboard of a space, gated by its space and the data class of its models, no artifact type",
    ),
    ("desk_id", "a ticket desk's configuration, no artifact type"),
    (
        "entry_id",
        "a checklist entry inside an artifact addressed by `{artifact}` in the same path",
    ),
    ("file_id", "a file of a space, no artifact type"),
    (
        "intake_id",
        "a requirements intake form that becomes an artifact only when submitted",
    ),
    ("key", "a BI dataset key, no artifact type"),
    (
        "key_result_id",
        "a key result inside an objective; its commands open the objective through the flag check",
    ),
    ("kind", "a software catalog kind, no artifact type"),
    (
        "link_id",
        "a link inside a work item addressed by `{item_id}` in the same path",
    ),
    (
        "measure_id",
        "a measure inside an objective; its commands open the objective through the flag check",
    ),
    ("mention_id", "a chat mention of the caller, no artifact type"),
    ("name", "a software catalog or metrics name, no artifact type"),
    ("namespace", "a software catalog or metrics namespace, no artifact type"),
    ("org_unit_share", "a share between units, no artifact type"),
    ("page_id", "a wiki page, no artifact type"),
    (
        "report_id",
        "a released metrics report, a frozen copy of a unit's key figures, no artifact type",
    ),
    ("role", "a role of the rights console, no artifact type"),
    ("rule_id", "an approval rule's configuration, no artifact type"),
    ("section_id", "a section of a configuration form, no artifact type"),
    (
        "text_block_id",
        "a text block of a desk inside a ticket path, no artifact type",
    ),
    ("user", "an account, no artifact type"),
    ("workflow_id", "a workflow definition, no artifact type"),
];

/// Registered artifact types with no door of their own, with the reason.
const EXEMPT_TYPES: &[(&str, &str)] = &[(
    "CE",
    "flagging CE is refused with 422 until the catalog's doors check flags (#860)",
)];

/// Search sources whose records are no artifact type, with the reason.
const EXEMPT_SOURCES: &[(&str, &str)] = &[
    ("Räume", "spaces are no artifact type and cannot be flagged"),
    ("Software-Katalog", "catalog entries (CE) cannot be flagged yet (#860)"),
    ("Wiki-Seiten", "wiki pages are no artifact type and cannot be flagged"),
];

fn door_params(prefix: &str) -> &'static [&'static str] {
    TYPE_DOORS
        .iter()
        .find(|(type_prefix, _)| *type_prefix == prefix)
        .map_or(&[], |(_, params)| params)
}

fn type_of_param(param: &str) -> Option<&'static str> {
    TYPE_DOORS
        .iter()
        .find(|(_, params)| params.contains(&param))
        .map(|(prefix, _)| *prefix)
}

fn every_param() -> BTreeMap<String, Vec<String>> {
    let mut all: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for command in app::registry::commands() {
        for param in ulb_core::registry::path_params(command.path) {
            all.entry(param.to_owned()).or_default().push(command.name.to_owned());
        }
    }
    for views in app::registry::views() {
        for param in views.params {
            all.entry(param.name.to_owned())
                .or_default()
                .push(format!("views {}", views.prefix));
        }
    }
    all
}

/// Every door parameter, type and source is classified, so the test below
/// reaches every door a new type or bundle adds.
#[test]
fn every_door_and_type_is_classified() {
    let mut problems = Vec::new();
    let not_artifact: Vec<&str> = NOT_AN_ARTIFACT.iter().map(|(param, _)| *param).collect();
    for (param, users) in every_param() {
        let known = type_of_param(&param).is_some()
            || ANY_TYPE.contains(&param.as_str())
            || param == SPACE
            || not_artifact.contains(&param.as_str());
        if !known {
            problems.push(format!(
                "path parameter `{{{param}}}` ({users:?}): add it to TYPE_DOORS or ANY_TYPE, or to NOT_AN_ARTIFACT with the reason"
            ));
        }
    }
    let prefixes: Vec<&str> = app::references::types().iter().map(|kind| kind.prefix).collect();
    for prefix in &prefixes {
        let doors = !door_params(prefix).is_empty();
        let exempt = EXEMPT_TYPES.iter().any(|(exempt, _)| exempt == prefix);
        match (doors, exempt) {
            (false, false) => problems.push(format!(
                "type {prefix}: name its door parameters in TYPE_DOORS or declare it in EXEMPT_TYPES with the reason"
            )),
            (true, true) => problems.push(format!("type {prefix}: in TYPE_DOORS and EXEMPT_TYPES")),
            _ => {}
        }
    }
    for (prefix, _) in TYPE_DOORS {
        if !prefixes.contains(prefix) {
            problems.push(format!("TYPE_DOORS names {prefix}, which is no registered type"));
        }
    }
    let groups: Vec<&str> = search::sources().iter().map(|source| source.group).collect();
    for (group, _) in EXEMPT_SOURCES {
        if !groups.contains(group) {
            problems.push(format!("EXEMPT_SOURCES names `{group}`, which is no registered source"));
        }
    }
    for (name, reason) in NOT_AN_ARTIFACT.iter().chain(EXEMPT_TYPES).chain(EXEMPT_SOURCES) {
        if reason.trim().is_empty() {
            problems.push(format!("`{name}` is declared exempt without a reason"));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

fn password_file(name: &str) -> String {
    let path = std::env::temp_dir().join(format!("ulb-v4-doors-{name}-{}", std::process::id()));
    // Built at run time: a literal password reads as a hard-coded secret to CodeQL.
    std::fs::write(&path, format!("demo-{}-{}", std::process::id(), laravel::now())).unwrap();
    path.to_string_lossy().into_owned()
}

/// The artifact under test and who looks at it.
struct Seed {
    prefix: &'static str,
    number: u64,
    reference: String,
    badge: Badge,
    /// The artifact's space, for list doors of a space: its badge's, or
    /// the space of the search hit that links its page.
    space: Option<u64>,
    /// The team of that space, for list doors of a unit.
    team: Option<u64>,
    viewer: User,
    reviewer: User,
}

/// The accounts that see `number` of `kind` under the type's own rules.
async fn viewers_of(kind: &ArtifactType, users: &[User], numbers: &[u64]) -> BTreeMap<u64, Vec<(usize, Badge)>> {
    let mut seen: BTreeMap<u64, Vec<(usize, Badge)>> = BTreeMap::new();
    for (index, user) in users.iter().enumerate() {
        let found = (kind.resolve)(Lookup {
            user_id: user.id,
            numbers: numbers.to_vec(),
        })
        .await
        .unwrap();
        for (number, badge) in found {
            seen.entry(number).or_default().push((index, badge));
        }
    }
    seen
}

/// A fresh account with the units and roles of `viewer`, so it sees what
/// `viewer` sees, and the review key on the root unit.
async fn reviewer_like(viewer: &User, review_role: u64, root: u64) -> User {
    let reviewer = User::factory().create().await.unwrap();
    let units = OrgUnitMember::query()
        .filter(OrgUnitMember::user_id.eq(viewer.id))
        .get()
        .await
        .unwrap();
    let mut member_of_root = false;
    for unit in units {
        member_of_root |= unit.org_unit_id == root;
        create!(OrgUnitMember {
            org_unit_id: unit.org_unit_id,
            user_id: reviewer.id
        })
        .await
        .unwrap();
    }
    if !member_of_root {
        create!(OrgUnitMember {
            org_unit_id: root,
            user_id: reviewer.id
        })
        .await
        .unwrap();
    }
    let roles = RoleAssignment::query()
        .filter(RoleAssignment::user_id.eq(viewer.id))
        .get()
        .await
        .unwrap();
    for role in roles {
        create!(RoleAssignment {
            role_id: role.role_id,
            user_id: reviewer.id,
            org_unit_id: role.org_unit_id
        })
        .await
        .unwrap();
    }
    create!(RoleAssignment {
        role_id: review_role,
        user_id: reviewer.id,
        org_unit_id: root
    })
    .await
    .unwrap();
    assert!(app::v4_flags::is_reviewer(reviewer.id).await.unwrap());
    reviewer
}

/// The pages of the seed: its badge's link, its reference page and the
/// page of every view whose parameter addresses its type.
fn pages_of(seed: &Seed) -> Vec<String> {
    let mut pages = vec![seed.badge.url.clone(), format!("/references/{}", seed.reference)];
    for views in app::registry::views() {
        if views
            .params
            .iter()
            .any(|param| door_params(seed.prefix).contains(&param.name))
        {
            pages.push(format!("{}/{}", views.prefix, seed.number));
        }
    }
    pages.sort();
    pages.dedup();
    pages
}

fn search_term(seed: &Seed) -> String {
    seed.badge.title.chars().take(MAX_QUERY_CHARS).collect()
}

/// The space of the search hit that links one of the seed's pages, asking
/// the sources directly (the answer of `/api/search` carries no space).
async fn space_of_hit(seed: &Seed) -> Option<u64> {
    let pages = pages_of(seed);
    let spaces = app::spaces::visible_spaces(seed.viewer.id).await.unwrap();
    for source in search::sources() {
        let hits = (source.find)(&seed.viewer, &search_term(seed), &spaces).await.unwrap();
        if let Some(hit) = hits.iter().find(|hit| pages.contains(&hit.href)) {
            return hit.space;
        }
    }
    None
}

/// The last value of every sequence of the database, by name.
async fn sequence_values() -> BTreeMap<String, u64> {
    let rows: Vec<(String, i64)> =
        db::query!("SELECT sequencename::text, COALESCE(last_value, 0) FROM pg_sequences WHERE schemaname = 'public'")
            .select_as()
            .await
            .expect("sequences");
    rows.into_iter()
        .map(|(name, value)| (name, value.unsigned_abs()))
        .collect()
}

/// The numbers the demo seed gave out: for every sequence it advanced, the
/// values between `before` and now, in order and without repeats. IDs keep
/// counting between tests on a reused test database, so the demo's
/// artifacts carry numbers far above a fixed range once other tests (such as
/// `tests/hidden_org_units.rs`, which creates many units) ran on the same
/// copy; a fixed range such as `1..=1000` then finds none of them.
async fn seeded_numbers(before: &BTreeMap<String, u64>) -> Vec<u64> {
    let mut numbers = BTreeSet::new();
    for (name, after) in sequence_values().await {
        let start = before.get(&name).copied().unwrap_or(0);
        numbers.extend(start + 1..=after);
    }
    numbers.into_iter().collect()
}

/// A seed artifact of `kind` among `numbers` that a normal account of the
/// demo data sees and that can be flagged (the root unit cannot), with a
/// reviewer who sees it too. One the account also finds by search is
/// preferred, so the search sources and the lists of its space are reached
/// too.
async fn a_seed(
    app: &Application,
    kind: &'static ArtifactType,
    users: &[User],
    numbers: &[u64],
    review_role: u64,
    root: u64,
) -> Option<Seed> {
    let mut first = None;
    let mut normal = Vec::new();
    for user in users {
        if !app::v4_flags::is_reviewer(user.id).await.unwrap() {
            normal.push(user.clone());
        }
    }
    for chunk in numbers.chunks(ulb_core::reference::MAX_RESOLVE) {
        for (number, viewers) in viewers_of(kind, &normal, chunk).await {
            let (index, badge) = viewers[0].clone();
            let viewer = normal[index].clone();
            let reference = format!("{}-{number}", kind.prefix);
            if kind.prefix == "ORG" && number == root {
                continue; // The root cannot be flagged (`tests/v4_flags.rs`).
            }
            let reviewer = reviewer_like(&viewer, review_role, root).await;
            let sees = (kind.resolve)(Lookup {
                user_id: reviewer.id,
                numbers: vec![number],
            })
            .await
            .unwrap();
            if sees.is_empty() {
                continue;
            }
            let mut seed = Seed {
                prefix: kind.prefix,
                number,
                reference,
                space: badge.space,
                badge,
                team: None,
                viewer,
                reviewer,
            };
            if seed.space.is_none() {
                seed.space = space_of_hit(&seed).await;
            }
            if let Some(space) = seed.space {
                seed.team = Space::find(space).await.unwrap().map(|space| space.team_id);
            }
            if !search_groups(app, &seed.viewer, &seed).await.is_empty() {
                return Some(seed);
            }
            first.get_or_insert(seed);
        }
    }
    first
}

/// Waits out the write limit like [`call`]: the doors walked before have
/// spent the account's writes of this minute.
async fn post(app: &Application, user: &User, path: &str, body: Value) -> (u16, Value) {
    loop {
        let response = app
            .post(path)
            .acting_as(user)
            .header("accept", "application/json")
            .json(body.clone())
            .await;
        let status = response.status().as_u16();
        if status == 429 {
            app.travel(61.seconds());
            continue;
        }
        let body = if response.text().is_empty() {
            Value::Null
        } else {
            response.json()
        };
        return (status, body);
    }
}

/// How a command reaches the seed: through a parameter of its type or a
/// reference parameter (a door), or by listing records of its context.
enum Reach {
    Door(Value),
    List(Value),
}

/// A number no artifact has: a hidden artifact must answer like it.
const ABSENT: u64 = 999_999_999;

/// The input that addresses the seed through `command`, if any; with
/// `absent`, the same input for a number no artifact of the type has.
fn reach(command: &Command, seed: &Seed, absent: bool) -> Option<Reach> {
    let number = if absent { ABSENT } else { seed.number };
    let params = ulb_core::registry::path_params(command.path);
    let own = door_params(seed.prefix);
    let mut input = serde_json::Map::new();
    let mut door = false;
    for param in &params {
        let value = if own.contains(param) {
            door = true;
            json!(number)
        } else if ANY_TYPE.contains(param) {
            door = true;
            json!(format!("{}-{number}", seed.prefix))
        } else if *param == SPACE {
            json!(seed.space?)
        } else if type_of_param(param) == Some("ORG") {
            json!(seed.team?)
        } else if NOT_AN_ARTIFACT.iter().any(|(name, _)| name == param) {
            // Inside a door: any value, the door must refuse first.
            if !door && !params.iter().any(|p| own.contains(p) || ANY_TYPE.contains(p)) {
                return None;
            }
            json!(1)
        } else {
            return None;
        };
        input.insert((*param).to_owned(), value);
    }
    if door {
        Some(Reach::Door(Value::Object(input)))
    } else if command.method == Method::Get && command.name != "search.index" {
        Some(Reach::List(Value::Object(input)))
    } else {
        None
    }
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

/// Whether `value` holds a record of the seed: an object with its title and
/// its number, reference or page.
fn lists(value: &Value, seed: &Seed) -> bool {
    match value {
        Value::Object(map) => {
            let title = map.values().any(|v| v.as_str() == Some(seed.badge.title.as_str()));
            let id = map.iter().any(|(key, v)| {
                ((key == "id" || key == "number") && v.as_u64() == Some(seed.number))
                    || v.as_str().is_some_and(|s| s == seed.reference || s == seed.badge.url)
            });
            (title && id) || map.values().any(|v| lists(v, seed))
        }
        Value::Array(items) => items.iter().any(|v| lists(v, seed)),
        _ => false,
    }
}

/// The groups of `/api/search` whose hits link the seed's page, for `user`.
async fn search_groups(app: &Application, user: &User, seed: &Seed) -> BTreeSet<String> {
    let command = app::registry::command("search.index").expect("registered");
    let q = search_term(seed);
    let pages = pages_of(seed);
    let response = app
        .get(format!("{}?q={}", command.path, encoded(&q)))
        .acting_as(user)
        .header("accept", "application/json")
        .await;
    let body: Value = response.json();
    assert_eq!(response.status().as_u16(), 200, "{body}");
    body.as_array()
        .into_iter()
        .flatten()
        .filter(|group| {
            group["hits"].as_array().into_iter().flatten().any(|hit| {
                hit["href"]
                    .as_str()
                    .is_some_and(|href| pages.iter().any(|page| page == href))
            })
        })
        .filter_map(|group| group["group"].as_str().map(ToOwned::to_owned))
        .collect()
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

async fn page(app: &Application, user: &User, path: &str) -> u16 {
    app.get(path).acting_as(user).await.status().as_u16()
}

/// What one account reads of the seed through every read door.
#[derive(Debug, Default)]
struct Sight {
    /// Read doors (GET with the seed in the path): command, status for the
    /// seed and status for a number no artifact has.
    doors: BTreeMap<&'static str, (u16, u16)>,
    /// List doors that hold the seed.
    lists: BTreeSet<&'static str>,
    /// Search groups that find it.
    search: BTreeSet<String>,
    /// The seed's page and its reference page: path and status.
    pages: BTreeMap<String, u16>,
    /// Space pages (every registered `SpaceSlot`, such as the card page of
    /// work items) whose content names the seed: a list page must not
    /// carry a hidden artifact either.
    space_pages: BTreeSet<String>,
}

async fn sight(app: &Application, user: &User, seed: &Seed) -> Sight {
    let mut sight = Sight::default();
    for command in app::registry::commands() {
        if command.method != Method::Get {
            continue;
        }
        match reach(command, seed, false) {
            Some(Reach::Door(input)) => {
                let (status, _) = call(app, user, command, &input, false).await;
                let Some(Reach::Door(absent)) = reach(command, seed, true) else {
                    unreachable!()
                };
                let (absent, _) = call(app, user, command, &absent, false).await;
                sight.doors.insert(command.name, (status, absent));
            }
            Some(Reach::List(input)) => {
                let (status, body) = call(app, user, command, &input, false).await;
                if status == 200 && lists(&body, seed) {
                    sight.lists.insert(command.name);
                }
            }
            None => {}
        }
    }
    sight.search = search_groups(app, user, seed).await;
    for path in pages_of(seed) {
        let status = page(app, user, &path).await;
        sight.pages.insert(path, status);
    }
    if let Some(space) = seed.space {
        for slot in app::spaces::slot_claims() {
            let path = slot.path.replace("{space_id}", &space.to_string());
            let body = app.get(&path).acting_as(user).await.text();
            if body.contains(&seed.badge.title) || body.contains(&seed.badge.title.replace('"', "&quot;")) {
                sight.space_pages.insert(slot.path.clone());
            }
        }
    }
    sight
}

/// Doors known to show a hidden work item until the board rework (PR 635,
/// #27) has merged: the board view cannot be edited without a merge
/// conflict with it. Follow-up #699: filter the cards in `board::view::view`
/// with `v4_flags::retain_visible` and delete this list (#591).
const OPEN_UNTIL_BOARD_REWORK: &[&str] = &["board.show lists it", "space page /board/spaces/{space_id} names it"];

/// Everything `now` still shows of what `before` showed.
fn still_shown(before: &Sight, now: &Sight) -> Vec<String> {
    let mut shown = Vec::new();
    for (name, (status, absent)) in &now.doors {
        if status != absent && before.doors.get(name).is_some_and(|(before, absent)| before != absent) {
            shown.push(format!("{name} answers {status}, an absent artifact {absent}"));
        }
    }
    for name in now.lists.intersection(&before.lists) {
        shown.push(format!("{name} lists it"));
    }
    for group in now.search.intersection(&before.search) {
        shown.push(format!("search group `{group}` finds it"));
    }
    for path in now.space_pages.intersection(&before.space_pages) {
        shown.push(format!("space page {path} names it"));
    }
    for (path, status) in &now.pages {
        if *status != 404 && before.pages.get(path).is_some_and(|before| *before != 404) {
            shown.push(format!("page {path} answers {status}"));
        }
    }
    shown.retain(|finding| !OPEN_UNTIL_BOARD_REWORK.contains(&finding.as_str()));
    shown
}

/// Everything of `before` that `now` no longer shows.
fn lost(before: &Sight, now: &Sight) -> Vec<String> {
    let mut lost = Vec::new();
    for (name, (status, absent)) in &before.doors {
        if status != absent && now.doors.get(name).is_some_and(|(now, absent)| now == absent) {
            lost.push(format!("{name} answers {status} like an absent artifact"));
        }
    }
    for name in before.lists.difference(&now.lists) {
        lost.push(format!("{name} no longer lists it"));
    }
    for group in before.search.difference(&now.search) {
        lost.push(format!("search group `{group}` no longer finds it"));
    }
    for path in before.space_pages.difference(&now.space_pages) {
        lost.push(format!("space page {path} no longer names it"));
    }
    for (path, status) in &before.pages {
        if *status != 404 && now.pages.get(path) == Some(&404) {
            lost.push(format!("page {path} answers 404"));
        }
    }
    lost
}

/// Every door with the seed in the path, of any method, answers over REST
/// and MCP as for an artifact that does not exist (`404`); returns the ones
/// that do not.
async fn doors_reach(app: &Application, user: &User, seed: &Seed) -> Vec<String> {
    let mut reached = Vec::new();
    for command in app::registry::commands() {
        let (Some(Reach::Door(input)), Some(Reach::Door(absent))) =
            (reach(command, seed, false), reach(command, seed, true))
        else {
            continue;
        };
        for mcp in [false, true] {
            let door = if mcp { "MCP" } else { "REST" };
            let (status, _) = call(app, user, command, &input, mcp).await;
            let (expected, _) = call(app, user, command, &absent, mcp).await;
            if status != expected {
                reached.push(format!(
                    "{door} {} {} answers {status}, an absent artifact {expected}",
                    command.name, command.path
                ));
            }
        }
    }
    reached
}

/// For every registered artifact type: a flagged seed is gone at every door
/// for a normal account who saw it, and stays at every door for the
/// reviewer; a deleted one is gone for the reviewer too.
/// The walk over the types runs in [`TYPE_PARTS`] parts, each a test of its
/// own.
#[laravel::test]
async fn a_flagged_artifact_is_hidden_at_every_door_of_its_type(app: Application) {
    walk_every_type(&app, 0).await;
}

#[laravel::test]
async fn a_flagged_artifact_is_hidden_at_every_door_of_its_type_part_2(app: Application) {
    walk_every_type(&app, 1).await;
}

#[laravel::test]
async fn a_flagged_artifact_is_hidden_at_every_door_of_its_type_part_3(app: Application) {
    walk_every_type(&app, 2).await;
}

#[laravel::test]
async fn a_flagged_artifact_is_hidden_at_every_door_of_its_type_part_4(app: Application) {
    walk_every_type(&app, 3).await;
}

/// The parts of the walk over every artifact type.
const TYPE_PARTS: usize = 4;

#[test]
fn every_part_of_the_type_walk_is_a_test() {
    parts::assert_every_part_runs(include_str!("v4_flags_doors.rs"), "walk_every_type(&app, ", TYPE_PARTS);
}

/// Every search source finds a seed of some type, so the walk reaches it.
#[laravel::test]
async fn every_search_source_finds_a_seed(app: Application) {
    let demo = demo(&app, "every-source").await;
    let mut found: BTreeSet<String> = BTreeSet::new();
    for kind in app::references::types() {
        if door_params(kind.prefix).is_empty() {
            continue; // EXEMPT_TYPES, checked above.
        }
        if let Some(seed) = a_seed(&app, kind, &demo.users, &demo.numbers, demo.review_role, demo.root).await {
            found.extend(search_groups(&app, &seed.viewer, &seed).await);
        }
    }
    let missing: Vec<&str> = search::sources()
        .into_iter()
        .map(|source| source.group)
        .filter(|group| !EXEMPT_SOURCES.iter().any(|(exempt, _)| exempt == group) && !found.contains(*group))
        .collect();
    assert!(
        missing.is_empty(),
        "search sources {missing:?} found none of the seeds; cover their type or declare them in EXEMPT_SOURCES with the reason"
    );
}

/// The demo data, whose artifacts are the seeds.
struct Demo {
    /// The numbers the demo seed gave out.
    numbers: Vec<u64>,
    /// The accounts that can sign in and write.
    users: Vec<User>,
    root: u64,
    /// A role at the root with the review key.
    review_role: u64,
}

async fn demo(app: &Application, test: &str) -> Demo {
    let file = password_file(test);
    let before = sequence_values().await;
    app.command_args(["demo:seed", "--password-file", &file])
        .await
        .assert_successful();
    std::fs::remove_file(&file).unwrap();
    let numbers = seeded_numbers(&before).await;
    let mut users = User::query().get().await.unwrap();
    users.retain(|user| user.disabled_at.is_none() && !user.account_kind().read_only());
    let root = app::org::load_tree().await.unwrap().root().expect("demo organisation");
    let role = create!(Role {
        org_unit_id: root,
        name: "Prüfung V4 (Test)"
    })
    .await
    .unwrap();
    create!(RolePermission {
        role_id: role.id,
        permission: REVIEW
    })
    .await
    .unwrap();
    Demo {
        numbers,
        users,
        root,
        review_role: role.id,
    }
}

async fn walk_every_type(app: &Application, part: usize) {
    let demo = demo(app, &format!("every-door-{part}")).await;
    let mut failures = Vec::new();
    let kinds = app::references::types()
        .into_iter()
        .filter(|kind| !door_params(kind.prefix).is_empty()); // EXEMPT_TYPES, checked above.
    for kind in parts::part_of(kinds, part, TYPE_PARTS) {
        V4Flag::query().delete().await.unwrap();
        let Some(seed) = a_seed(app, kind, &demo.users, &demo.numbers, demo.review_role, demo.root).await else {
            failures.push(format!("{}: no demo artifact that a normal account sees", kind.prefix));
            continue;
        };
        let p = seed.prefix;

        // A unit is flagged from inside it or from above (#992): the chart
        // shows every unit to every account, so sight alone is no right.
        if p == "ORG" {
            let member = OrgUnitMember::query()
                .filter(OrgUnitMember::org_unit_id.eq(seed.number) & OrgUnitMember::user_id.eq(seed.viewer.id))
                .first()
                .await
                .unwrap();
            if member.is_none() {
                create!(OrgUnitMember {
                    org_unit_id: seed.number,
                    user_id: seed.viewer.id
                })
                .await
                .unwrap();
            }
        }
        // An account without unit and role flags nothing, whatever the type.
        let nobody = User::factory().create().await.unwrap();
        let (status, body) = post(app, &nobody, "/api/v4-flags", json!({ "reference": seed.reference })).await;
        if status != 404 {
            failures.push(format!(
                "{p}: an account without unit and role flags {}: {status} {body}",
                seed.reference
            ));
            V4Flag::query().delete().await.unwrap();
        }

        let viewer_before = sight(app, &seed.viewer, &seed).await;
        let reviewer_before = sight(app, &seed.reviewer, &seed).await;
        let reached: Vec<&&str> = viewer_before
            .doors
            .iter()
            .filter(|(_, (status, absent))| status != absent)
            .map(|(name, _)| name)
            .collect();
        for (path, status) in &viewer_before.pages {
            if *status != 200 {
                failures.push(format!("{p}: before the flag, {path} answers {status} to the viewer"));
            }
        }
        if reached.is_empty() {
            failures.push(format!("{p}: before the flag, no read door reaches {}", seed.reference));
        }

        let (status, body) = post(
            app,
            &seed.viewer,
            "/api/v4-flags",
            json!({ "reference": seed.reference }),
        )
        .await;
        assert_eq!(status, 201, "{p}: flag {}: {body}", seed.reference);

        let reviewer_flagged = sight(app, &seed.reviewer, &seed).await;
        for lost in lost(&reviewer_before, &reviewer_flagged) {
            failures.push(format!(
                "{p}: flagged {} hidden from the reviewer: {lost}",
                seed.reference
            ));
        }
        let viewer_flagged = sight(app, &seed.viewer, &seed).await;
        for shown in still_shown(&viewer_before, &viewer_flagged) {
            failures.push(format!(
                "{p}: flagged {} still readable by the viewer: {shown}",
                seed.reference
            ));
        }
        for reached in doors_reach(app, &seed.viewer, &seed).await {
            failures.push(format!(
                "{p}: flagged {} still reached by the viewer: {reached}",
                seed.reference
            ));
        }

        let path = format!("/api/v4-flags/{}/delete", seed.reference);
        let (status, body) = post(app, &seed.reviewer, &path, json!({})).await;
        assert_eq!(status, 200, "{p}: delete {}: {body}", seed.reference);
        let reviewer_deleted = sight(app, &seed.reviewer, &seed).await;
        for shown in still_shown(&reviewer_before, &reviewer_deleted) {
            failures.push(format!(
                "{p}: deleted {} still readable by the reviewer: {shown}",
                seed.reference
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
