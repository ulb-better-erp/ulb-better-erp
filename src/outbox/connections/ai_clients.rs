//! MCP clients with a model (CLS-03.4 to CLS-03.8, #708,
//! `okf/requirements/cls/CLS-03.md`).
//!
//! * An admin (clearing key at the root) lists the models AI clients may
//!   name; each is the connection kind `mcp-<model>`, cleared like every
//!   kind: V1 until two holders raise it.
//! * A person registers a client with a name and one listed model and gets
//!   its token once (CLS-03.4); only its hash is stored. The person revokes
//!   it; a model taken off the list stops its clients.
//! * The token works at the MCP door only (`reader::api_caller`), with the
//!   person's rights, under the lower of the door's and the model's
//!   clearance (CLS-03.5). What the person may not read stays `404`
//!   (CLS-03.7); what they read but the model may not answers its
//!   reference, title, class and [`NOT_CLEARED`], and lists leave it out
//!   (CLS-03.8). Each call leaves a row in `ai_calls`.

use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::http::Request;
use laravel::model::{create, model, update};
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::{Map, Value, json};
use ulb_core::reference::RefId;
use ulb_core::registry::CORE;
use ulb_core::zone::reader::{TOKEN_LENGTH, is_token, token_hash};
use ulb_core::{Classified, InformationClass, Zone};

use super::ai_calls::{AiCall, AiModels, NOT_CLEARED};
use super::answers;
use crate::identity::account::AccountKind;
use crate::models::User;
use crate::registry::{Call, Command, CommandFuture, Method, ShowsNoPersons};
use crate::zones::ZONE;

/// What every client token starts with, so the door tells it from the
/// zone reader token.
pub const TOKEN_PREFIX: &str = "ulbmcp_";

/// What the connection kind of a client model starts with.
pub const KIND_PREFIX: &str = "mcp-";

/// The door of a client's calls in the log.
pub const DOOR: &str = "mcp";

/// Characters a client name has at most.
pub const NAME_MAX: usize = 80;

