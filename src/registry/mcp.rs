//! The MCP door (`POST /mcp`): the core's protocol rules
//! (`ulb_core::mcp`) over the registry's commands. The caller is the
//! signed-in user; `tools/list` shows only tools of bundles that are on.

use laravel::http::{HeaderMap, header};
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use serde_json::Value;
use ulb_core::mcp::{self, Failure, Headers, Outcome, ServerInfo, Tool};
use ulb_core::registry as rules;

use super::{all_switches, commands, may_run};
use crate::models::User;
use crate::outbox::connections::ai_clients;

const INSTRUCTIONS: &str = "ULB-BETTER-ERP: every tool is a command of the platform and runs with the \
    rights of the signed-in account. Tools of switched-off bundles are not listed. A refused call \
    returns isError with the HTTP status the REST API would answer and, for invalid input, the field errors.";

const SERVER: ServerInfo<'static> = ServerInfo {
    name: "ulb-better-erp",
    version: env!("CARGO_PKG_VERSION"),
    instructions: INSTRUCTIONS,
};

/// `GET` and `DELETE` on the endpoint: the stateless revision has neither a
/// stream nor a session.
pub async fn not_allowed() -> Response {
    let mut response = Response::new(()).with_status(405);
    response
        .headers_mut()
        .insert(header::ALLOW, header::HeaderValue::from_static("POST"));
    response
}

/// One JSON-RPC message per POST, answered with a single JSON object.
pub async fn endpoint(
    Authenticated(user): Authenticated<User>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> laravel::Result<Response> {
    let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    if !same_origin(text("origin"), text("host")) {
        return Ok(Response::new(Json(Value::Null)).with_status(403));
    }
    // The client of a client token, read as the guard read it; a client
    // token that names no client now (revoked since) is refused, never run
    // without its model's gate.
    let client = match text("authorization").and_then(ai_clients::bearer) {
        Some(token) if ai_clients::is_client_token(token) => match ai_clients::of_token(token).await? {
            // Only the client's own person: a session never borrows another's.
            Some((client, owner)) if owner.id == user.id => Some(client),
            _ => return Ok(Response::new(Json(Value::Null)).with_status(401)),
        },
        _ => None,
    };
    let headers = Headers {
        protocol_version: text("mcp-protocol-version"),
        method: text("mcp-method"),
        name: text("mcp-name"),
    };
    let outcome = mcp::handle(&body, &headers, &tools(&user).await?, &SERVER);
    let (status, body) = match outcome {
        Outcome::Reply { status, body } => (status, body),
        Outcome::Call { id, name, arguments } => {
            let result = match (super::command(&name), client) {
                (Some(command), Some(client)) => ai_clients::execute(command, user, arguments, &client)
                    .await
                    .map_err(failure),
                (Some(command), None) => {
                    crate::outbox::connections::answers::execute_over_mcp(command, user, arguments)
                        .await
                        .map_err(failure)
                }
                (None, _) => Err(Failure {
                    status: 404,
                    message: format!("no command {name}"),
                    errors: None,
                }),
            };
            (200, Some(mcp::call_result(&id, result)))
        }
    };
    Ok(match body {
        Some(body) => Response::new(Json(body)).with_status(status),
        None => Response::new(()).with_status(status),
    })
}

/// An `Origin` header, if sent, must name this host and port (DNS rebinding
/// guard of the transport). The scheme is not compared: TLS ends at the
/// proxy, so the app cannot tell it reliably.
fn same_origin(origin: Option<&str>, host: Option<&str>) -> bool {
    origin.is_none_or(|origin| {
        let without_scheme = origin.split_once("://").map_or(origin, |(_, rest)| rest);
        host.is_some_and(|host| host.eq_ignore_ascii_case(without_scheme))
    })
}

/// A tool per command; listed when its bundle is on for the instance and
/// `user` may run it (a read-only account sees `GET` commands only).
async fn tools(user: &User) -> laravel::Result<Vec<Tool>> {
    let switches = all_switches().await?;
    Ok(commands()
        .into_iter()
        .map(|command| Tool {
            name: command.name.to_owned(),
            description: command.description.to_owned(),
            input_schema: (command.input_schema)(),
            listed: rules::is_on(command.bundle, None, &switches, &super::depends_on) && may_run(user, command),
        })
        .collect())
}

/// The refusal as REST answers it: status, message and, for invalid
/// input, the field errors.
fn failure(error: laravel::Error) -> Failure {
    let errors = error
        .downcast_ref::<InvalidInput>()
        .and_then(|invalid| serde_json::to_value(invalid).ok());
    Failure {
        status: error.status().as_u16(),
        message: error.to_string(),
        errors,
    }
}
