//! Registry (#13): commands reach REST and MCP alike, the MCP endpoint lists
//! only switched-on bundles, and every switch blocks every command and view
//! of its bundle. The fixture bundle `demo-notes` exists only in this test
//! binary; the generic tests run over whatever the registry holds, so they
//! cover every bundle that registers itself later.

use app::models::User;
use app::registry::{
    self, BundleEntry, Call, Command, CommandFuture, CommandSpace, Method, SpaceFuture, SpaceOf, ViewParam, Views,
};
use laravel::testing::prelude::*;
use serde::Deserialize;
use serde_json::Value;

mod doors;
mod parts;
use doors::{MODERN, mcp, mcp_request, rest, tool};

const BUNDLE: &str = "demo-notes";

/// Routes under `/api/` that are not commands, each with its reason. Every
/// entry is a parity gap that MCP cannot reach.
const NOT_COMMANDS: &[(&str, &str)] = &[
    // Skeleton route of Laravel for Rust, framework version only.
    ("GET", "/api/version"),
    // The api group's fallback: answers 404 for every unknown path.
    ("ANY", "/api/{fallback}"),
];

/// Route prefixes that predate the registry and are being moved into it,
/// each with its issue. Remove the line in the pull request that does it.
const MOVING_TO_COMMANDS: &[(&str, &str)] = &[];

inventory::submit! {
    BundleEntry { key: BUNDLE, depends_on: &[], description: "Fixture of tests/registry.rs" }
}

/// A fixture bundle that cannot work without `demo-notes` (#268).
const DEPENDENT: &str = "demo-dependent";

inventory::submit! {
    BundleEntry { key: DEPENDENT, depends_on: &[BUNDLE], description: "Fixture of tests/registry.rs that needs demo-notes" }
}
inventory::submit! {
    Command {
        bundle: DEPENDENT, name: "demo_dependent.show", method: Method::Get, path: "/api/demo-dependent/{note}",
        status: 200, description: "Show through demo-notes", input_schema: note_schema, run: echo,
    }
}
inventory::submit! { CommandSpace { command: "demo_dependent.show", space: SpaceOf::Object(note_space) } }

fn note_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "note": { "type": "integer" },
            "text": { "type": "string" },
            "q": { "type": "string" },
        },
        "required": ["note"],
        "additionalProperties": false,
    })
}

fn space_note_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "space_id": { "type": "integer" }, "note": { "type": "integer" } },
        "required": ["space_id", "note"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: BUNDLE, name: "demo_notes.echo", method: Method::Post, path: "/api/demo-notes/{note}",
        status: 201, description: "Echo", input_schema: note_schema, run: echo,
    }
}
inventory::submit! {
    Command {
        bundle: BUNDLE, name: "demo_notes.show", method: Method::Get, path: "/api/demo-notes/{note}",
        status: 200, description: "Show", input_schema: note_schema, run: echo,
    }
}
inventory::submit! {
    Command {
        bundle: BUNDLE, name: "demo_notes.replace", method: Method::Put, path: "/api/demo-notes/{note}",
        status: 200, description: "Replace", input_schema: note_schema, run: echo,
    }
}
inventory::submit! {
    Command {
        bundle: BUNDLE, name: "demo_notes.touch", method: Method::Patch, path: "/api/demo-notes/{note}",
        status: 200, description: "Touch", input_schema: note_schema, run: echo,
    }
}
inventory::submit! {
    Command {
        bundle: BUNDLE, name: "demo_notes.remove", method: Method::Delete, path: "/api/demo-notes/{note}",
        status: 200, description: "Remove", input_schema: note_schema, run: echo,
    }
}
inventory::submit! {
    Command {
        bundle: BUNDLE, name: "demo_notes.space_echo", method: Method::Post,
        path: "/api/spaces/{space_id}/demo-notes/{note}",
        status: 201, description: "Echo in a space", input_schema: space_note_schema, run: space_echo,
    }
}
// How each fixture command finds its space (#205): the notes by the
// object hook, the space echo by its path.
inventory::submit! { CommandSpace { command: "demo_notes.echo", space: SpaceOf::Object(note_space) } }
inventory::submit! { CommandSpace { command: "demo_notes.show", space: SpaceOf::Object(note_space) } }
inventory::submit! { CommandSpace { command: "demo_notes.replace", space: SpaceOf::Object(note_space) } }
inventory::submit! { CommandSpace { command: "demo_notes.touch", space: SpaceOf::Object(note_space) } }
inventory::submit! { CommandSpace { command: "demo_notes.remove", space: SpaceOf::Object(note_space) } }
inventory::submit! { CommandSpace { command: "demo_notes.space_echo", space: SpaceOf::Path } }

/// The fixture's object hook: note `n` lies in space `n / 100` (below 100:
/// in no space); note 404 does not exist, so the hook answers `404` as a
/// real hook does for an unknown or invisible object.
fn note_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let note = call.id("note")?;
        laravel::abort_if(note == 404, 404)?;
        Ok(Some(note / 100).filter(|space| *space != 0))
    })
}

inventory::submit! {
    Views {
        bundle: BUNDLE,
        prefix: "/demo-notes",
        routes: |route| {
            route.get("/", async || "notes");
            route.get("/spaces/{space_id}", async || "space notes");
            route.get("/notes/{note}", async || "one note");
            route.get("/tags/{tag}", async || "one tag");
        },
        // #216: a note's view finds its space by the note, a tag lies in
        // no space.
        params: &[
            ViewParam { name: "note", space: SpaceOf::Object(note_space) },
            ViewParam { name: "tag", space: SpaceOf::Instance },
        ],
    }
}