/// One registered client.
#[model(table = "ai_clients")]
pub struct AiClient {
    pub id: u64,
    pub user_id: u64,
    pub name: String,
    pub model: String,
    /// SHA-256 of the token, hex; the token itself is shown once.
    #[serde(skip)]
    pub token_hash: String,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A credential of the intranet platform, like the reader token [D].
impl Classified for AiClient {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The connection kind of `model`.
#[must_use]
pub fn kind_of(model: &str) -> String {
    format!("{KIND_PREFIX}{model}")
}

/// Whether `model` may be listed: a name whose kind is a valid connection
/// kind and not the door's own (`mcp-client`).
#[must_use]
pub fn model_is_valid(model: &str) -> bool {
    let kind = kind_of(model);
    !model.is_empty() && super::kind_is_valid(&kind) && kind != super::MCP_KIND
}

/// The bearer token of an `Authorization` value, read as the request's
/// guard reads it (`Request::bearer_token`): any case of `Bearer`, blanks
/// before the token skipped.
#[must_use]
pub fn bearer(authorization: &str) -> Option<&str> {
    let (scheme, token) = authorization.split_once(' ')?;
    let token = token.trim_start();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

/// Whether `token` has the form of a client token.
#[must_use]
pub fn is_client_token(token: &str) -> bool {
    token.strip_prefix(TOKEN_PREFIX).is_some_and(is_token)
}

/// The listed client models, sorted.
///
/// # Errors
///
/// A database error.
pub async fn models() -> laravel::Result<Vec<String>> {
    laravel::db::query!("SELECT model FROM ai_client_models ORDER BY model")
        .select_as::<(String,)>()
        .await
        .map(|rows| rows.into_iter().map(|(model,)| model).collect())
}

/// The client of `token` and its person, while the client is not revoked,
/// its model is listed and the person's account is an enabled person's.
///
/// # Errors
///
/// A database error.
pub async fn of_token(token: &str) -> laravel::Result<Option<(AiClient, User)>> {
    if !is_client_token(token) {
        return Ok(None);
    }
    let Some(client) = AiClient::query()
        .filter(AiClient::token_hash.eq(token_hash(token)) & AiClient::revoked_at.is_null())
        .first()
        .await?
    else {
        return Ok(None);
    };
    if !models().await?.contains(&client.model) {
        return Ok(None);
    }
    let user = User::find(client.user_id).await?.filter(|user| {
        matches!(user.account_kind(), AccountKind::Staff | AccountKind::Stakeholder) && user.disabled_at.is_none()
    });
    Ok(user.map(|user| (client, user)))
}

/// Finds the person behind a client token.
#[singleton]
pub struct ClientTokens;

impl RequestGuard for ClientTokens {
    type User = User;

    async fn user(&self, request: &Request) -> laravel::Result<Option<User>> {
        let Some(token) = request.bearer_token() else {
            return Ok(None);
        };
        Ok(of_token(token).await?.map(|(_, user)| user))
    }
}

/// Runs `command` for `client` over the MCP door: as
/// [`answers::execute_over_mcp`], under the clearance of the client's
/// model too; logs the call, refused when the door or the model holds it.
///
/// # Errors
///
/// What the door answers; `403` [`NOT_CLEARED`] when only the model's
/// clearance kept an artefact the person reads from the answer.
pub async fn execute(
    command: &'static Command,
    user: User,
    input: Map<String, Value>,
    client: &AiClient,
) -> laravel::Result<Value> {
    let user_id = user.id;
    let again = (user.clone(), input.clone());
    let kind = kind_of(&client.model);
    let cleared_up_to = super::cleared(&kind).await?;
    let door = answers::door_ceiling().await;
    // Boxed: the door's future is deep, and two scopes wrap it.
    let work = Box::pin(answers::execute_over_mcp(command, user, input));
    let (result, refused) = Box::pin(answers::for_model_kind(
        kind.clone(),
        crate::references::classes::for_model(user_id, cleared_up_to, work),
    ))
    .await;
    let result = match result {
        // The model's refusal only when the model made it: without its gate
        // the person gets an answer (CLS-03.7). Reads only, so asking again
        // changes nothing.
        Err(error) if error.status().as_u16() == 404 && !refused.is_empty() && command.method == Method::Get => {
            if Box::pin(answers::execute_over_mcp(command, again.0, again.1))
                .await
                .is_ok()
            {
                Err(named(user_id, door, &refused).await?)
            } else {
                Err(error)
            }
        }
        other => other,
    };
    let reach = cleared_up_to.min(door);
    let (context, reason) = match &result {
        Ok(_) => (reach, None),
        // Held by the door or the model: a refused AI call (CLS-03.17).
        Err(error) if error.status().as_u16() == 403 => (above(reach), Some(logged_reason(&error.to_string()))),
        Err(_) => return result,
    };
    let call = AiCall {
        door: DOOR,
        kind: &kind,
        model: &client.model,
        cleared_up_to,
        context,
    };
    super::ai_calls::client_call(user_id, &call, client.id, command.name, reason.as_deref()).await?;
    result
}

/// What the log keeps of a refusal: never an artefact's title, since the
/// log is append-only and its readers need not see the artefact (only its
/// reference and class stay).
fn logged_reason(message: &str) -> String {
    match message.split_once(" „").zip(message.rsplit_once("“ (")) {
        Some(((reference, _), (_, rest))) => format!("{reference} ({rest}"),
        None => message.to_owned(),
    }
}

/// The class just above `class`, the least a refused context carried.
fn above(class: InformationClass) -> InformationClass {
    match class {
        InformationClass::V1 => InformationClass::V2,
        InformationClass::V2 => InformationClass::V3,
        _ => InformationClass::V4,
    }
}

/// The model's refusal: it names the artefact hidden for the model when
/// that was the only one and the person sees it behind the door, else it
/// is [`NOT_CLEARED`] alone.
async fn named(user_id: u64, door: InformationClass, refused: &[(String, u64)]) -> laravel::Result<laravel::Error> {
    let mut distinct: Vec<&(String, u64)> = refused.iter().collect();
    distinct.sort_unstable();
    distinct.dedup();
    let badge = match distinct.as_slice() {
        [(prefix, number)] => match RefId::new(prefix, *number) {
            Ok(id) => {
                crate::references::classes::behind_door(door, crate::references::resolve_one(user_id, &id)).await?
            }
            Err(_) => None,
        },
        _ => None,
    };
    Ok(laravel::abort_with(
        403,
        badge.map_or_else(
            || NOT_CLEARED.to_owned(),
            |badge| format!("{} „{}“ ({}): {NOT_CLEARED}", badge.id, badge.title, badge.class),
        ),
    ))
}

/// A client as its person's list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClientView {
    pub id: u64,
    pub name: String,
    pub model: String,
    /// The class the model is cleared for now.
    pub cleared_up_to: &'static str,
    pub revoked: bool,
    /// RFC 3339.
    pub created_at: String,
}

/// `user_id`'s clients, newest first.
///
/// # Errors
///
/// A database error.
pub async fn of_person(user_id: u64) -> laravel::Result<Vec<ClientView>> {
    let clients = AiClient::query()
        .filter(AiClient::user_id.eq(user_id))
        .order_by(AiClient::id.desc())
        .get()
        .await?;
    let mut views = Vec::with_capacity(clients.len());
    for client in clients {
        views.push(ClientView {
            id: client.id,
            cleared_up_to: super::cleared(&kind_of(&client.model)).await?.label(),
            revoked: client.revoked_at.is_some(),
            created_at: client.created_at.to_string(),
            name: client.name,
            model: client.model,
        });
    }
    Ok(views)
}

/// Registers a client of `user` for `model` named `name`; answers the
/// client and its token, which is not stored.
///
/// # Errors
///
/// `403` in zone V3 or from a client; `422` for an empty or long name or a
/// model that is not listed; a database error.
pub async fn register(user: &User, name: &str, model: &str) -> laravel::Result<(ClientView, String)> {
    if ZONE != Zone::N {
        return Err(laravel::abort_with(403, "zone V3 issues no client tokens"));
    }
    if answers::from_client() {
        return Err(laravel::abort_with(403, "a client registers no clients"));
    }
    let name = name.trim();
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(laravel::abort_with(
            422,
            format!("a name of 1 to {NAME_MAX} characters"),
        ));
    }
    if !models().await?.iter().any(|listed| listed == model) {
        return Err(laravel::abort_with(422, format!("`{model}` is no listed client model")));
    }
    let token = format!("{TOKEN_PREFIX}{}", laravel::str::random(TOKEN_LENGTH));
    let hash = token_hash(&token);
    let client = create!(AiClient {
        user_id: user.id,
        name: name,
        model: model,
        token_hash: &hash,
    })
    .await?;
    let view = ClientView {
        id: client.id,
        cleared_up_to: super::cleared(&kind_of(model)).await?.label(),
        revoked: false,
        created_at: client.created_at.to_string(),
        name: client.name,
        model: client.model,
    };
    Ok((view, token))
}

/// Revokes `user`'s client `id`; `404` for another's or an unknown one.
///
/// # Errors
///
/// `404`; a database error.
pub async fn revoke(user: &User, id: u64) -> laravel::Result<()> {
    let Some(mut client) = AiClient::query()
        .filter(AiClient::id.eq(id) & AiClient::user_id.eq(user.id))
        .first()
        .await?
    else {
        return Err(laravel::abort_with(404, "no client with this id"));
    };
    if client.revoked_at.is_none() {
        update!(client {
            revoked_at: Some(laravel::now())
        })
        .await?;
    }
    Ok(())
}

/// Lists `model` for clients; the clearing key at the root.
///
/// # Errors
///
/// `403` without the key, `422` for an invalid model; a database error.
pub async fn add_model(user: &User, model: &str) -> laravel::Result<()> {
    super::require_clear(user).await?;
    if !model_is_valid(model) {
        return Err(laravel::abort_with(
            422,
            "a model of a-z, 0-9 and -, starting with a letter, at most 28 characters, not `client`",
        ));
    }
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO ai_client_models (model, created_at, updated_at) VALUES ({model}, {now}, {now})
         ON CONFLICT (model) DO NOTHING"
    )
    .statement()
    .await?;
    Ok(())
}

