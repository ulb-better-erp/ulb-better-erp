//! The registry (#13, S9, GRD-14, INT-01, INT-02): bundles, their commands
//! and views register themselves with `inventory::submit!` in their own
//! files; no shared list names them (`okf/architecture/registry.md`,
//! pattern `okf/architecture/patterns/runtime-self-registration.md`).
//!
//! * A [`Command`] is the one implementation of an action. The registry
//!   mounts it as a REST route under its path and lists it as an MCP tool
//!   under its name; both doors call [`execute`] with the signed-in caller,
//!   so they cannot differ in rights or checks.
//! * A [`Views`] entry is a bundle's page routes; the registry wraps them in
//!   the bundle's switch.
//! * A [`BundleEntry`] declares a bundle; each has a switch per instance and space.

mod commands;
mod console;
pub mod demo;
pub mod fields;
mod gate;
pub mod lifecycle;
pub mod limit;
mod mcp;
pub mod navigation;
pub mod reader;
mod rest;
pub mod search;
pub mod status;
mod switches;
pub mod tallies;

use std::future::Future;
use std::pin::Pin;

use laravel::prelude::*;
use laravel::validation::Validate;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use ulb_core::registry::{self as rules, CommandSpec, SpaceSource};

pub use navigation::NavEntry;
pub use switches::{BundleSwitch, all_switches, set_switch, switched_off_view};

use crate::models::User;

/// HTTP method of a command's REST route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Reads, no change.
    Get,
    /// Creates or runs an action.
    Post,
    /// Replaces.
    Put,
    /// Changes part of a resource.
    Patch,
    /// Deletes.
    Delete,
}

impl Method {
    /// Upper-case name, as HTTP writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }

    /// Whether the input comes from the query string instead of a body.
    #[must_use]
    pub const fn reads_query(self) -> bool {
        matches!(self, Self::Get | Self::Delete)
    }
}

/// What a command's implementation returns.
pub type CommandFuture = Pin<Box<dyn Future<Output = laravel::Result<Value>> + Send>>;

/// One action of a bundle or of the core, reachable through REST and MCP.
#[derive(Debug)]
pub struct Command {
    /// Bundle key, or `"core"` for parts of the core.
    pub bundle: &'static str,
    /// Unique name and MCP tool name, such as `org.units.store`.
    pub name: &'static str,
    /// REST method.
    pub method: Method,
    /// REST path under `/api/`; `{param}` placeholders are input fields.
    pub path: &'static str,
    /// HTTP status of a successful REST answer (`200`, `201`).
    pub status: u16,
    /// What the command does, for people and models.
    pub description: &'static str,
    /// JSON Schema of the input object.
    pub input_schema: fn() -> Value,
    /// The implementation. It checks the caller's rights itself and fails
    /// with the HTTP status REST answers (`403`, `404`, `422`).
    pub run: fn(Call) -> CommandFuture,
}

inventory::collect!(Command);

/// What a [`SpaceOf::Object`] hook returns: the space of the addressed
/// object, or `None` when the object belongs to no space.
pub type SpaceFuture<'a> = Pin<Box<dyn Future<Output = laravel::Result<Option<u64>>> + Send + 'a>>;

/// A hook that loads the object a call addresses and returns its space.
pub type SpaceHook = for<'a> fn(&'a Call) -> SpaceFuture<'a>;

/// How a bundle command finds the space whose switch decides (#205).
#[derive(Debug, Clone, Copy)]
pub enum SpaceOf {
    /// The path parameter `{space_id}`; the command still checks that its
    /// object lies in that space (else `404`).
    Path,
    /// Loads the object the input addresses and returns its space. Runs
    /// before the switch check and the command, so it answers `404` both
    /// for an unknown object and for one the caller may not see; otherwise
    /// the switch refusal would tell them it exists.
    Object(SpaceHook),
    /// Touches no object of a space; only the instance switch counts. The
    /// start check refuses it for a command that takes an object id.
    Instance,
}

impl SpaceOf {
    /// What the core's rules check about it.
    #[must_use]
    pub const fn source(self) -> SpaceSource {
        match self {
            Self::Path => SpaceSource::Path,
            Self::Object(_) => SpaceSource::Object,
            Self::Instance => SpaceSource::Instance,
        }
    }
}

