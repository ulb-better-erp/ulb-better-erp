//! The agent's tools (CHT-09.3, CHT-09.4, slice 3, #824): registry commands,
//! offered as the admin's allow-list intersected with the commands the
//! asking account may run at all (a read-only account: `GET` only). The
//! command's own rights check runs when it executes; a write proposal is
//! confirmed, with the confirmer's rights, in slice 5. A `GET` command runs through
//! [`crate::registry::execute`] with the asker's rights; every other command
//! only becomes a proposal and never runs here. Every call is logged
//! ([`super::audit`]) without the arguments' values or the result data.
//! Commands of a bundle that is switched off are not offered.
//!
//! In a space the answer is read by everyone there (#994): only commands
//! that address a space are offered, and a call runs or is proposed only
//! when it addresses the space of the conversation ([`Tools::OfSpace`]).

use serde_json::{Map, Value, json};
use ulb_bundle_ai_agent::audience::{SPACE_CLASS, Tools, may_call, offers};
use ulb_bundle_ai_agent::rules::{Method, Route, route, select_tools};

use crate::models::User;
use crate::registry::{self, Call, Command, SpaceOf};

/// A tool as the model sees it: one registry command.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// The command's name.
    pub name: &'static str,
    /// The command's description.
    pub description: &'static str,
    /// The command's input schema.
    pub input_schema: Value,
    /// Whether the command writes (any method but `GET`): a call becomes a
    /// proposal.
    pub writes: bool,
}

/// What a tool call gives back.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// A `GET` command ran with the asker's rights; its answer as REST gives it.
    Result(Value),
    /// A writing command: nothing ran; a person confirms it later.
    Proposal {
        /// The command's name.
        command: &'static str,
        /// The arguments as the model sent them.
        input: Map<String, Value>,
    },
    /// Refused: the status REST answers (`403`, `404`, `422`, ...) and the
    /// message.
    Error {
        /// HTTP status.
        status: u16,
        /// The refusal's message.
        message: String,
    },
    /// The name is not one of the tools offered to the asker; nothing ran.
    UnknownTool,
    /// The call addresses another space than the conversation's, or an
    /// object of no space; nothing ran and nothing is proposed.
    Elsewhere,
}

/// The tools offered to `user`: empty while the agent is off; else the
/// registered commands on the allow-list that `user` may run, sorted by
/// name, without duplicates.
///
/// # Errors
///
/// A database error.
pub async fn tools_for(user: &User) -> laravel::Result<Vec<ToolSpec>> {
    tools_in(user, Tools::All).await
}

/// The tools offered to `user` for a turn that gets `tools`: of those
/// [`tools_for`] offers, in a space only the commands that address a space.
///
/// # Errors
///
/// A database error.
pub async fn tools_in(user: &User, tools: Tools) -> laravel::Result<Vec<ToolSpec>> {
    Ok(offered(user, tools).await?.into_iter().map(spec).collect())
}

/// Whether the command fits a turn in a space: it declares that it finds
/// a space by path or by object (the object may still belong to none: then
/// the call is refused), and a read also declares that every reader of
/// the space gets the same answer ([`SameForReaders`]). A write only
/// becomes a proposal the asker confirms.
fn addresses_space(command: &Command) -> bool {
    let finds = matches!(
        registry::space_of(command.name),
        Some(SpaceOf::Path | SpaceOf::Object(_))
    );
    let alike = registry::same_for_readers()
        .iter()
        .any(|entry| entry.command == command.name);
    finds && (command.method != registry::Method::Get || alike)
}

/// The space the call addresses, as the registry finds it before a
/// command runs; `None` for a command of the instance or of the core.
async fn called_space(command: &Command, call: &Call) -> laravel::Result<Option<u64>> {
    match registry::space_of(command.name) {
        Some(SpaceOf::Path) => Ok(ulb_core::registry::space_of(&call.input)),
        Some(SpaceOf::Object(find)) => find(call).await,
        Some(SpaceOf::Instance) | None => Ok(None),
    }
}

/// The commands the agent may use for `user` anywhere (also what a person
/// may confirm of its proposals).
pub(super) async fn offered_to(user: &User) -> laravel::Result<Vec<&'static Command>> {
    offered(user, Tools::All).await
}

/// Whether `command` called with `input` by `user` addresses `space` and no
/// other (what a proposal of a room was checked for when it was made).
pub(super) async fn in_space(
    command: &Command,
    user: &User,
    input: &Map<String, Value>,
    space: u64,
) -> laravel::Result<bool> {
    if !addresses_space(command) {
        return Ok(false);
    }
    let call = Call {
        user: user.clone(),
        input: input.clone(),
    };
    Ok(called_space(command, &call).await? == Some(space))
}

async fn offered(user: &User, tools: Tools) -> laravel::Result<Vec<&'static Command>> {
    let settings = super::settings::load().await?;
    if !settings.enabled {
        return Ok(Vec::new());
    }
    let commands = registry::commands();
    let switches = registry::all_switches().await?;
    let allowed: Vec<&str> = settings.allow_list.iter().map(String::as_str).collect();
    let permitted: Vec<&str> = commands
        .iter()
        .filter(|command| {
            ulb_core::registry::is_on(command.bundle, None, &switches, &registry::depends_on)
                && registry::may_run(user, command)
                && !registry::never_for_agent(command.name)
                && offers(tools, addresses_space(command))
        })
        .map(|command| command.name)
        .collect();
    Ok(select_tools(&allowed, &permitted)
        .iter()
        .filter_map(|name| commands.iter().copied().find(|command| command.name == name))
        .collect())
}