/// Takes `model` off the list; its clients stop working. The clearing key
/// at the root.
///
/// # Errors
///
/// `403` without the key, `404` for a model that is not listed; a
/// database error.
pub async fn remove_model(user: &User, model: &str) -> laravel::Result<()> {
    super::require_clear(user).await?;
    let removed = laravel::db::query!("DELETE FROM ai_client_models WHERE model = {model}")
        .statement()
        .await?;
    if removed.rows_affected() == 0 {
        return Err(laravel::abort_with(404, "no listed client model"));
    }
    // Listed again, the model starts over at V1: its old clearance and any
    // waiting request go with it.
    let kind = kind_of(model);
    laravel::db::query!("DELETE FROM data_connections WHERE kind = {kind}")
        .statement()
        .await?;
    Ok(())
}

inventory::submit! {
    super::KindSource { bundle: CORE, kinds: || Box::pin(async { Ok(models().await?.iter().map(|model| kind_of(model)).collect()) }) }
}

inventory::submit! {
    AiModels {
        bundle: CORE,
        models: || Box::pin(async { Ok(models().await?.into_iter().map(|model| (kind_of(&model), vec![model])).collect()) }),
    }
}

fn model_schema() -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": 28, "description": "Model, e.g. `claude-sonnet`" })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.ai_clients.index",
        method: Method::Get,
        path: "/api/ai-clients",
        status: 200,
        description: "The caller's own MCP clients (CLS-03.4): name, model, the class the model is cleared for, \
            whether revoked; and the models an admin lists for clients.",
        input_schema: || json!({ "type": "object", "additionalProperties": false }),
        run: index,
    }
}