/// How the bundle command `command` finds its space. Every command of a
/// bundle has exactly one, the core's commands none (start check). Lives
/// next to the command, registered with `inventory::submit!` like it.
#[derive(Debug)]
pub struct CommandSpace {
    /// The command's name.
    pub command: &'static str,
    /// Where its space comes from.
    pub space: SpaceOf,
}

inventory::collect!(CommandSpace);

/// The space declaration of the command called `name`.
#[must_use]
pub fn space_of(name: &str) -> Option<SpaceOf> {
    inventory::iter::<CommandSpace>
        .into_iter()
        .find(|declared| declared.command == name)
        .map(|declared| declared.space)
}

/// A `GET` command whose answer a pipeline may load as a source (#604,
/// P15): a source's `api` must name exactly one command declared so.
/// Lives next to the command, registered with `inventory::submit!` like it.
#[derive(Debug)]
pub struct SourceOf {
    /// The command's name.
    pub command: &'static str,
    /// What its answer carries, which decides the source's class.
    pub carries: Carries,
}

inventory::collect!(SourceOf);

/// What the answer of a [`SourceOf`] command carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carries {
    /// The data of the one catalog service its path names, by the
    /// command's `ServiceAnswer`; that service must be among the source
    /// node's services.
    Service,
    /// Rows of a fixed class not tied to one service: the source's class
    /// is never below it.
    Class(ulb_core::InformationClass),
}

/// A read command that names no persons, with the reason (RCH-02). Lives
/// next to the command, registered with `inventory::submit!` like it, so a
/// new read command declares it in its own file instead of a shared list in
/// `tests/roles.rs` (#279). A read command that shows persons is listed in
/// that test's `PERSON_VIEWS` and gets the RCH-02 test there.
#[derive(Debug)]
pub struct ShowsNoPersons {
    /// The command's name.
    pub command: &'static str,
    /// Why its answer names no persons, or who may see the ones it names.
    pub reason: &'static str,
}

inventory::collect!(ShowsNoPersons);

/// A command the in-app agent is never offered, whatever the allow-list
/// says: its input carries a secret that must not reach a language model
/// (PIPE-16.3). `tests/bi_pipeline_secrets.rs` checks that every command whose input
/// names a secret value declares this.
#[derive(Debug)]
pub struct NeverForAgent {
    /// The command's name.
    pub command: &'static str,
    /// Why a model must not call it.
    pub reason: &'static str,
}

inventory::collect!(NeverForAgent);

/// Whether the command `name` is declared [`NeverForAgent`].
#[must_use]
pub fn never_for_agent(name: &str) -> bool {
    inventory::iter::<NeverForAgent>
        .into_iter()
        .any(|entry| entry.command == name)
}

/// A read command of a space whose answer is the same for every reader of
/// that space: it depends on nothing the caller alone holds (a right, a
/// membership, an own record), once persons are hidden
/// (`org::without_persons`). Only such a read is offered to the in-app
/// agent in a space, where everyone reads the answer (#1073). Declared
/// next to the command after reading what it answers.
#[derive(Debug)]
pub struct SameForReaders {
    /// The command's name.
    pub command: &'static str,
    /// Why every reader of the space gets the same answer.
    pub reason: &'static str,
}

inventory::collect!(SameForReaders);

/// Every [`SameForReaders`] declaration.
#[must_use]
pub fn same_for_readers() -> Vec<&'static SameForReaders> {
    inventory::iter::<SameForReaders>.into_iter().collect()
}

/// Every [`ShowsNoPersons`] declaration.
#[must_use]
pub fn shows_no_persons() -> Vec<&'static ShowsNoPersons> {
    inventory::iter::<ShowsNoPersons>.into_iter().collect()
}