fn spec(command: &'static Command) -> ToolSpec {
    ToolSpec {
        name: command.name,
        description: command.description,
        input_schema: (command.input_schema)(),
        writes: route(rule_method(command.method)) == Route::Propose,
    }
}

const fn rule_method(method: registry::Method) -> Method {
    match method {
        registry::Method::Get => Method::Get,
        registry::Method::Post => Method::Post,
        registry::Method::Put => Method::Put,
        registry::Method::Patch => Method::Patch,
        registry::Method::Delete => Method::Delete,
    }
}

/// Calls the tool `name` for `user` with `arguments` and logs the call.
///
/// # Errors
///
/// A database error (refusals are [`Outcome::Error`]).
pub async fn call(user: User, name: &str, arguments: Value) -> laravel::Result<Outcome> {
    call_in(user, name, arguments, Tools::All).await
}

/// Like [`call`], for a turn that gets `tools`: a call that addresses
/// another space than the conversation's (or none) is [`Outcome::Elsewhere`].
///
/// # Errors
///
/// A database error (refusals are [`Outcome::Error`]).
pub async fn call_in(user: User, name: &str, arguments: Value, tools: Tools) -> laravel::Result<Outcome> {
    let user_id = user.id;
    let tool = offered(&user, tools)
        .await?
        .into_iter()
        .find(|command| command.name == name);
    let Some(command) = tool else {
        log(
            user_id,
            "tool.refused",
            json!({ "tool": loggable_name(name), "length": name.chars().count(), "outcome": "unknown_tool" }),
        )
        .await?;
        return Ok(Outcome::UnknownTool);
    };
    let Value::Object(input) = arguments else {
        let outcome = Outcome::Error {
            status: 422,
            message: "Die Argumente müssen ein JSON-Objekt sein.".to_owned(),
        };
        log(
            user_id,
            "tool.refused",
            json!({ "tool": name, "outcome": "error", "status": 422 }),
        )
        .await?;
        return Ok(outcome);
    };
    // Nothing flagged as possibly V4 goes to a model, also not for a
    // reviewer; in a space the readers see neither persons nor anything
    // above the class of a chat message (#1073).
    crate::v4_flags::through_model(async move {
        if let Tools::OfSpace(_) = tools {
            let door = crate::references::classes::behind_door(SPACE_CLASS, run(user, command, input, tools));
            return Box::pin(crate::org::without_persons(door)).await;
        }
        Box::pin(run(user, command, input, tools)).await
    })
    .await
}

/// The call itself, after the name and the arguments were checked.
async fn run(
    user: User,
    command: &'static Command,
    input: Map<String, Value>,
    tools: Tools,
) -> laravel::Result<Outcome> {
    let (user_id, name) = (user.id, command.name);
    let call = Call { user, input };
    if let Tools::OfSpace(_) = tools {
        let space = match called_space(command, &call).await {
            Ok(space) => space,
            // Whether the asker sees the object is theirs to know, not the
            // space's: a refusal reads like an object of another space.
            Err(error) if error.status().as_u16() < 500 => {
                let status = error.status().as_u16();
                log(
                    user_id,
                    "tool.refused",
                    json!({ "tool": name, "outcome": "elsewhere", "status": status }),
                )
                .await?;
                return Ok(Outcome::Elsewhere);
            }
            Err(error) => return refused(user_id, name, error).await,
        };
        if !may_call(tools, space) {
            log(user_id, "tool.refused", json!({ "tool": name, "outcome": "elsewhere" })).await?;
            return Ok(Outcome::Elsewhere);
        }
    }
    let Call { user, input } = call;
    if route(rule_method(command.method)) == Route::Propose {
        log(user_id, "tool.proposed", json!({ "tool": name, "outcome": "proposal" })).await?;
        return Ok(Outcome::Proposal {
            command: command.name,
            input,
        });
    }
    match registry::execute(command, user, input).await {
        Ok(result) => {
            log(user_id, "tool.call", json!({ "tool": name, "outcome": "result" })).await?;
            Ok(Outcome::Result(result))
        }
        Err(error) => refused(user_id, name, error).await,
    }
}

/// A refusal of the registry as the tool answers and logs it: below `500`
/// an [`Outcome::Error`], else the error itself.
async fn refused(user_id: u64, name: &str, error: laravel::Error) -> laravel::Result<Outcome> {
    let status = error.status().as_u16();
    if status < 500 {
        log(
            user_id,
            "tool.refused",
            json!({ "tool": name, "outcome": "error", "status": status }),
        )
        .await?;
        return Ok(Outcome::Error {
            status,
            message: error.to_string(),
        });
    }
    log(
        user_id,
        "tool.failed",
        json!({ "tool": name, "outcome": "error", "status": status }),
    )
    .await?;
    Err(error)
}

/// The name as the log may keep it: only a name shaped like a command name
/// (`[a-z0-9_.]`, at most [`MAX_LOGGED_NAME`] characters). The log cannot be
/// deleted from, so text the model made up (it may carry personal data)
/// never goes in.
fn loggable_name(name: &str) -> Option<&str> {
    let shaped = !name.is_empty()
        && name.chars().count() <= MAX_LOGGED_NAME
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.');
    shaped.then_some(name)
}

/// Longest unknown tool name written to the log.
const MAX_LOGGED_NAME: usize = 96;

async fn log(user_id: u64, kind: &str, detail: Value) -> laravel::Result<()> {
    super::audit::record(user_id, kind, detail).await
}