inventory::submit! {
    ShowsNoPersons { command: "data_access.ai_clients.index", reason: "the caller's own clients only" }
}

fn index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let clients = of_person(call.user.id).await?;
        Ok::<Value, laravel::Error>(json!({ "clients": clients, "models": models().await? }))
    })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.ai_clients.create",
        method: Method::Post,
        path: "/api/ai-clients",
        status: 201,
        description: "Registers an MCP client of the caller with a name and one listed model (CLS-03.4); answers \
            its token once. The token works at the MCP door with the caller's rights, up to the class the model \
            is cleared for. 422 for an empty name or a model that is not listed; 403 from a client or in zone V3.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "minLength": 1, "maxLength": NAME_MAX },
                "model": model_schema(),
            },
            "required": ["name", "model"],
            "additionalProperties": false,
        }),
        run: create_client,
    }
}

inventory::submit! {
    ShowsNoPersons { command: "data_access.ai_clients.create", reason: "the caller's own client" }
}

fn text(call: &Call, name: &str) -> String {
    call.input
        .get(name)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn create_client(call: Call) -> CommandFuture {
    Box::pin(async move {
        let (client, token) = register(&call.user, &text(&call, "name"), &text(&call, "model")).await?;
        Ok::<Value, laravel::Error>(json!({ "client": client, "token": token }))
    })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.ai_clients.revoke",
        method: Method::Delete,
        path: "/api/ai-clients",
        status: 200,
        description: "Revokes one of the caller's MCP clients (CLS-03.4); its token stops working. 404 for \
            another's or an unknown client.",
        input_schema: || json!({
            "type": "object",
            "properties": { "id": { "type": "integer", "minimum": 1 } },
            "required": ["id"],
            "additionalProperties": false,
        }),
        run: revoke_client,
    }
}