/// A bundle's page routes, registered under the bundle's own prefix and
/// switch: when the bundle is off for the instance, or for the space of
/// the route (its `{space_id}`, or the space of the object a parameter
/// addresses, #216), every route under the prefix answers `404`.
#[derive(Debug)]
pub struct Views {
    /// Bundle key.
    pub bundle: &'static str,
    /// Path prefix of every view of the bundle, such as `/tickets`.
    pub prefix: &'static str,
    /// Adds the routes (in the `web` group).
    pub routes: fn(&mut Router),
    /// How each route parameter other than `{space_id}` finds the space
    /// whose switch decides (#216): [`SpaceOf::Object`] for an object id,
    /// [`SpaceOf::Instance`] for a parameter that addresses nothing in a
    /// space. A route with `{space_id}` takes that space; one without
    /// parameters only the instance switch. The core's views need none.
    pub params: &'static [ViewParam],
}

/// One route parameter of a bundle's views and where its space comes from.
#[derive(Debug, Clone, Copy)]
pub struct ViewParam {
    /// The parameter's name in the route, such as `ticket` of `{ticket}`.
    pub name: &'static str,
    /// [`SpaceOf::Object`] or [`SpaceOf::Instance`]; [`SpaceOf::Path`] is
    /// only `{space_id}` itself and refused here.
    pub space: SpaceOf,
}

impl Views {
    /// How the parameter `name` finds its space, if declared.
    #[must_use]
    pub fn param(&self, name: &str) -> Option<SpaceOf> {
        self.params
            .iter()
            .find(|param| param.name == name)
            .map(|param| param.space)
    }
}

inventory::collect!(Views);

/// A feature bundle as the registry knows it.
#[derive(Debug)]
pub struct BundleEntry {
    /// Key, 4 to 32 characters of a-z, 0-9, '-'.
    pub key: &'static str,
    /// Keys of the bundles it needs.
    pub depends_on: &'static [&'static str],
    /// One line for the switch list.
    pub description: &'static str,
}

inventory::collect!(BundleEntry);

/// A bundle's own check of what others register with it (such as the
/// inbound subscribers of `mail-gateway`). [`check`] runs every one at
/// boot, so a wrong registration stops the start like a wrong command.
#[derive(Debug)]
pub struct DeclarationCheck {
    /// Bundle key.
    pub bundle: &'static str,
    /// Every problem, one line each; empty when all is well.
    pub problems: fn() -> Vec<String>,
}

inventory::collect!(DeclarationCheck);

impl ulb_core::Bundle for BundleEntry {
    fn key(&self) -> ulb_core::BundleKey {
        self.key
    }

    fn depends_on(&self) -> &[ulb_core::BundleKey] {
        self.depends_on
    }
}

/// One run of a command: who calls, with which input.
#[derive(Debug)]
pub struct Call {
    /// The signed-in caller; every check uses their rights.
    pub user: User,
    /// The input object (REST: body or query plus path parameters; MCP:
    /// the arguments).
    pub input: Map<String, Value>,
}

impl Call {
    /// The input as `T`.
    ///
    /// # Errors
    ///
    /// `422` with serde's message when the input does not fit `T`.
    pub fn input<T: DeserializeOwned>(&self) -> laravel::Result<T> {
        serde_json::from_value(Value::Object(self.input.clone()))
            .map_err(|error| laravel::abort_with(422, format!("invalid input: {error}")))
    }

    /// The input as a `#[laravel::input]` type, checked by its rules first,
    /// so both doors answer a rule failure with Laravel's `422` and field
    /// errors. The type's request-level `authorize` does not run (there is
    /// no HTTP request on the MCP door): rights checks belong in the
    /// command's `run` (test `no_input_relies_on_request_authorization`).
    ///
    /// # Errors
    ///
    /// `422` with the field errors, or when the input does not fit `T`.
    pub async fn valid<T: Validate + DeserializeOwned>(&self) -> laravel::Result<T> {
        T::declared_rules().validate(&self.input).await?;
        self.input()
    }

    /// The id in the input field `name` (a path parameter); `404` when it
    /// is not a number, as route model binding answers.
    ///
    /// # Errors
    ///
    /// `404`.
    pub fn id(&self, name: &str) -> laravel::Result<u64> {
        self.input.get(name).and_then(Value::as_u64).or_abort(404)
    }
}

