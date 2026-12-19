//! The REST door: one route per command, input from the path plus the
//! query (GET, DELETE) or the JSON body (POST, PUT, PATCH).

use std::collections::BTreeMap;

use laravel::prelude::*;
use serde_json::Value;
use ulb_core::registry as rules;

use super::{Command, Method, execute};
use crate::models::User;

/// Adds the route of `command`.
pub fn mount(route: &mut Router, command: &'static Command) {
    if command.method.reads_query() {
        let handler = move |Authenticated(user): Authenticated<User>,
                            Params(params): Params<BTreeMap<String, String>>,
                            request: Request| async move {
            let query = rules::query_input(request.uri().query().unwrap_or_default());
            answer(command, user, &params, query).await
        };
        if command.method == Method::Delete {
            route.delete(command.path, handler);
        } else {
            route.get(command.path, handler);
        }
    } else {
        let handler =
            move |Authenticated(user): Authenticated<User>,
                  Params(params): Params<BTreeMap<String, String>>,
                  Json(body): Json<Value>| async move { answer(command, user, &params, body).await };
        match command.method {
            Method::Put => route.put(command.path, handler),
            Method::Patch => route.patch(command.path, handler),
            Method::Post | Method::Get | Method::Delete => route.post(command.path, handler),
        };
    }
}

async fn answer(
    command: &'static Command,
    user: User,
    params: &BTreeMap<String, String>,
    body: Value,
) -> laravel::Result<Response> {
    let params: Vec<(String, String)> = params.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    let input = rules::rest_input(&params, Some(body)).map_err(|message| laravel::abort_with(422, message))?;
    let value = execute(command, user, input).await?;
    if command.status == 204 {
        return Ok(Response::new(()).with_status(204));
    }
    let status = super::status::of(command, &value);
    Ok(Response::new(Json(value)).with_status(status))
}