fn revoke_client(call: Call) -> CommandFuture {
    Box::pin(async move {
        revoke(&call.user, call.id("id")?).await?;
        Ok::<Value, laravel::Error>(json!({ "revoked": true }))
    })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.ai_client_models.add",
        method: Method::Post,
        path: "/api/ai-client-models",
        status: 200,
        description: "Lists a model MCP clients may name (CLS-03.4); its connection kind `mcp-<model>` starts at V1 \
            until cleared. Needs data_access.connections.clear at the root.",
        input_schema: || json!({
            "type": "object",
            "properties": { "model": model_schema() },
            "required": ["model"],
            "additionalProperties": false,
        }),
        run: add,
    }
}

fn add(call: Call) -> CommandFuture {
    Box::pin(async move {
        add_model(&call.user, &text(&call, "model")).await?;
        Ok::<Value, laravel::Error>(json!({ "models": models().await? }))
    })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.ai_client_models.remove",
        method: Method::Delete,
        path: "/api/ai-client-models",
        status: 200,
        description: "Takes a model off the list for MCP clients; their tokens stop working. Needs \
            data_access.connections.clear at the root; 404 for a model that is not listed.",
        input_schema: || json!({
            "type": "object",
            "properties": { "model": model_schema() },
            "required": ["model"],
            "additionalProperties": false,
        }),
        run: remove,
    }
}

fn remove(call: Call) -> CommandFuture {
    Box::pin(async move {
        remove_model(&call.user, &text(&call, "model")).await?;
        Ok::<Value, laravel::Error>(json!({ "models": models().await? }))
    })
}

/// The demo's client model: listed, at its start clearance V1.
pub const DEMO_MODEL: &str = "assistent";

inventory::submit! {
    crate::registry::demo::DemoSet {
        key: "core-ai-clients",
        depends_on: &["core-identity"],
        description: "The client model `assistent` (V1) and one MCP client of Ben Schulz for it; its token was never shown",
        seed: seed_demo,
    }
}

fn seed_demo(_context: &crate::registry::demo::DemoContext) -> crate::registry::demo::DemoFuture<'_> {
    Box::pin(async move {
        let now = laravel::now().timestamp();
        laravel::db::query!(
            "INSERT INTO ai_client_models (model, created_at, updated_at) VALUES ({DEMO_MODEL}, {now}, {now})
             ON CONFLICT (model) DO NOTHING"
        )
        .statement()
        .await?;
        let ben = crate::identity::demo::account("ben.schulz@example.org").await?;
        if AiClient::first_where(AiClient::user_id.eq(ben.id)).await?.is_none() {
            let hash = token_hash(&laravel::str::random(TOKEN_LENGTH));
            create!(AiClient {
                user_id: ben.id,
                name: "Demo-Assistent",
                model: DEMO_MODEL,
                token_hash: &hash,
            })
            .await?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bearer_token_is_read_as_the_guard_reads_it() {
        assert_eq!(bearer("Bearer abc"), Some("abc"));
        assert_eq!(bearer("bearer  abc"), Some("abc"));
        assert_eq!(bearer("Basic abc"), None, "another scheme");
        assert_eq!(bearer("Bearer  "), None, "no token");
        assert_eq!(bearer("Bearer"), None);
    }

    #[test]
    fn a_model_is_a_short_lower_case_name_but_not_the_door() {
        assert!(model_is_valid("claude-sonnet"));
        for model in ["client", "Claude", "x y", "", &"a".repeat(29)] {
            assert!(!model_is_valid(model), "{model}");
        }
    }

    #[test]
    fn a_refused_context_is_counted_one_class_above_the_reach() {
        assert_eq!(above(InformationClass::V1), InformationClass::V2);
        assert_eq!(above(InformationClass::V2), InformationClass::V3);
        assert_eq!(above(InformationClass::V3), InformationClass::V4);
    }
}
