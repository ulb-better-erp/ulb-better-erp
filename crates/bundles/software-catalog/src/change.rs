//! A change of an entity as a merge request (#339, CAT-03): which fields a
//! form edits per kind, how an edit applies to the document in the file
//! (unknown fields and other documents kept), and the GitLab requests that
//! turn it into branch, commit and merge request.
//!
//! The fields are derived from the same rules that read a document
//! ([`crate::entity`]), so a kind's reference fields are editable without
//! a list of their own. The platform never merges and never writes to the
//! default branch: the merge request's review is the gate.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use ulb_bundle_gitlab_sync::api::{self, Failure, Method, Request, Transport};

use crate::entity::{self, EntityRef, Kind, Problem, spec_rules};
use crate::gitlab;
use crate::yaml;
use crate::{FILE_NAME, write_file};

/// Longest title, or text of a list entry.
pub const MAX_TEXT: usize = 200;

/// Longest description.
pub const MAX_DESCRIPTION: usize = 4000;

/// Most entries of one list field.
pub const MAX_ENTRIES: usize = 50;

/// What a form field holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum Shape {
    /// One line of text.
    Text,
    /// Several lines.
    LongText,
    /// A list of tags.
    Tags,
    /// A list of links `{url, title}`.
    Links,
    /// One reference; `kinds` the target may have (empty: any).
    Ref {
        default_kind: Option<&'static str>,
        kinds: &'static [&'static str],
    },
    /// A list of references.
    Refs {
        default_kind: Option<&'static str>,
        kinds: &'static [&'static str],
    },
}

/// One editable field: its path in the document, such as `spec.owner`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EditField {
    pub path: String,
    #[serde(flatten)]
    pub shape: Shape,
    pub required: bool,
}

/// The fields a form edits for `kind`: title, description, tags and links,
/// the kind's required text fields (an API's `definition` stays in the
/// file) and every reference field of its spec.
#[must_use]
pub fn editable(kind: Kind) -> Vec<EditField> {
    let field = |path: &str, shape: Shape, required: bool| EditField {
        path: path.to_owned(),
        shape,
        required,
    };
    let mut fields = vec![
        field("metadata.title", Shape::Text, false),
        field("metadata.description", Shape::LongText, false),
    ];
    let (texts, refs) = spec_rules(kind);
    for text in texts.iter().filter(|text| **text != "definition") {
        fields.push(field(&format!("spec.{text}"), Shape::Text, true));
    }
    for rule in refs {
        let shape = if rule.list {
            Shape::Refs {
                default_kind: rule.default_kind,
                kinds: rule.kinds,
            }
        } else {
            Shape::Ref {
                default_kind: rule.default_kind,
                kinds: rule.kinds,
            }
        };
        fields.push(field(&format!("spec.{}", rule.name), shape, rule.name == "owner"));
    }
    fields.push(field("metadata.tags", Shape::Tags, false));
    fields.push(field("metadata.links", Shape::Links, false));
    fields
}

/// The current value of `field` in `document`, as the form shows it.
#[must_use]
pub fn value_of(document: &Value, field: &EditField) -> Value {
    let found = at(document, &field.path).cloned().unwrap_or(Value::Null);
    match (&field.shape, found) {
        (Shape::Tags | Shape::Refs { .. } | Shape::Links, Value::Null) => Value::Array(Vec::new()),
        (_, value) => value,
    }
}

fn at<'a>(document: &'a Value, path: &str) -> Option<&'a Value> {
    let (part, key) = path.split_once('.')?;
    document.get(part)?.get(key)
}