/// The fixture's space command needs its space, as every real one will.
fn space_echo(call: Call) -> CommandFuture {
    Box::pin(async move {
        let _: SpaceNote = call.input()?;
        echo(call).await
    })
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct SpaceNote {
    space_id: u64,
    note: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Note {
    note: u64,
    text: Option<String>,
    space_id: Option<u64>,
    q: Option<String>,
}

/// Echoes its input with the caller; `note` 403/404/500 and `text`
/// "forbidden" fail like a real command's checks would.
fn echo(call: Call) -> CommandFuture {
    Box::pin(async move {
        let note: Note = call.input()?;
        match note.note {
            403 => laravel::abort!(403, "not yours"),
            404 => laravel::abort!(404, "no such note"),
            500 => laravel::abort!(500, "secret detail"),
            _ => {}
        }
        Ok(
            json!({ "note": note.note, "text": note.text, "space_id": note.space_id, "q": note.q, "caller": call.user.id }),
        )
    })
}

async fn tool_names(app: &Application, user: &User) -> Vec<String> {
    let (status, body) = mcp(app, user, "tools/list", None, json!({})).await;
    assert_eq!(status, 200, "{body}");
    body["result"]["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
        .collect()
}

fn fixture(name: &str) -> &'static Command {
    registry::command(name).unwrap_or_else(|| panic!("fixture command {name} is registered"))
}

#[laravel::test]
async fn the_declarations_are_valid(_app: Application) {
    assert_eq!(registry::check(), Ok(()));
    assert!(registry::bundles().iter().any(|bundle| bundle.key == BUNDLE));
}

#[laravel::test]
async fn every_api_route_is_a_command_and_every_command_a_route(app: Application) {
    let routes: Vec<(String, String)> = app
        .routes()
        .iter()
        .flat_map(|route| route.methods.iter().map(|method| (method.clone(), route.uri.clone())))
        .collect();
    let specs: Vec<_> = registry::commands().into_iter().map(registry::spec).collect();
    let gaps: Vec<(String, String)> = ulb_core::registry::parity_gaps(&routes, &specs)
        .into_iter()
        .filter(|(method, path)| !NOT_COMMANDS.contains(&(method.as_str(), path.as_str())))
        .filter(|(_, path)| !MOVING_TO_COMMANDS.iter().any(|(prefix, _)| path.starts_with(prefix)))
        .collect();
    assert_eq!(gaps, [] as [(String, String); 0], "REST routes MCP cannot reach");
    for command in registry::commands() {
        assert!(
            routes.contains(&(command.method.as_str().to_owned(), command.path.to_owned())),
            "{} has no REST route",
            command.name
        );
    }
}

#[laravel::test]
async fn mcp_lists_every_command_while_all_bundles_are_on_req_grd_14_1_e4a2(app: Application) {
    let user = User::factory().create().await.unwrap();
    let names: Vec<String> = registry::commands()
        .iter()
        .map(|command| command.name.to_owned())
        .collect();
    assert_eq!(tool_names(&app, &user).await, names);
}

#[laravel::test]
async fn rest_and_mcp_answer_alike_req_grd_14_1_e4a2(app: Application) {
    let user = User::factory().create().await.unwrap();
    let cases = [
        ("demo_notes.echo", json!({ "note": 1, "text": "hello" })),
        ("demo_notes.echo", json!({ "note": 403 })),
        ("demo_notes.echo", json!({ "note": 404 })),
        ("demo_notes.echo", json!({ "note": 1, "unknown": true })),
        ("demo_notes.show", json!({ "note": 2, "q": "x" })),
        ("demo_notes.replace", json!({ "note": 3, "text": "t" })),
        ("demo_notes.touch", json!({ "note": 4 })),
        ("demo_notes.remove", json!({ "note": 5 })),
        ("demo_notes.remove", json!({ "note": 404 })),
    ];
    for (name, input) in cases {
        let command = fixture(name);
        let (rest_status, rest_body) = rest(&app, &user, command, &input).await;
        let (mcp_status, mcp_body) = tool(&app, &user, command, &input).await;
        assert_eq!(
            rest_status, mcp_status,
            "{name} {input}: REST {rest_body} MCP {mcp_body}"
        );
        if rest_status < 300 {
            assert_eq!(rest_body, mcp_body, "{name} {input}");
            assert_eq!(rest_body["caller"], user.id, "runs with the caller");
        }
    }
}

#[laravel::test(app = with_the_highest_write_limit)]
async fn every_get_command_answers_alike_on_both_doors(app: Application) {
    let user = User::factory().create().await.unwrap();
    for command in registry::commands().into_iter().filter(|c| c.method == Method::Get) {
        let input: serde_json::Map<String, Value> = ulb_core::registry::path_params(command.path)
            .into_iter()
            .map(|param| (param.to_owned(), json!(1)))
            .collect();
        let input = Value::Object(input);
        let (rest_status, rest_body) = rest(&app, &user, command, &input).await;
        let (mcp_status, mcp_body) = tool(&app, &user, command, &input).await;
        assert_eq!(rest_status, mcp_status, "{}", command.name);
        if rest_status < 300 {
            assert_eq!(rest_body, mcp_body, "{}", command.name);
        }
    }
}

/// Generic over every write command of every bundle (finding of the
/// closing package of gitlab-sync, #17): an account without rights, an
/// empty body and objects that do not exist get the same refusal on both
/// doors, status and message. A command that checks its input or rights on one
/// door only fails here.
#[laravel::test(app = with_the_highest_write_limit)]
async fn every_write_command_refuses_alike_on_both_doors(app: Application) {
    let user = User::factory().create().await.unwrap();
    for command in registry::commands().into_iter().filter(|c| c.method != Method::Get) {
        let input: serde_json::Map<String, Value> = ulb_core::registry::path_params(command.path)
            .into_iter()
            .map(|param| (param.to_owned(), json!(999_999)))
            .collect();
        let input = Value::Object(input);
        let (rest_status, rest_body) = rest(&app, &user, command, &input).await;
        let (mcp_status, mcp_body) = tool(&app, &user, command, &input).await;
        assert_eq!(
            rest_status, mcp_status,
            "{}: REST {rest_body} MCP {mcp_body}",
            command.name
        );
        if rest_status >= 400 {
            // MCP repeats the status in its error object; REST has it in the
            // status line.
            let mut mcp_body = mcp_body;
            if let Some(object) = mcp_body.as_object_mut() {
                object.remove("status");
            }
            assert_eq!(rest_body, mcp_body, "{}", command.name);
        }
    }
}

#[laravel::test]
async fn a_server_error_reaches_mcp_without_details_req_ux_04_1_d716(app: Application) {
    let user = User::factory().create().await.unwrap();
    let params = json!({ "name": "demo_notes.echo", "arguments": { "note": 500 } });
    let (status, body) = mcp(&app, &user, "tools/call", Some("demo_notes.echo"), params).await;
    assert_eq!(status, 200);
    assert_eq!(body["error"]["code"], -32603);
    assert!(!body.to_string().contains("secret"));
}

#[laravel::test]
async fn a_path_that_contradicts_the_body_is_refused(app: Application) {
    let user = User::factory().create().await.unwrap();
    app.post("/api/demo-notes/1")
        .acting_as(&user)
        .json(json!({ "note": 2 }))
        .await
        .assert_status(422);
}

/// The views of a bundle: every route under its prefix, parameters set to 1.
/// The view paths of a bundle with `{space_id}` set to 7 and every other
/// parameter to 1; `true` marks a view in a space.
fn view_paths(app: &Application, prefix: &str) -> Vec<(String, bool)> {
    app.routes()
        .iter()
        .filter(|route| route.methods.iter().any(|method| method == "GET"))
        .filter(|route| ulb_core::registry::prefix_contains(prefix, &route.uri))
        .map(|route| {
            let path = route
                .uri
                .split('/')
                .map(|segment| match segment {
                    "{space_id}" => "7",
                    _ if segment.starts_with('{') => "1",
                    _ => segment,
                })
                .collect::<Vec<_>>()
                .join("/");
            (path, route.uri.contains("{space_id}"))
        })
        .collect()
}

/// Whether the view at `path` answers with its bundle's switch refusal
/// (`404` with the switch's message), as opposed to a page or the bundle's
/// own `404` for a space or object that does not exist.
async fn switch_refuses_view(app: &Application, user: &User, path: &str) -> bool {
    let response = app.get(path).acting_as(user).header("accept", "application/json").await;
    response.status().as_u16() == 404 && response.text().contains("is switched off")
}

/// Generic over every registered bundle: switched off, each of its
/// commands is refused on both doors, its tools disappear and each of its
/// views is gone; switched on again, none of that holds. A bundle whose
/// switch blocks nothing fails here.
#[laravel::test(app = with_the_highest_write_limit)]
async fn every_switch_blocks_every_command_and_view_of_its_bundle(app: Application) {
    let user = User::factory().create().await.unwrap();
    spaces_7_and_8(&user).await;
    for bundle in registry::bundles() {
        let commands: Vec<&Command> = registry::commands()
            .into_iter()
            .filter(|command| command.bundle == bundle.key)
            .collect();
        let views: Vec<(String, bool)> = registry::views()
            .into_iter()
            .filter(|views| views.bundle == bundle.key)
            .flat_map(|views| view_paths(&app, views.prefix))
            .collect();
        assert!(
            !commands.is_empty() || !views.is_empty(),
            "bundle {} offers nothing to switch",
            bundle.key
        );

        registry::set_switch(bundle.key, 0, false).await.unwrap();
        let refusal = json!({ "status": 403, "message": format!("bundle `{}` is switched off", bundle.key) });
        let listed = tool_names(&app, &user).await;
        for command in &commands {
            let input = generic_input(command);
            let (status, _) = rest(&app, &user, command, &input).await;
            assert_eq!(status, 403, "REST {} while off", command.name);
            assert_eq!(
                tool(&app, &user, command, &input).await,
                (403, refusal.clone()),
                "MCP {}",
                command.name
            );
            assert!(
                !listed.contains(&command.name.to_owned()),
                "{} listed while off",
                command.name
            );
        }
        for (path, _) in &views {
            assert!(switch_refuses_view(&app, &user, path).await, "{path} while off");
        }

        registry::set_switch(bundle.key, 0, true).await.unwrap();
        assert_space_switch_blocks(&app, &user, bundle.key, &commands, &views).await;
        let listed = tool_names(&app, &user).await;
        for command in &commands {
            let (status, body) = tool(&app, &user, command, &generic_input(command)).await;
            assert_ne!(
                (status, body),
                (403, refusal.clone()),
                "{} still refused when on",
                command.name
            );
            assert!(listed.contains(&command.name.to_owned()));
        }
        for (path, _) in &views {
            assert!(!switch_refuses_view(&app, &user, path).await, "{path} when on");
        }
    }
}

/// The bundles `key` needs, directly or through another, from the registry.
fn needs(key: &str) -> std::collections::BTreeSet<&'static str> {
    let mut all = std::collections::BTreeSet::new();
    let mut next = registry::depends_on(key).to_vec();
    while let Some(dependency) = next.pop() {
        if all.insert(dependency) {
            next.extend(registry::depends_on(dependency));
        }
    }
    all
}

/// Generic over every pair of registered bundles (#268): with bundle `off`
/// switched off for the instance, every command, tool and view of each
/// bundle that needs `off` (directly or through another) is gone too, naming
/// `off`; every other bundle keeps working. So each bundle stands on its
/// own except for what it declares in `depends_on`.
/// The pair walk calls every write command once per bundle: far more than
/// one account may write in a minute (#237).
fn with_the_highest_write_limit() -> Application {
    app::testing::configure()
        .with_env("WRITE_LIMIT_PER_MINUTE", "10000")
        .create()
}

#[laravel::test(app = with_the_highest_write_limit)]
async fn a_switched_off_bundle_switches_off_exactly_the_bundles_that_need_it(app: Application) {
    walk_every_pair(&app, 0).await;
}

#[laravel::test(app = with_the_highest_write_limit)]
async fn a_switched_off_bundle_switches_off_exactly_the_bundles_that_need_it_part_2(app: Application) {
    walk_every_pair(&app, 1).await;
}

#[laravel::test(app = with_the_highest_write_limit)]
async fn a_switched_off_bundle_switches_off_exactly_the_bundles_that_need_it_part_3(app: Application) {
    walk_every_pair(&app, 2).await;
}

#[laravel::test(app = with_the_highest_write_limit)]
async fn a_switched_off_bundle_switches_off_exactly_the_bundles_that_need_it_part_4(app: Application) {
    walk_every_pair(&app, 3).await;
}

/// The parts of the walk over every pair of bundles.
const PAIR_PARTS: usize = 4;

#[test]
fn every_part_of_the_pair_walk_is_a_test() {
    parts::assert_every_part_runs(include_str!("registry.rs"), "walk_every_pair(&app, ", PAIR_PARTS);
    let bundles = registry::bundles();
    assert!(
        bundles.iter().any(|bundle| !needs(bundle.key).is_empty()),
        "no bundle with a dependency is walked"
    );
}

async fn walk_every_pair(app: &Application, part: usize) {
    let user = User::factory().create().await.unwrap();
    spaces_7_and_8(&user).await;
    let bundles = registry::bundles();
    for off in parts::part_of(&bundles, part, PAIR_PARTS) {
        registry::set_switch(off.key, 0, false).await.unwrap();
        let listed = tool_names(app, &user).await;
        for bundle in &bundles {
            let gone = bundle.key == off.key || needs(bundle.key).contains(off.key);
            let message = if bundle.key == off.key {
                format!("bundle `{}` is switched off", bundle.key)
            } else {
                format!("bundle `{}` is switched off: it needs `{}`", bundle.key, off.key)
            };
            for command in registry::commands()
                .into_iter()
                .filter(|command| command.bundle == bundle.key)
            {
                let input = generic_input(command);
                let (status, body) = tool(app, &user, command, &input).await;
                let refused = status == 403
                    && body["message"]
                        .as_str()
                        .is_some_and(|text| text.contains("is switched off"));
                assert_eq!(
                    refused, gone,
                    "{} off: {} answers {status} {body}",
                    off.key, command.name
                );
                if gone {
                    assert_eq!(body["message"], json!(message), "{}", command.name);
                    assert_eq!(rest(app, &user, command, &input).await.0, 403, "REST {}", command.name);
                }
                assert_eq!(
                    listed.contains(&command.name.to_owned()),
                    !gone,
                    "{} listed",
                    command.name
                );
            }
            for views in registry::views().into_iter().filter(|views| views.bundle == bundle.key) {
                for (path, _) in view_paths(app, views.prefix) {
                    assert_eq!(
                        switch_refuses_view(app, &user, &path).await,
                        gone,
                        "{} off: {path}",
                        off.key
                    );
                }
            }
        }
        registry::set_switch(off.key, 0, true).await.unwrap();
    }
}

/// A space switch of a dependency switches its dependents off in that space
/// only (#268).
#[laravel::test]
async fn a_space_switch_of_a_dependency_holds_for_its_dependents_in_that_space(app: Application) {
    let user = User::factory().create().await.unwrap();
    spaces_7_and_8(&user).await;
    registry::set_switch(BUNDLE, 7, false).await.unwrap();
    let command = registry::command("demo_dependent.show").expect("fixture");
    // Note 701 lies in space 7, note 801 in space 8.
    let (status, body) = tool(&app, &user, command, &json!({ "note": 701 })).await;
    assert_eq!(
        (status, body["message"].clone()),
        (
            403,
            json!("bundle `demo-dependent` is switched off: it needs `demo-notes`")
        )
    );
    let (status, _) = tool(&app, &user, command, &json!({ "note": 801 })).await;
    assert_eq!(status, 200);
}

/// Spaces 7 and 8, both visible to `user`, so a bundle's views in a space
/// answer when on (they check the space themselves, as the chat page does),
/// and space 9 of a sibling team that `user` does not see.
async fn spaces_7_and_8(user: &User) {
    use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
    use laravel::model::create;
    let kind = create!(OrgUnitKind {
        key: "team",
        label: "Team",
        isolated: false,
        owns_services: true
    })
    .await
    .unwrap();
    laravel::db::query!("ALTER SEQUENCE spaces_id_seq RESTART WITH 7")
        .statement()
        .await
        .unwrap();
    let root = create!(OrgUnit {
        parent_id: None::<u64>,
        kind_id: kind.id,
        name: "Wurzel"
    })
    .await
    .unwrap();
    // Space 9's team is isolated, so it lies in another domain (ORG-01).
    let isolated = create!(OrgUnitKind {
        key: "institute",
        label: "Institut",
        isolated: true,
        owns_services: true
    })
    .await
    .unwrap();
    for name in ["Raum 7", "Raum 8", "Raum 9"] {
        let team = create!(OrgUnit {
            parent_id: Some(root.id),
            kind_id: if name == "Raum 9" { isolated.id } else { kind.id },
            name: name
        })
        .await
        .unwrap();
        if name != "Raum 9" {
            create!(OrgUnitMember {
                org_unit_id: team.id,
                user_id: user.id
            })
            .await
            .unwrap();
        }
        create!(app::spaces::Space {
            team_id: team.id,
            name: name,
            class: "V2"
        })
        .await
        .unwrap();
    }
}

/// Input for a generic call: `note` and every other path parameter 1, and
/// `space_id` 7 for commands in a space. Every path parameter is set, so
/// the REST path never has an empty segment (found with #18: an empty
/// `{link_id}` hit another route and answered `405`).
fn generic_input(command: &Command) -> Value {
    let mut input = json!({ "note": 1 });
    for param in ulb_core::registry::path_params(command.path) {
        input[param] = if param == "space_id" { json!(7) } else { json!(1) };
    }
    input
}

/// Space 7 switched off: every space-scoped command and view of the bundle
/// in space 7 is refused, the same in space 8 is not.
async fn assert_space_switch_blocks(
    app: &Application,
    user: &User,
    bundle: &str,
    commands: &[&Command],
    views: &[(String, bool)],
) {
    registry::set_switch(bundle, 7, false).await.unwrap();
    for command in commands.iter().filter(|c| c.path.contains("{space_id}")) {
        let input = generic_input(command);
        let (status, body) = tool(app, user, command, &input).await;
        assert_eq!(status, 403, "{} in space 7", command.name);
        assert!(
            body.to_string().contains("is switched off"),
            "{} in space 7: {body}",
            command.name
        );
        assert_eq!(
            rest(app, user, command, &input).await.0,
            403,
            "{} in space 7",
            command.name
        );
        let mut other = input.clone();
        other["space_id"] = json!(8);
        // Not refused by the switch; a 403 for a missing right (a command
        // that needs `spaces.manage`, found with #50) is another refusal.
        let (status, body) = tool(app, user, command, &other).await;
        assert!(
            !(status == 403 && body.to_string().contains("is switched off")),
            "{} in space 8: {body}",
            command.name
        );
    }
    for (path, _) in views.iter().filter(|(_, in_space)| *in_space) {
        assert!(switch_refuses_view(app, user, path).await, "{path}");
        let other = path.replacen("/7", "/8", 1);
        assert!(!switch_refuses_view(app, user, &other).await, "{other}");
    }
    registry::set_switch(bundle, 7, true).await.unwrap();
}

#[laravel::test]
async fn a_space_switch_blocks_only_that_space(app: Application) {
    let user = User::factory().create().await.unwrap();
    spaces_7_and_8(&user).await;
    registry::set_switch(BUNDLE, 7, false).await.unwrap();
    let echo = fixture("demo_notes.space_echo");
    assert_eq!(
        rest(&app, &user, echo, &json!({ "note": 1, "space_id": 7 })).await.0,
        403
    );
    assert_eq!(
        tool(&app, &user, echo, &json!({ "note": 1, "space_id": 7 })).await.0,
        403
    );
    assert_eq!(
        rest(&app, &user, echo, &json!({ "note": 1, "space_id": 8 })).await.0,
        201
    );
    assert_eq!(
        tool(&app, &user, echo, &json!({ "note": 1 })).await.0,
        422,
        "the space cannot be left out"
    );
    assert!(!fixture("demo_notes.echo").path.contains("space"));
    assert!(
        tool_names(&app, &user)
            .await
            .contains(&"demo_notes.space_echo".to_owned()),
        "listed: on for the instance"
    );
    app.get("/demo-notes/spaces/7")
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get("/demo-notes/spaces/8")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("space notes");
    app.get("/demo-notes").acting_as(&user).await.assert_ok();
}

/// #216: a view that addresses an object by its own id, without
/// `{space_id}`, obeys the switch of the object's space, as commands do.
#[laravel::test]
async fn a_space_switch_blocks_views_of_objects_of_that_space(app: Application) {
    let user = User::factory().create().await.unwrap();
    registry::set_switch(BUNDLE, 7, false).await.unwrap();
    app.get("/demo-notes/notes/701")
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get("/demo-notes/notes/801")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see("one note");
    app.get("/demo-notes/notes/1").acting_as(&user).await.assert_ok();
    app.get("/demo-notes/notes/404")
        .acting_as(&user)
        .await
        .assert_not_found();
    app.get("/demo-notes/tags/701").acting_as(&user).await.assert_ok();
    // A guest is sent to sign in before the hook runs; nothing tells them
    // whether note 701 exists.
    app.get("/demo-notes/notes/701").await.assert_redirect_to("/login");
    app.get("/demo-notes/notes/801").await.assert_redirect_to("/login");
    registry::set_switch(BUNDLE, 7, true).await.unwrap();
    app.get("/demo-notes/notes/701").acting_as(&user).await.assert_ok();
    registry::set_switch(BUNDLE, 0, false).await.unwrap();
    app.get("/demo-notes/notes/1").acting_as(&user).await.assert_not_found();
    app.get("/demo-notes/tags/1").acting_as(&user).await.assert_not_found();
}

/// #216, generic over every bundle: each parameter of each view route is
/// `{space_id}` or declared in the bundle's `Views::params`, and at most
/// one object parameter stands without `{space_id}`. Otherwise the view
/// would answer `500` (the middleware fails closed).
#[laravel::test]
async fn every_view_parameter_of_a_bundle_declares_its_space(app: Application) {
    let mut seen = 0;
    for views in registry::views()
        .into_iter()
        .filter(|views| views.bundle != ulb_core::registry::CORE)
    {
        for route in app
            .routes()
            .iter()
            .filter(|route| ulb_core::registry::prefix_contains(views.prefix, &route.uri))
        {
            let params = ulb_core::registry::path_params(&route.uri);
            let mut objects = 0;
            for param in &params {
                if *param == ulb_core::registry::SPACE {
                    continue;
                }
                match views.param(param) {
                    Some(SpaceOf::Object(_)) => objects += 1,
                    Some(SpaceOf::Instance) => {}
                    Some(SpaceOf::Path) | None => panic!("{}: `{{{param}}}` declares no space", route.uri),
                }
                seen += 1;
            }
            assert!(
                objects <= 1 || params.contains(&ulb_core::registry::SPACE),
                "{}: two object parameters and no `{{space_id}}`",
                route.uri
            );
        }
    }
    assert!(seen >= 2, "the fixture's object and instance parameters are walked");
}

/// Three write commands a minute per account, so the limit is reached fast (#237).
fn with_a_low_write_limit() -> Application {
    app::testing::configure()
        .with_env("WRITE_LIMIT_PER_MINUTE", "3")
        .create()
}

/// #237, generic over every registered write command: the fourth write of
/// one account in a minute is refused with `429` on both doors, a `GET` of
/// the same account is not, and another account is not affected.
#[laravel::test(app = with_a_low_write_limit)]
async fn every_write_command_is_limited_per_account_on_both_doors(app: Application) {
    let writes: Vec<&Command> = registry::commands()
        .into_iter()
        .filter(|command| command.method != Method::Get)
        .collect();
    assert!(writes.len() > 5, "the core and the fixture have write commands");
    let show = fixture("demo_notes.show");
    for command in writes {
        let user = User::factory().create().await.unwrap();
        // Every path parameter is filled, so the route is found.
        let mut input = generic_input(command);
        for param in ulb_core::registry::path_params(command.path) {
            if input.get(param).is_none() {
                input[param] = json!(1);
            }
        }
        for (round, by_mcp) in [false, true, false].into_iter().enumerate() {
            let status = if by_mcp {
                tool(&app, &user, command, &input).await.0
            } else {
                rest(&app, &user, command, &input).await.0
            };
            assert_ne!(status, 429, "{} call {} is within the limit", command.name, round + 1);
        }
        let (status, body) = rest(&app, &user, command, &input).await;
        assert_eq!(status, 429, "{} over REST: {body}", command.name);
        let (status, body) = tool(&app, &user, command, &input).await;
        assert_eq!(status, 429, "{} over MCP: {body}", command.name);
        assert_eq!(
            rest(&app, &user, show, &json!({ "note": 1 })).await.0,
            200,
            "a GET is not limited"
        );
        let other = User::factory().create().await.unwrap();
        assert_ne!(
            rest(&app, &other, command, &input).await.0,
            429,
            "{}: another account",
            command.name
        );
    }
}

/// #237: a refused write runs nothing; the fixture's note 500 would fail
/// with a server error if the command ran.
#[laravel::test(app = with_a_low_write_limit)]
async fn a_write_over_the_limit_runs_nothing(app: Application) {
    let user = User::factory().create().await.unwrap();
    let echo = fixture("demo_notes.echo");
    for _ in 0..3 {
        assert_eq!(rest(&app, &user, echo, &json!({ "note": 1 })).await.0, 201);
    }
    assert_eq!(rest(&app, &user, echo, &json!({ "note": 500 })).await.0, 429);
    let response = app.post("/api/demo-notes/1").acting_as(&user).json(json!({})).await;
    response.assert_status(429);
    assert!(
        response.headers().contains_key("retry-after"),
        "REST says when to retry"
    );
}

#[test]
#[should_panic(expected = "`WRITE_LIMIT_PER_MINUTE` must be a whole number from 1 to 10000, not `0`")]
fn a_write_limit_of_zero_stops_the_start() {
    let _app = app::testing::configure()
        .with_env("WRITE_LIMIT_PER_MINUTE", "0")
        .create();
}

/// #276: generic over every command in a space, of every bundle: a space
/// the caller does not see answers exactly as an unknown space, on both
/// doors, whether the bundle is switched off there or not. A refusal that
/// names the switch would tell that the hidden space exists.
#[laravel::test(app = with_the_highest_write_limit)]
async fn a_hidden_space_answers_like_an_unknown_one(app: Application) {
    const HIDDEN: u64 = 9;
    const UNKNOWN: u64 = 999;
    let user = User::factory().create().await.unwrap();
    spaces_7_and_8(&user).await;
    let in_space: Vec<&Command> = registry::commands()
        .into_iter()
        .filter(|command| command.path.contains("{space_id}"))
        .collect();
    assert!(
        in_space.iter().any(|command| command.bundle != BUNDLE),
        "the walk reaches real bundles"
    );
    for command in in_space {
        let answers = async |space: u64| {
            let mut input = generic_input(command);
            input["space_id"] = json!(space);
            (
                rest(&app, &user, command, &input).await,
                tool(&app, &user, command, &input).await,
            )
        };
        for space in [HIDDEN, UNKNOWN] {
            registry::set_switch(command.bundle, space, false).await.unwrap();
        }
        let (hidden, unknown) = (answers(HIDDEN).await, answers(UNKNOWN).await);
        assert_eq!(hidden, unknown, "{} switched off", command.name);
        if command.bundle != ulb_core::registry::CORE {
            assert_eq!(hidden.1.0, 404, "{} switched off", command.name);
        }
        for space in [HIDDEN, UNKNOWN] {
            registry::set_switch(command.bundle, space, true).await.unwrap();
        }
        // The fixture's commands do not check visibility; real ones must.
        if command.bundle != BUNDLE {
            assert_eq!(
                answers(HIDDEN).await,
                answers(UNKNOWN).await,
                "{} switched on",
                command.name
            );
        }
    }
    // A command that finds the space through its object: the same.
    registry::set_switch(BUNDLE, HIDDEN, false).await.unwrap();
    let show = fixture("demo_notes.show");
    assert_eq!(
        tool(&app, &user, show, &json!({ "note": 901 })).await,
        tool(&app, &user, show, &json!({ "note": 404 })).await,
    );
    assert_eq!(rest(&app, &user, show, &json!({ "note": 901 })).await.0, 404);
    // A space the caller sees still names the switch.
    registry::set_switch(BUNDLE, 7, false).await.unwrap();
    assert_eq!(rest(&app, &user, show, &json!({ "note": 701 })).await.0, 403);
}

/// #205: a command that addresses an object by its own id, without
/// `{space_id}`, obeys the switch of the object's space on both doors.
#[laravel::test]
async fn a_space_switch_blocks_commands_on_objects_of_that_space(app: Application) {
    let user = User::factory().create().await.unwrap();
    spaces_7_and_8(&user).await;
    registry::set_switch(BUNDLE, 7, false).await.unwrap();
    let refusal = json!({ "status": 403, "message": format!("bundle `{BUNDLE}` is switched off") });
    for name in ["demo_notes.show", "demo_notes.echo", "demo_notes.remove"] {
        let command = fixture(name);
        assert!(!command.path.contains("{space_id}"), "{name} addresses its object only");
        let in_seven = json!({ "note": 701 });
        assert_eq!(
            rest(&app, &user, command, &in_seven).await.0,
            403,
            "REST {name} in space 7"
        );
        assert_eq!(
            tool(&app, &user, command, &in_seven).await,
            (403, refusal.clone()),
            "MCP {name} in space 7"
        );
        for other in [801, 1] {
            let input = json!({ "note": other });
            assert_eq!(
                rest(&app, &user, command, &input).await.0,
                command.status,
                "REST {name} note {other}"
            );
            assert_eq!(
                tool(&app, &user, command, &input).await.0,
                command.status,
                "MCP {name} note {other}"
            );
        }
    }
    let show = fixture("demo_notes.show");
    assert_eq!(
        rest(&app, &user, show, &json!({ "note": 404 })).await.0,
        404,
        "the hook answers for an unknown object before the switch"
    );
    registry::set_switch(BUNDLE, 7, true).await.unwrap();
    assert_eq!(rest(&app, &user, show, &json!({ "note": 701 })).await.0, 200);
}

/// The instance switch is read before an object hook: an off bundle refuses
/// a command or view on an unknown object alike, so the refusal tells
/// nothing about the object and generic tests need no real one.
#[laravel::test]
async fn an_off_bundle_refuses_before_its_object_hook_runs(app: Application) {
    let user = User::factory().create().await.unwrap();
    registry::set_switch(BUNDLE, ulb_core::registry::INSTANCE, false)
        .await
        .unwrap();
    let refusal = json!({ "status": 403, "message": format!("bundle `{BUNDLE}` is switched off") });
    let show = fixture("demo_notes.show");
    for note in [404, 701] {
        let input = json!({ "note": note });
        assert_eq!(rest(&app, &user, show, &input).await.0, 403, "REST note {note}");
        assert_eq!(
            tool(&app, &user, show, &input).await,
            (403, refusal.clone()),
            "MCP note {note}"
        );
        assert!(
            switch_refuses_view(&app, &user, &format!("/demo-notes/notes/{note}")).await,
            "view note {note}"
        );
    }
    registry::set_switch(BUNDLE, ulb_core::registry::INSTANCE, true)
        .await
        .unwrap();
    assert_eq!(rest(&app, &user, show, &json!({ "note": 404 })).await.0, 404);
}

/// Every bundle crate's glue registers its `BundleEntry` under the crate's
/// directory name (registry risk R8, `okf/ops/bundles.md`): a bundle whose
/// glue is missing or misnamed fails here, not silently at run time.
#[test]
fn every_bundle_crate_registers_its_bundle() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/bundles");
    let registered: Vec<&str> = registry::bundles().into_iter().map(|bundle| bundle.key).collect();
    let mut crates = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("crates/bundles").flatten() {
        // A declared stub (`lib.rs` of comments only) has no glue yet.
        let lib = std::fs::read_to_string(entry.path().join("src/lib.rs")).unwrap_or_default();
        let stub = lib
            .lines()
            .all(|line| line.trim().is_empty() || line.trim_start().starts_with("//"));
        if entry.path().join("Cargo.toml").is_file() && !stub {
            crates.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    let missing: Vec<&String> = crates
        .iter()
        .filter(|key| !registered.contains(&key.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "bundle crates without a registered BundleEntry: {missing:?}"
    );
    assert!(
        crates.iter().any(|key| key == "gitlab-sync"),
        "the walk sees the crates: {crates:?}"
    );
}

/// Off for the instance, a command is refused before its hook runs: an
/// unknown object answers like a known one (found with #18).
#[laravel::test]
async fn an_instance_switch_refuses_before_the_hook(app: Application) {
    let user = User::factory().create().await.unwrap();
    let show = fixture("demo_notes.show");
    registry::set_switch(BUNDLE, 0, false).await.unwrap();
    for note in [404, 701] {
        assert_eq!(
            rest(&app, &user, show, &json!({ "note": note })).await.0,
            403,
            "note {note}"
        );
    }
    registry::set_switch(BUNDLE, 0, true).await.unwrap();
    assert_eq!(rest(&app, &user, show, &json!({ "note": 404 })).await.0, 404);
}

#[laravel::test]
async fn the_registry_lists_bundles_switches_and_commands(app: Application) {
    let user = User::factory().create().await.unwrap();
    registry::set_switch(BUNDLE, 7, false).await.unwrap();
    let response = app
        .get("/api/registry")
        .acting_as(&user)
        .header("accept", "application/json")
        .await;
    response.assert_ok();
    let body = response.json();
    let bundle = body["bundles"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|bundle| bundle["key"] == BUNDLE)
        .cloned();
    assert_eq!(
        bundle,
        Some(json!({
            "key": BUNDLE, "description": "Fixture of tests/registry.rs", "depends_on": [],
            "on": true, "off_by": null, "spaces": [{ "space_id": 7, "on": false }],
        }))
    );
    registry::set_switch(BUNDLE, 0, false).await.unwrap();
    let body = app
        .get("/api/registry")
        .acting_as(&user)
        .header("accept", "application/json")
        .await
        .json();
    let dependent = body["bundles"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|bundle| bundle["key"] == DEPENDENT)
        .cloned();
    assert_eq!(
        dependent
            .as_ref()
            .map(|bundle| (bundle["on"].clone(), bundle["off_by"].clone())),
        Some((json!(false), json!(BUNDLE)))
    );
    // A bundle lists only its own space switches, never the instance switch.
    assert_eq!(dependent.map(|bundle| bundle["spaces"].clone()), Some(json!([])));
    let own = body["bundles"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|bundle| bundle["key"] == BUNDLE)
        .map(|bundle| bundle["spaces"].clone());
    assert_eq!(own, Some(json!([{ "space_id": 7, "on": false }])));
    assert!(body["commands"].as_array().into_iter().flatten().any(|command| {
        *command
            == json!({
                "name": "demo_notes.echo", "bundle": BUNDLE, "method": "POST",
                "path": "/api/demo-notes/{note}", "description": "Echo",
            })
    }));
}

#[laravel::test]
async fn commands_and_mcp_need_a_signed_in_caller(app: Application) {
    app.get("/api/registry")
        .header("accept", "application/json")
        .await
        .assert_unauthorized();
    app.post("/mcp")
        .json(mcp_request(1, "tools/list", json!({})))
        .await
        .assert_unauthorized();
}

#[laravel::test]
async fn the_endpoint_speaks_the_stateless_revision(app: Application) {
    let user = User::factory().create().await.unwrap();
    let (status, body) = mcp(&app, &user, "server/discover", None, json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(body["result"]["supportedVersions"], json!([MODERN]));
    assert_eq!(
        body["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "ulb-better-erp"
    );

    let (status, body) = mcp(
        &app,
        &user,
        "tools/call",
        Some("other"),
        json!({ "name": "demo_notes.echo" }),
    )
    .await;
    assert_eq!((status, body["error"]["code"].clone()), (400, json!(-32020)));

    let (status, body) = mcp(
        &app,
        &user,
        "tools/call",
        Some("missing.tool"),
        json!({ "name": "missing.tool" }),
    )
    .await;
    assert_eq!((status, body["error"]["code"].clone()), (400, json!(-32602)));
}

#[laravel::test]
async fn the_endpoint_refuses_other_origins_get_and_delete(app: Application) {
    let user = User::factory().create().await.unwrap();
    app.post("/mcp")
        .acting_as(&user)
        .header("origin", "https://evil.example")
        .json(mcp_request(1, "tools/list", json!({})))
        .await
        .assert_forbidden();
    // No sign-in needed to learn that only POST exists.
    app.get("/mcp").await.assert_status(405).assert_header("allow", "POST");
    app.delete("/mcp")
        .await
        .assert_status(405)
        .assert_header("allow", "POST");
    let accepted = app
        .post("/mcp")
        .acting_as(&user)
        .json(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))
        .await;
    accepted.assert_status(202);
    assert_eq!(accepted.text(), "");
}

#[laravel::test]
async fn a_legacy_client_initializes_without_a_session(app: Application) {
    let user = User::factory().create().await.unwrap();
    let response = app
        .post("/mcp")
        .acting_as(&user)
        .json(
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-11-25" } }),
        )
        .await;
    response.assert_ok().assert_header_missing("mcp-session-id");
    assert_eq!(response.json()["result"]["protocolVersion"], "2025-11-25");
}

#[laravel::test]
async fn the_console_switches_bundles(app: Application) {
    app.command(&format!("bundle:switch {BUNDLE} off"))
        .await
        .assert_successful()
        .assert_error_output_contains("is off for the instance");
    assert_eq!(
        registry::all_switches()
            .await
            .unwrap()
            .into_iter()
            .filter(|switch| switch.bundle == BUNDLE)
            .collect::<Vec<_>>(),
        [ulb_core::registry::Switch {
            bundle: BUNDLE.into(),
            space: 0,
            enabled: false
        }]
    );
    app.command(&format!("bundle:switch {BUNDLE} on --space 7"))
        .await
        .assert_successful()
        .assert_error_output_contains("is on for space 7");
    app.command(&format!("bundle:switch {BUNDLE} off --space 7"))
        .await
        .assert_successful();
    app.command("bundle:list")
        .await
        .assert_successful()
        .assert_output_contains(&format!("{BUNDLE} off Fixture of tests/registry.rs (space 7: off)"));
    // A dependent bundle shows which bundle keeps it off (#268).
    app.command("bundle:list")
        .await
        .assert_output_contains(&format!("{DEPENDENT} off (needs {BUNDLE}) Fixture"));
    app.command(&format!("bundle:switch {BUNDLE} on"))
        .await
        .assert_successful();
    app.command("bundle:list")
        .await
        .assert_output_contains(&format!("{BUNDLE} on Fixture"));
    app.command(&format!("bundle:switch {BUNDLE} maybe"))
        .await
        .assert_exit_code(1);
    app.command("bundle:switch core off").await.assert_exit_code(1);
}

/// A value of the declared type for every required property: what a client
/// that reads only the schema sends.
fn schema_input(command: &Command) -> Value {
    let schema = (command.input_schema)();
    let required = schema["required"].as_array().cloned().unwrap_or_default();
    let input: serde_json::Map<String, Value> = required
        .iter()
        .filter_map(Value::as_str)
        .map(|name| {
            let value = match schema["properties"][name]["type"].as_str() {
                Some("integer" | "number") => json!(1),
                Some("boolean") => json!(false),
                Some("array") => json!([]),
                Some("object") => json!({}),
                _ => json!("abcd"),
            };
            (name.to_owned(), value)
        })
        .collect();
    Value::Object(input)
}

/// The schema is the contract MCP clients read: a field the command needs
/// but the schema does not mark `required` must not exist. A call with
/// exactly the required fields may be refused for its values, never for a
/// field it left out.
#[laravel::test(app = with_the_highest_write_limit)]
async fn every_needed_field_is_declared_required(app: Application) {
    let user = User::factory().create().await.unwrap();
    for command in registry::commands() {
        let input = schema_input(command);
        let (status, body) = rest(&app, &user, command, &input).await;
        if status != 422 {
            continue;
        }
        let message = body["message"].as_str().unwrap_or_default();
        assert!(
            !message.contains("missing field"),
            "{}: {message} (declare it in input_schema.required)",
            command.name
        );
        let undeclared: Vec<&String> = body["errors"]
            .as_object()
            .into_iter()
            .flat_map(|errors| errors.keys())
            // A nested field (`definition.states`) is required by the
            // schema of its parent (#882), which the input gives.
            .filter(|field| input.get(field.split('.').next().unwrap_or_default()).is_none())
            .collect();
        assert!(
            undeclared.is_empty(),
            "{}: refused for {undeclared:?}, which the schema does not require: {body}",
            command.name
        );
    }
}

/// `Call::valid` checks an input's rules, not its request-level
/// `authorize`: commands have no HTTP request on the MCP door. Rights
/// checks therefore live in the command's `run` (okf/architecture/registry.md
/// R11); an input that relies on `authorize` would pass unchecked on both
/// doors.
#[test]
fn no_input_relies_on_request_authorization() {
    fn scan(dir: &std::path::Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).expect("readable source dir").flatten() {
            let path = entry.path();
            if path.is_dir() {
                scan(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = std::fs::read_to_string(&path).expect("readable source file");
                for (number, line) in text.lines().enumerate() {
                    if line.contains("validate(authorize") || line.contains("impl ValidatesRequest") {
                        found.push(format!("{}:{}: {}", path.display(), number + 1, line.trim()));
                    }
                }
            }
        }
    }
    let mut found = Vec::new();
    scan(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(
        found.is_empty(),
        "move these rights checks into the command's run: {found:#?}"
    );
}

/// The core has no switch (`okf/architecture/bundles.md`, #5): even a stored
/// row that switches `core` off for the instance and for space 7 leaves
/// every core command listed and callable on both doors and every core view
/// answering as before. Generic over every command and view of the core.
#[laravel::test(app = with_the_highest_write_limit)]
async fn the_core_cannot_be_switched_off(app: Application) {
    let user = User::factory().create().await.unwrap();
    let commands: Vec<&Command> = registry::commands()
        .into_iter()
        .filter(|command| command.bundle == ulb_core::registry::CORE)
        .collect();
    let views: Vec<(String, bool)> = registry::views()
        .into_iter()
        .filter(|views| views.bundle == ulb_core::registry::CORE)
        .flat_map(|views| view_paths(&app, views.prefix))
        .collect();
    assert!(!commands.is_empty(), "the core registers commands");
    assert!(!views.is_empty(), "the core registers views");
    let mut before = Vec::new();
    for (path, _) in &views {
        before.push(app.get(path).acting_as(&user).await.status().as_u16());
    }

    registry::set_switch(ulb_core::registry::CORE, 0, false).await.unwrap();
    registry::set_switch(ulb_core::registry::CORE, 7, false).await.unwrap();
    let refusal = json!({ "status": 403, "message": "bundle `core` is switched off" });
    let listed = tool_names(&app, &user).await;
    for command in &commands {
        let input = generic_input(command);
        assert!(listed.contains(&command.name.to_owned()), "{} not listed", command.name);
        let (status, body) = rest(&app, &user, command, &input).await;
        assert!(
            !(status == 403 && body.to_string().contains("switched off")),
            "REST {}: {body}",
            command.name
        );
        assert_ne!(
            tool(&app, &user, command, &input).await,
            (403, refusal.clone()),
            "MCP {}",
            command.name
        );
    }
    for ((path, _), status) in views.iter().zip(before) {
        assert_eq!(app.get(path).acting_as(&user).await.status().as_u16(), status, "{path}");
    }
}

/// Every test here that walks all commands and sends them runs with a
/// configured write limit (`with_the_highest_write_limit`, or the low one
/// of the limit tests), so a growing registry never turns the walk into
/// `429`s (found when #52 added `tickets.pull`).
#[test]
fn every_walk_over_all_commands_sets_its_write_limit() {
    let source = include_str!("registry.rs");
    let unset: Vec<&str> = source
        .split("\n#[laravel::test")
        .skip(1)
        .filter(|block| {
            let body = block.split("\n}\n").next().unwrap_or_default();
            body.contains("walk_every_pair(&app")
                || body.contains("registry::commands()") && (body.contains("rest(&app") || body.contains("tool(&app"))
        })
        .filter(|block| {
            !block.starts_with("(app = with_the_highest_write_limit)")
                && !block.starts_with("(app = with_a_low_write_limit)")
        })
        .map(|block| {
            block
                .split("async fn ")
                .nth(1)
                .and_then(|rest| rest.split('(').next())
                .unwrap_or("?")
        })
        .collect();
    assert_eq!(
        unset,
        Vec::<&str>::new(),
        "use #[laravel::test(app = with_the_highest_write_limit)]"
    );
}