/// Serializes a command's result.
///
/// # Errors
///
/// `500` when the value cannot be serialized (a programming error).
pub fn to_json(value: impl serde::Serialize) -> laravel::Result<Value> {
    serde_json::to_value(value).map_err(|error| laravel::abort_with(500, error.to_string()))
}

/// Every registered command, sorted by name.
#[must_use]
pub fn commands() -> Vec<&'static Command> {
    let mut all: Vec<&'static Command> = inventory::iter::<Command>.into_iter().collect();
    all.sort_by_key(|command| command.name);
    all
}

/// Every registered bundle, sorted by key.
#[must_use]
pub fn bundles() -> Vec<&'static BundleEntry> {
    let mut all: Vec<&'static BundleEntry> = inventory::iter::<BundleEntry>.into_iter().collect();
    all.sort_by_key(|bundle| bundle.key);
    all
}

/// The bundles `key` declares it depends on; none for an unknown key or
/// the core. Passed to `ulb_core::registry::is_on`, so a switched-off
/// dependency switches its dependents off (#268).
#[must_use]
pub fn depends_on(key: &str) -> &'static [&'static str] {
    inventory::iter::<BundleEntry>
        .into_iter()
        .find(|bundle| bundle.key == key)
        .map_or(&[], |bundle| bundle.depends_on)
}

/// Every views entry, sorted by prefix.
#[must_use]
pub fn views() -> Vec<&'static Views> {
    let mut all: Vec<&'static Views> = inventory::iter::<Views>.into_iter().collect();
    all.sort_by_key(|views| views.prefix);
    all
}

/// The command called `name`.
#[must_use]
pub fn command(name: &str) -> Option<&'static Command> {
    inventory::iter::<Command>
        .into_iter()
        .find(|command| command.name == name)
}

/// What the core's rules check about a command.
#[must_use]
pub fn spec(command: &Command) -> CommandSpec {
    CommandSpec {
        bundle: command.bundle.to_owned(),
        name: command.name.to_owned(),
        method: command.method.as_str().to_owned(),
        path: command.path.to_owned(),
        input_schema: (command.input_schema)(),
    }
}