/// `document` with `edit` applied: a field given empty is removed, one
/// given as it stands (references compared as Backstage does) keeps its
/// original spelling, and a field not given stays. The result must read
/// as an entity of the same reference.
///
/// # Errors
///
/// Every problem: unknown or ill-shaped fields, and what the entity's
/// rules refuse in the result.
pub fn apply(document: &Value, edit: &Map<String, Value>) -> Result<Value, Vec<Problem>> {
    let before = entity::read(document)?;
    let Some(kind) = before.kind else {
        return Err(vec![Problem::new("kind", "is not edited here")]);
    };
    let fields = editable(kind);
    let namespace = before.reference.namespace.clone();
    let mut problems = Vec::new();
    let mut out = document.clone();
    for (path, given) in edit {
        let Some(field) = fields.iter().find(|field| &field.path == path) else {
            problems.push(Problem::new(path, "is not edited here"));
            continue;
        };
        match normalise(field, given) {
            Err(message) => problems.push(Problem::new(path, message)),
            Ok(value) => {
                let current = at(document, path);
                if !current.is_some_and(|current| same(field, current, &value, &namespace)) {
                    put(&mut out, path, value);
                }
            }
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let after = entity::read(&out)?;
    if after.reference != before.reference {
        return Err(vec![Problem::new("metadata.name", "cannot change in an edit")]);
    }
    Ok(out)
}

/// The value as it is written; `Null` removes the field.
fn normalise(field: &EditField, given: &Value) -> Result<Value, String> {
    match &field.shape {
        Shape::Text | Shape::Ref { .. } => text(given, MAX_TEXT),
        Shape::LongText => text(given, MAX_DESCRIPTION),
        Shape::Tags | Shape::Refs { .. } => {
            let items = list(given)?;
            let texts = items
                .iter()
                .map(|item| text(item, MAX_TEXT))
                .collect::<Result<Vec<_>, _>>()?;
            let kept: Vec<Value> = texts.into_iter().filter(|value| !value.is_null()).collect();
            Ok(if kept.is_empty() {
                Value::Null
            } else {
                Value::Array(kept)
            })
        }
        Shape::Links => {
            let mut kept = Vec::new();
            for item in list(given)? {
                let url = text(item.get("url").unwrap_or(&Value::Null), MAX_TEXT)?;
                let title = text(item.get("title").unwrap_or(&Value::Null), MAX_TEXT)?;
                match (url, title) {
                    (Value::Null, Value::Null) => {}
                    (Value::Null, _) => return Err("a link needs its address".to_owned()),
                    (url, Value::Null) => kept.push(json!({ "url": url })),
                    (url, title) => kept.push(json!({ "url": url, "title": title })),
                }
            }
            Ok(if kept.is_empty() {
                Value::Null
            } else {
                Value::Array(kept)
            })
        }
    }
}

fn list(given: &Value) -> Result<&Vec<Value>, String> {
    match given {
        Value::Array(items) if items.len() <= MAX_ENTRIES => Ok(items),
        Value::Array(_) => Err(format!("has at most {MAX_ENTRIES} entries")),
        _ => Err("must be a list".to_owned()),
    }
}

fn text(given: &Value, most: usize) -> Result<Value, String> {
    match given {
        Value::Null => Ok(Value::Null),
        Value::String(text) => {
            let text = text.trim();
            if text.chars().count() > most {
                return Err(format!("has at most {most} characters"));
            }
            Ok(if text.is_empty() {
                Value::Null
            } else {
                Value::String(text.to_owned())
            })
        }
        _ => Err("must be text".to_owned()),
    }
}

/// Whether `value` says what `current` says: references compared as
/// Backstage compares them, so `team-a` and `group:default/team-a` are one.
fn same(field: &EditField, current: &Value, value: &Value, namespace: &str) -> bool {
    let target = |text: &Value, default_kind| {
        text.as_str()
            .and_then(|text| EntityRef::parse(text, default_kind, namespace).ok())
    };
    match (&field.shape, current, value) {
        (Shape::Ref { default_kind, .. }, current, value) => {
            target(current, *default_kind).is_some() && target(current, *default_kind) == target(value, *default_kind)
        }
        (Shape::Refs { default_kind, .. }, Value::Array(current), Value::Array(value)) => {
            current.len() == value.len()
                && current.iter().zip(value).all(|(current, value)| {
                    target(current, *default_kind).is_some()
                        && target(current, *default_kind) == target(value, *default_kind)
                })
        }
        _ => current == value,
    }
}

fn put(document: &mut Value, path: &str, value: Value) {
    let Some((part, key)) = path.split_once('.') else {
        return;
    };
    let Some(root) = document.as_object_mut() else {
        return;
    };
    let section = root.entry(part.to_owned()).or_insert_with(|| Value::Object(Map::new()));
    if let Some(section) = section.as_object_mut() {
        if value.is_null() {
            section.remove(key);
        } else {
            section.insert(key.to_owned(), value);
        }
    }
}

/// The file `text` with the document of `reference` edited; every other
/// document is written with the same values. The platform's writer makes
/// the YAML, never text from the form (no further document can slip in).
///
/// # Errors
///
/// The file does not read, no longer holds the entity, or the edit is
/// refused; one sentence.
pub fn rewrite(text: &str, reference: &EntityRef, edit: &Map<String, Value>) -> Result<String, String> {
    let mut documents = yaml::load(text).map_err(|error| error.to_string())?;
    let index = documents
        .iter()
        .position(|document| entity::read(document).is_ok_and(|read| &read.reference == reference))
        .ok_or_else(|| format!("{reference} is no longer in {FILE_NAME}"))?;
    let edited = apply(&documents[index], edit)
        .map_err(|problems| problems.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))?;
    documents[index] = edited;
    Ok(write_file(&documents))
}

/// The branch of change `number`: `catalog/<name>-<number>`, the name
/// reduced to `[a-z0-9-]`.
#[must_use]
pub fn branch_name(reference: &EntityRef, number: u64) -> String {
    let mut slug = String::new();
    for character in reference.name.chars() {
        let character = character.to_ascii_lowercase();
        if character.is_ascii_alphanumeric() {
            slug.push(character);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug: String = slug.chars().take(40).collect();
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        format!("catalog/change-{number}")
    } else {
        format!("catalog/{slug}-{number}")
    }
}

/// The marker in the merge request's text that names change `number`.
#[must_use]
pub fn marker(number: u64) -> String {
    format!("<!-- ulb:CAT-{number} -->")
}

/// What the platform asks GitLab for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// The change's number (its row).
    pub number: u64,
    pub project: u64,
    pub reference: EntityRef,
    pub edit: Map<String, Value>,
    /// Who asked, named in the merge request's text.
    pub author: String,
}

/// A merge request as the platform keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeRequest {
    pub iid: u64,
    pub web_url: String,
    /// `opened`, `merged`, `closed` or `locked`.
    pub state: String,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Project {
    default_branch: Option<String>,
}

/// The merge requests whose source is `branch`, any state.
#[must_use]
pub fn merge_requests_of(project: u64, branch: &str) -> Request {
    Request {
        query: vec![("state", "all".to_owned()), ("source_branch", branch.to_owned())],
        ..Request::new(format!("/projects/{project}/merge_requests"))
    }
}

/// Merge request `iid` of `project`.
#[must_use]
pub fn merge_request(project: u64, iid: u64) -> Request {
    Request::new(format!("/projects/{project}/merge_requests/{iid}"))
}

fn project_of(project: u64) -> Request {
    Request::new(format!("/projects/{project}"))
}

fn branch_of(project: u64, branch: &str) -> Request {
    Request::new(format!(
        "/projects/{project}/repository/branches/{}",
        api::encode_path(branch)
    ))
}

/// One commit on a new branch from the default branch, as GitLab's commits API takes it.
#[must_use]
pub fn commit(project: u64, branch: &str, base: &str, message: &str, content: &str) -> Request {
    Request::write(
        Method::Post,
        format!("/projects/{project}/repository/commits"),
        json!({
            "branch": branch,
            "start_branch": base,
            "commit_message": message,
            "actions": [{ "action": "update", "file_path": FILE_NAME, "content": content }],
        }),
    )
}

/// The merge request of `plan` from `branch` into `base`.
#[must_use]
pub fn open(plan: &Plan, branch: &str, base: &str) -> Request {
    Request::write(
        Method::Post,
        format!("/projects/{}/merge_requests", plan.project),
        json!({
            "source_branch": branch,
            "target_branch": base,
            "title": format!("Softwarekatalog: {} ändern", plan.reference),
            "description": description(plan),
            "remove_source_branch": true,
        }),
    )
}

/// The merge request's text: who asked, that review decides, and the marker.
#[must_use]
pub fn description(plan: &Plan) -> String {
    format!(
        "Änderung an `{}` in der {FILE_NAME}, vorgeschlagen von {} im Softwarekatalog der Plattform.\n\n\
         Die Plattform führt diesen Merge Request nie selbst zusammen: Das Review hier entscheidet.\n\n{}",
        plan.reference,
        plan.author,
        marker(plan.number)
    )
}

/// The branch, commit and merge request of `plan`, each made only once: a
/// repeated delivery finds the merge request by its marker, or the branch
/// (made together with the commit) and opens only the merge request.
///
/// # Errors
///
/// A [`Failure`] of GitLab; [`Failure::Invalid`] when the project has no
/// default branch or file, or the file no longer takes the edit.
pub async fn ensure(transport: &impl Transport, plan: &Plan) -> Result<MergeRequest, Failure> {
    let branch = branch_name(&plan.reference, plan.number);
    let found: Vec<MergeRequest> = api::fetch_all(transport, &merge_requests_of(plan.project, &branch)).await?;
    let mark = marker(plan.number);
    if let Some(found) = found
        .into_iter()
        .find(|request| request.description.as_deref().is_some_and(|text| text.contains(&mark)))
    {
        return Ok(found);
    }
    let project: Project = api::fetch(transport, &project_of(plan.project)).await?;
    let base = project
        .default_branch
        .ok_or_else(|| Failure::Invalid(format!("project {} has no default branch", plan.project)))?;
    let made = match api::fetch::<Value>(transport, &branch_of(plan.project, &branch)).await {
        Ok(_) => true,
        Err(Failure::NotFound(_)) => false,
        Err(failure) => return Err(failure),
    };
    if !made {
        let text = gitlab::current_text(transport, plan.project)
            .await?
            .ok_or_else(|| Failure::Invalid(format!("project {} has no {FILE_NAME}", plan.project)))?;
        let content = rewrite(&text, &plan.reference, &plan.edit).map_err(Failure::Invalid)?;
        let message = format!("Softwarekatalog: {} ändern (CAT-{})", plan.reference, plan.number);
        api::fetch::<Value>(transport, &commit(plan.project, &branch, &base, &message, &content)).await?;
    }
    api::fetch(transport, &open(plan, &branch, &base)).await
}

#[cfg(test)]
#[path = "change_tests.rs"]
mod tests;
