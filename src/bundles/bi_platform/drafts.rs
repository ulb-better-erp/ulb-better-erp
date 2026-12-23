//! The draft of the pipeline editor (#422, PIPE-02, PIPE-07,
//! `okf/architecture/bi-pipeline-editor.md`): `bi_platform.pipelines.draft`
//! turns a file into a spec and back and lists the problems, without
//! saving. Rights are those of an import ([`super::check`]); it never looks
//! the key up, so it tells nobody about a hidden pipeline (E3).

use laravel::http::{Next, Request, Response, middleware};
use serde::Serialize;
use serde_json::{Map, Value, json};
use ulb_bundle_bi_platform::pipeline::{self, MAX_BYTES, MAX_NODES, Problem, Spec};

use super::super::KEY;
use super::sources::path_problems;
use super::{AUTHOR, actor_holding, savable};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceOf, to_json};

const NAME: &str = "bi_platform.pipelines.draft";
const PATH: &str = "/api/bi/pipeline-draft";

/// A checked draft: both forms of the same pipeline, or its problems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Draft {
    /// The canonical Python file; `None` with problems.
    pub file: Option<String>,
    /// The spec `ulb-pipeline/1`; `None` with problems.
    pub spec: Option<Spec>,
    pub problems: Vec<Problem>,
}

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "file": {
                "type": "string", "maxLength": MAX_BYTES,
                "description": "The draft as a pipeline file (Python, format ulb-pipeline/1)"
            },
            "spec": { "type": "object", "description": "The draft as a spec ulb-pipeline/1, instead of `file`" },
        },
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: NAME, method: Method::Post, path: PATH, status: 200,
        description: "Checks a pipeline draft without saving: takes `file` or `spec` and answers both forms, or \
            every problem with its line. Needs the rights of an import: bi_platform.pipelines.author on the root \
            (.python for a Python node) and the clearance for every source service.",
        input_schema: schema, run: run_draft,
    }
}
inventory::submit! { CommandSpace { command: NAME, space: SpaceOf::Instance } }

fn run_draft(call: Call) -> CommandFuture {
    Box::pin(async move {
        let read = match (
            call.input.get("file").and_then(Value::as_str),
            call.input.get("spec").filter(|spec| spec.is_object()),
        ) {
            (Some(file), None) => pipeline::parse(file),
            (None, Some(spec)) => from_spec(spec),
            _ => return Err(laravel::abort_with(422, "exactly one of `file` and `spec`")),
        };
        to_json(draft(call.user.id, read).await?)
    })
}

/// The spec in `value`, by the rules of a file (E5): it is checked,
/// written and read back, so nothing passes here that no file can hold.
fn from_spec(value: &Value) -> Result<Spec, Vec<Problem>> {
    let refused = |reason: String| vec![Problem::at(0, reason)];
    // By number first: the search for a cycle grows with its square.
    if value["nodes"].as_array().is_some_and(|nodes| nodes.len() > MAX_NODES) {
        return Err(refused(format!("a pipeline has 1 to {MAX_NODES} nodes")));
    }
    let spec: Spec =
        serde_json::from_value(value.clone()).map_err(|error| refused(format!("no pipeline spec: {error}")))?;
    pipeline::validate(&spec)?;
    let read = pipeline::parse(&pipeline::write(&spec))?;
    if read == spec {
        Ok(spec)
    } else {
        Err(refused("the file would not read back as this spec".to_owned()))
    }
}

/// The answer to a draft read as `read`. Problems come before the rights
/// on its sources, as in an import, and name only what the caller sent.
async fn draft(user_id: u64, read: Result<Spec, Vec<Problem>>) -> laravel::Result<Draft> {
    let (actor, tree, holds) = actor_holding(user_id, &[AUTHOR]).await?;
    if !holds {
        return Err(laravel::abort_with(
            403,
            format!("checking a pipeline needs {AUTHOR} on the root"),
        ));
    }
    let spec = match read {
        Ok(spec) => spec,
        Err(problems) => {
            return Ok(Draft {
                file: None,
                spec: None,
                problems,
            });
        }
    };
    savable(&actor, &tree, &spec).await?;
    // A path that names no source is a mistake in the draft (#604).
    let problems: Vec<Problem> = path_problems(&spec)
        .into_iter()
        .map(|reason| Problem::at(0, reason))
        .collect();
    if !problems.is_empty() {
        return Ok(Draft {
            file: None,
            spec: None,
            problems,
        });
    }
    Ok(Draft {
        file: Some(pipeline::write(&spec)),
        spec: Some(spec),
        problems: Vec::new(),
    })
}

/// Where a wrapped spec waits while the input middleware works.
const WRAPPED: &str = "\u{0}spec";

/// The way a draft reaches the platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Door {
    Rest,
    Mcp,
}

/// The door behind `path`, if a draft can come through it: the router also
/// takes a trailing slash.
fn door(path: &str) -> Option<Door> {
    match path.trim_end_matches('/') {
        PATH => Some(Door::Rest),
        "/mcp" => Some(Door::Mcp),
        _ => None,
    }
}

/// The arguments of the draft command in the input of a request: the whole
/// input on REST, the arguments of the call on MCP.
fn arguments(door: Door, input: &mut Map<String, Value>) -> Option<&mut Map<String, Value>> {
    if door == Door::Rest {
        return Some(input);
    }
    let params = input.get_mut("params")?;
    if params["name"] != NAME {
        return None;
    }
    params.get_mut("arguments")?.as_object_mut()
}

/// Before the input middleware trims texts and turns empty ones into null:
/// a draft's spec becomes one JSON text, which neither changes. A spec is
/// a file in another form, and its spaces and empty texts belong to it.
///
/// # Errors
///
/// Those of the request.
#[middleware]
pub async fn wrap_spec(mut request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(door) = door(request.path()) {
        request.transform_input(move |input| {
            let Some(arguments) = arguments(door, input) else {
                return;
            };
            arguments.remove(WRAPPED);
            if let Some(spec) = arguments
                .get("spec")
                .filter(|spec| spec.is_object())
                .map(Value::to_string)
            {
                arguments.remove("spec");
                arguments.insert(WRAPPED.to_owned(), Value::String(spec));
            }
        });
    }
    Ok(next.run(request).await)
}

/// After the input middleware: the counterpart of [`wrap_spec`].
///
/// # Errors
///
/// Those of the request.
#[middleware]
pub async fn unwrap_spec(mut request: Request, next: Next) -> laravel::Result<Response> {
    if let Some(door) = door(request.path()) {
        request.transform_input(move |input| {
            if let Some(arguments) = arguments(door, input)
                && let Some(Value::String(text)) = arguments.remove(WRAPPED)
                && let Ok(spec) = serde_json::from_str(&text)
            {
                arguments.insert("spec".to_owned(), spec);
            }
        });
    }
    Ok(next.run(request).await)
}