/// Checks the declarations: bundle keys and dependencies
/// ([`ulb_core::resolve`]) and commands ([`rules::check`]). Runs when the
/// application boots, so a wrong declaration stops the start.
///
/// # Errors
///
/// Every problem, one per line.
pub fn check() -> Result<(), String> {
    let bundles = bundles();
    let entries: Vec<&dyn ulb_core::Bundle> = bundles.iter().map(|bundle| *bundle as &dyn ulb_core::Bundle).collect();
    let mut problems = Vec::new();
    if let Err(error) = ulb_core::resolve(&entries) {
        problems.push(error.to_string());
    }
    if bundles.iter().any(|bundle| bundle.key == rules::CORE) {
        problems.push(format!("bundle key `{}` is reserved for the core", rules::CORE));
    }
    let keys: Vec<&str> = bundles.iter().map(|bundle| bundle.key).collect();
    let specs: Vec<CommandSpec> = commands().into_iter().map(spec).collect();
    problems.extend(rules::check(&specs, &keys).iter().map(ToString::to_string));
    let sources: Vec<(&str, SpaceSource)> = inventory::iter::<CommandSpace>
        .into_iter()
        .map(|declared| (declared.command, declared.space.source()))
        .collect();
    problems.extend(rules::check_spaces(&specs, &sources).iter().map(ToString::to_string));
    let views: Vec<&'static Views> = views();
    let prefixes: Vec<(&str, &str)> = views.iter().map(|views| (views.bundle, views.prefix)).collect();
    problems.extend(rules::check_views(&prefixes, &keys).iter().map(ToString::to_string));
    problems.extend(view_param_problems(&views));
    problems.extend(crate::references::problems(&keys));
    for declared in inventory::iter::<DeclarationCheck> {
        problems.extend(
            (declared.problems)()
                .into_iter()
                .map(|problem| format!("bundle `{}`: {problem}", declared.bundle)),
        );
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

/// Mounts the MCP endpoint, every command's REST route and every bundle's
/// views; called once from `src/routes/web.rs`. Commands and MCP need a
/// signed-in caller: the session, or in zone N the read-only token of zone
/// V3 ([`reader::api_caller`], #159; other API tokens follow with #89).
pub fn routes(route: &mut Router) {
    route.get("/mcp", mcp::not_allowed);
    route.delete("/mcp", mcp::not_allowed);
    route.middleware(reader::api_caller).group(|route| {
        route.post("/mcp", mcp::endpoint);
        for command in commands() {
            rest::mount(route, command);
        }
    });
    for views in views() {
        route
            .prefix(views.prefix)
            .middleware(switches::require_bundle(views))
            .group(views.routes);
    }
}

/// Problems of the declared view parameters (#216): the core declares
/// none, a name is declared once, never as `{space_id}` and never as
/// [`SpaceOf::Path`]. That every parameter of a bundle's routes is declared
/// is checked by the middleware on each request (`500`, fail closed) and
/// for every route by `tests/registry.rs`.
fn view_param_problems(views: &[&'static Views]) -> Vec<String> {
    let mut problems = Vec::new();
    for views in views {
        for (index, param) in views.params.iter().enumerate() {
            let at = format!(
                "views `{}` of bundle `{}`: parameter `{}`",
                views.prefix, views.bundle, param.name
            );
            if views.bundle == rules::CORE {
                problems.push(format!("{at}: the core's views have no switch and declare no space"));
            } else if param.name == rules::SPACE {
                problems.push(format!(
                    "{at}: `{{{}}}` is the space itself, not declared",
                    rules::SPACE
                ));
            } else if matches!(param.space, SpaceOf::Path) {
                problems.push(format!(
                    "{at}: only `{{{}}}` takes the space from the path",
                    rules::SPACE
                ));
            }
            if views.params[..index].iter().any(|earlier| earlier.name == param.name) {
                problems.push(format!("{at}: declared twice"));
            }
        }
    }
    problems
}

/// Runs a command for `user`: refuses (`403`) a command other than `GET` for a read-only
/// account (#159), counts every other write command against the account's limit (`429`,
/// #237), refuses a bundle switched off for the instance (before any hook) or for the
/// command's space (path, or the object's space through its hook, #205) and input that
/// breaks the schema (`422`, #882), then calls it. REST and MCP both come here.
///
/// # Errors
///
/// The refusal, the hook's `404`, or the command's own error.
pub async fn execute(command: &'static Command, user: User, input: Map<String, Value>) -> laravel::Result<Value> {
    execute_checked(command, user, input, None).await
}

/// A check a door adds just before the command runs, after every other one
/// (the MCP door's clearance for a write, #369); an error stops the call.
pub type BeforeRun = for<'a> fn(&'a Command, &'a Call) -> BeforeRunFuture<'a>;

/// What a [`BeforeRun`] returns.
pub type BeforeRunFuture<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = laravel::Result<()>> + Send + 'a>>;

/// [`execute`] with a door's own check before the command runs.
///
/// # Errors
///
/// As [`execute`], or the check's refusal.
pub async fn execute_checked(
    command: &'static Command,
    user: User,
    input: Map<String, Value>,
    before: Option<BeforeRun>,
) -> laravel::Result<Value> {
    if !may_run(&user, command) {
        return Err(read_only(command));
    }
    // One limit per account on every write command, both doors (#237).
    if command.method != Method::Get {
        limit::count(user.id).await?;
    }
    let call = Call { user, input };
    if command.bundle != rules::CORE {
        let switches = all_switches().await?;
        // Off for the instance: refused before the hook runs, so a
        // switched-off bundle touches no object and every object answers
        // alike (found with #18: an unknown object answered `404`).
        if let Some(off) = rules::first_off(command.bundle, None, &switches, &depends_on) {
            return Err(switched_off_by(command.bundle, &off));
        }
        let space = match space_of(command.name) {
            Some(SpaceOf::Path) => rules::space_of(&call.input),
            Some(SpaceOf::Object(find)) => find(&call).await?,
            Some(SpaceOf::Instance) => None,
            // The start check refuses this; never run unchecked.
            None => {
                return Err(laravel::abort_with(
                    500,
                    format!("command `{}` declares no space", command.name),
                ));
            }
        };
        if let Some(off) = rules::first_off(command.bundle, space, &switches, &depends_on) {
            return Err(space_switched_off(command.bundle, &off, call.user.id, space).await);
        }
    }
    if let Some(before) = before {
        before(command, &call).await?;
    }
    gate::check_input(command, &call)?;
    lifecycle::enforce(command, call.user.id, &call.input).await?;
    (command.run)(call).await
}

/// Whether `user` may run `command` at all: a read-only account runs `GET`
/// commands only (`ulb_core::zone::reader::may_run`).
#[must_use]
pub fn may_run(user: &User, command: &Command) -> bool {
    !user.account_kind().read_only() || ulb_core::zone::reader::may_run(command.method.as_str())
}

/// The refusal for a read-only account; tests compare against its text.
pub fn read_only(command: &Command) -> laravel::Error {
    laravel::abort_with(
        403,
        format!("read-only account: `{}` is not a GET command", command.name),
    )
}

/// The refusal for a bundle switched off in `space`: `403` only to a caller
/// who sees the space, else the `404` of an unknown space, so the switch
/// tells nobody that a hidden space exists (#276). Asked only when the
/// switch refuses, so a call that passes costs no extra query.
async fn space_switched_off(bundle: &str, off: &str, user_id: u64, space: Option<u64>) -> laravel::Error {
    if let Some(space_id) = space
        && let Err(hidden) = crate::spaces::require_visible(user_id, space_id).await
    {
        return hidden;
    }
    switched_off_by(bundle, off)
}

/// The refusal for a switched-off bundle; tests compare against its text.
pub fn switched_off(bundle: &str) -> laravel::Error {
    laravel::abort_with(403, format!("bundle `{bundle}` is switched off"))
}

/// The refusal for `bundle` while `off` keeps it off: itself, or a bundle
/// it depends on (#268).
pub fn switched_off_by(bundle: &str, off: &str) -> laravel::Error {
    if bundle == off {
        return switched_off(bundle);
    }
    laravel::abort_with(403, format!("bundle `{bundle}` is switched off: it needs `{off}`"))
}

#[cfg(test)]
mod tests {
    use super::{Call, SpaceFuture, SpaceOf, ViewParam, Views, view_param_problems};

    fn hook(_call: &Call) -> SpaceFuture<'_> {
        Box::pin(async { Ok(None) })
    }

    fn views(bundle: &'static str, params: &'static [ViewParam]) -> &'static Views {
        Box::leak(Box::new(Views {
            bundle,
            prefix: "/fixture",
            routes: |_| {},
            params,
        }))
    }

    #[test]
    fn view_parameters_are_declared_once_and_never_as_the_space() {
        let good = views(
            "fixture",
            &[
                ViewParam {
                    name: "note",
                    space: SpaceOf::Object(hook),
                },
                ViewParam {
                    name: "tag",
                    space: SpaceOf::Instance,
                },
            ],
        );
        assert_eq!(view_param_problems(&[good]), Vec::<String>::new());
        assert!(matches!(good.param("note"), Some(SpaceOf::Object(_))));
        assert!(matches!(good.param("tag"), Some(SpaceOf::Instance)));
        assert!(good.param("other").is_none());
        let bad = [
            views(
                "core",
                &[ViewParam {
                    name: "note",
                    space: SpaceOf::Instance,
                }],
            ),
            views(
                "fixture",
                &[ViewParam {
                    name: "space_id",
                    space: SpaceOf::Instance,
                }],
            ),
            views(
                "fixture",
                &[ViewParam {
                    name: "note",
                    space: SpaceOf::Path,
                }],
            ),
            views(
                "fixture",
                &[
                    ViewParam {
                        name: "note",
                        space: SpaceOf::Instance,
                    },
                    ViewParam {
                        name: "note",
                        space: SpaceOf::Object(hook),
                    },
                ],
            ),
        ];
        let problems = view_param_problems(&bad);
        assert_eq!(problems.len(), 4, "{problems:?}");
        for (problem, expected) in problems.iter().zip([
            "the core's views have no switch",
            "is the space itself",
            "only `{space_id}` takes the space from the path",
            "declared twice",
        ]) {
            assert!(problem.contains(expected), "{problem}");
        }
    }
}
