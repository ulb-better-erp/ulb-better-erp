//! Pipelines in a GitLab repository (#424, PIPE-13): which pushes import,
//! which files are pipelines, and the GitLab requests that read them,
//! comment on a refused push and open a merge request for a proposal.
//!
//! The platform imports on a push to the default branch of the one
//! configured project and never writes to that branch: a change asked for in
//! the platform becomes a branch, a commit and a merge request, and the
//! merge in GitLab is the push that imports. Everything here is pure (the
//! requests are values; [`ensure`] takes a transport), the glue that reads
//! and stores is in the application.

use std::collections::BTreeSet;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ulb_bundle_gitlab_sync::api::{self, Failure, Method, Request, Transport};

/// The directory of the repository that holds the pipeline files.
pub const DIRECTORY: &str = "pipelines/";

/// The source of a linked account (`identities::link`) whose name is the
/// pusher's immutable GitLab user id, in decimal (#424 fix 3).
pub const LINK_SOURCE: &str = "gitlab-user";

/// First key of the database lock per pipeline that an import of a push
/// takes before it looks at the latest version (`pg_advisory_xact_lock`
/// with two keys, a key space apart from the one-key locks): the issue
/// that brought it, #424 (review 2, L1).
pub const LOCK_CLASS: i32 = 424;

/// Second key of the lock per pipeline: a hash of the pipeline's key,
/// folded into 32 bits. Two keys may share it; they then wait for each
/// other, which is safe.
#[must_use]
pub fn lock_key(key: &str) -> i32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in key.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    i32::from_ne_bytes(hash.to_ne_bytes())
}

/// The locks an import of a push takes, one per pipeline key: the
/// [`lock_key`] values, sorted and unique, in the order they are taken
/// (#424 review 3, D6), so two jobs never wait for each other in a circle.
#[must_use]
pub fn lock_ids<'a>(keys: impl IntoIterator<Item = &'a str>) -> Vec<i32> {
    keys.into_iter()
        .map(lock_key)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// One push to the repository, as the webhook reads it: a claim, until
/// [`confirm`] builds the facts from GitLab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Push {
    /// `project.path_with_namespace`, such as `bi/pipelines`.
    pub project: String,
    /// The pushed branch, without `refs/heads/`.
    pub branch: String,
    /// The default branch as the payload claims it; the import replaces it
    /// with GitLab's ([`on_default_branch`], #913).
    pub default_branch: String,
    pub before: String,
    pub after: String,
    /// The pusher's immutable GitLab user id (`user_id`).
    pub user_id: u64,
    /// The pusher's GitLab user name, only for the mention in a comment.
    pub username: String,
}

/// A change of a pipeline asked for in the platform, delivered as a merge request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    /// Random, 16 hex digits.
    pub id: String,
    /// Full path of the project, such as `bi/pipelines`.
    pub project: String,
    /// The file's path in the repository.
    pub path: String,
    /// The pipeline's key.
    pub key: String,
    /// The canonical file.
    pub file: String,
    /// Who asked, named in the merge request's text.
    pub author: String,
}

/// A merge request as the platform keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergeRequest {
    pub iid: u64,
    pub web_url: String,
    pub state: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// Longest path of a pipeline file, in bytes.
const MAX_PATH: usize = 200;

/// Most problems a refusal lists.
const MAX_PROBLEMS: usize = 20;

/// Most characters of one listed problem.
const MAX_PROBLEM_CHARS: usize = 300;

/// Whether `path` is a pipeline file of the repository: `*.py` below
/// [`DIRECTORY`], at most 200 bytes, only the bytes `A-Z a-z 0-9 . _ - /`
/// (#1003) and no segment that is empty, `.` or `..`.
#[must_use]
pub fn is_pipeline_path(path: &str) -> bool {
    path.len() <= MAX_PATH
        && path.starts_with(DIRECTORY)
        && path.rsplit_once('.').is_some_and(|(_, extension)| extension == "py")
        && path.len() > DIRECTORY.len() + ".py".len()
        && is_plain_path(path)
}

/// Whether `path` has only the bytes `A-Z a-z 0-9 . _ - /` and no segment
/// that is empty, `.` or `..` (#1003).
fn is_plain_path(path: &str) -> bool {
    path.bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'/'))
        && path.split('/').all(|segment| !matches!(segment, "" | "." | ".."))
}

/// The paths below [`DIRECTORY`] ending in `.py` whose name breaks the
/// plain character set ([`is_plain_path`]), sorted and unique: a push with
/// one is refused aloud instead of skipping the file unseen (#1003).
fn odd<'a>(paths: impl Iterator<Item = &'a str>) -> Vec<String> {
    paths
        .filter(|path| {
            path.starts_with(DIRECTORY)
                && path.rsplit_once('.').is_some_and(|(_, extension)| extension == "py")
                && !is_plain_path(path)
        })
        .map(str::to_owned)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn text<'a>(body: &'a Value, path: &[&str]) -> Option<&'a str> {
    path.iter().try_fold(body, |value, name| value.get(name))?.as_str()
}

/// `value` when it is a commit SHA: 40 or 64 lower-case hex digits.
fn sha(value: &str) -> Option<String> {
    let hex = value.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    (hex && matches!(value.len(), 40 | 64)).then(|| value.to_owned())
}

/// The push of a `Push Hook` event, or `None` (another event, a tag, a
/// missing field).
#[must_use]
pub fn read_push(event: &str, body: &Value) -> Option<Push> {
    if event != "Push Hook" || text(body, &["object_kind"])? != "push" {
        return None;
    }
    Some(Push {
        project: text(body, &["project", "path_with_namespace"])?.to_owned(),
        branch: text(body, &["ref"])?.strip_prefix("refs/heads/")?.to_owned(),
        default_branch: text(body, &["project", "default_branch"])?.to_owned(),
        before: sha(text(body, &["before"])?)?,
        after: sha(text(body, &["after"])?)?,
        user_id: body.get("user_id")?.as_u64()?,
        username: text(body, &["user_username"])?.to_owned(),
    })
}

/// Whether `push` imports into the platform configured for `configured`:
/// the project is the one (GitLab paths compare without case), the branch
/// is its default branch and was not deleted.
#[must_use]
pub fn imports(push: &Push, configured: &str) -> bool {
    push.project.eq_ignore_ascii_case(configured)
        && push.branch == push.default_branch
        && !push.after.is_empty()
        && !push.after.bytes().all(|byte| byte == b'0')
}

fn project_path(project: &str) -> String {
    format!("/projects/{}", api::encode_path(project))
}

/// The comparison of two commits.
#[must_use]
pub fn compare(project: &str, from: &str, to: &str) -> Request {
    Request {
        query: vec![("from", from.to_owned()), ("to", to.to_owned())],
        ..Request::new(format!("{}/repository/compare", project_path(project)))
    }
}

/// The pipeline files a comparison adds, changes or renames to (by new
/// path), sorted and unique; deleted files are left out.
#[must_use]
pub fn changed_in_compare(body: &Value) -> Vec<String> {
    let diffs = body
        .get("diffs")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    diffs
        .iter()
        .filter(|diff| diff.get("deleted_file").and_then(Value::as_bool) != Some(true))
        .filter_map(|diff| text(diff, &["new_path"]))
        .filter(|path| is_pipeline_path(path))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The odd pipeline paths ([`odd`]) a comparison adds, changes or renames to.
#[must_use]
pub fn odd_in_compare(body: &Value) -> Vec<String> {
    let diffs = body
        .get("diffs")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    odd(diffs
        .iter()
        .filter(|diff| diff.get("deleted_file").and_then(Value::as_bool) != Some(true))
        .filter_map(|diff| text(diff, &["new_path"])))
}

/// Whether a comparison lists every change (#424 review 3, D4): GitLab
/// cuts the list when the comparison takes too long (`compare_timeout`) or
/// is too large (`overflow`); without a `diffs` array there is no list.
#[must_use]
pub fn compare_is_complete(body: &Value) -> bool {
    let cut = |flag: &str| body.get(flag) == Some(&Value::Bool(true));
    body.get("diffs").is_some_and(Value::is_array) && !cut("compare_timeout") && !cut("overflow")
}

/// The files below [`DIRECTORY`] at `reference`, recursively: a list, read
/// with `api::fetch_all` (#424 review 2, L3).
#[must_use]
pub fn tree(project: &str, reference: &str) -> Request {
    Request {
        query: vec![
            ("path", DIRECTORY.trim_end_matches('/').to_owned()),
            ("recursive", "true".to_owned()),
            ("ref", reference.to_owned()),
        ],
        ..Request::new(format!("{}/repository/tree", project_path(project)))
    }
}

/// The pipeline files of a tree listing: blobs only, sorted and unique.
#[must_use]
pub fn paths_in_tree(items: &[Value]) -> Vec<String> {
    items
        .iter()
        .filter(|item| text(item, &["type"]) == Some("blob"))
        .filter_map(|item| text(item, &["path"]))
        .filter(|path| is_pipeline_path(path))
        .map(str::to_owned)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The odd pipeline paths ([`odd`]) of a tree listing's blobs.
#[must_use]
pub fn odd_in_tree(items: &[Value]) -> Vec<String> {
    odd(items
        .iter()
        .filter(|item| text(item, &["type"]) == Some("blob"))
        .filter_map(|item| text(item, &["path"])))
}

/// The merge base of commits `a` and `b` (#424 fix 1): `a` is `b` or an
/// ancestor of `b` exactly when the answer's `id` is `a`.
#[must_use]
pub fn merge_base(project: &str, a: &str, b: &str) -> Request {
    Request {
        query: vec![("refs[]", a.to_owned()), ("refs[]", b.to_owned())],
        ..Request::new(format!("{}/repository/merge_base", project_path(project)))
    }
}

/// The push events of the project after the day `after_date`
/// (`YYYY-MM-DD`, GitLab's `after` is exclusive): a list, read with
/// `api::fetch_all` (#424 review 4, F2).
#[must_use]
pub fn push_events(project: &str, after_date: &str) -> Request {
    Request {
        query: vec![("action", "pushed".to_owned()), ("after", after_date.to_owned())],
        ..Request::new(format!("{}/events", project_path(project)))
    }
}

/// The project `project` itself (its `default_branch`).
#[must_use]
pub fn project(project: &str) -> Request {
    Request::new(project_path(project))
}

/// The push of the webhook with the default branch GitLab names for the
/// configured project (`project_body`, the answer of [`project`]), if it
/// still imports then (#913): the payload's `project.default_branch` is
/// only the caller's claim. `None` when GitLab names no default branch.
#[must_use]
pub fn on_default_branch(push: &Push, configured: &str, project_body: &Value) -> Option<Push> {
    let default_branch = text(project_body, &["default_branch"])?;
    let push = Push {
        default_branch: default_branch.to_owned(),
        ..push.clone()
    };
    imports(&push, configured).then_some(push)
}

/// A push whose every fact the import decides on comes from GitLab (#913):
/// built by [`confirm`] from GitLab's push event, never from a payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirmed(Push);

impl Confirmed {
    /// The confirmed facts.
    #[must_use]
    pub const fn push(&self) -> &Push {
        &self.0
    }
}

/// The push of GitLab's push `events` that the webhook named: the same
/// author (`author_id == user_id`), a branch push (`ref_type`) to the
/// default branch (`ref`, without `refs/heads/`; `push.default_branch` must
/// be GitLab's, [`on_default_branch`]), from `before` (`null` on a new
/// branch, then `before` is all zeros) to `after` (#424 review 4, F2). The
/// facts are the event's: its author id and user name (`author_username`,
/// none: no mention), ref and commits (#913).
#[must_use]
pub fn confirm(events: &[Value], push: &Push) -> Option<Confirmed> {
    let zero = push.before.bytes().all(|byte| byte == b'0');
    let event = events.iter().find(|event| {
        let from = event.pointer("/push_data/commit_from").and_then(Value::as_str);
        event.get("author_id").and_then(Value::as_u64) == Some(push.user_id)
            && text(event, &["push_data", "ref"]) == Some(push.default_branch.as_str())
            && text(event, &["push_data", "ref_type"]) == Some("branch")
            && text(event, &["push_data", "commit_to"]) == Some(push.after.as_str())
            && match from {
                Some(from) => from == push.before,
                None => zero,
            }
    })?;
    let fact = |path: &[&str]| text(event, path).map(str::to_owned);
    let branch = fact(&["push_data", "ref"])?;
    Some(Confirmed(Push {
        project: push.project.clone(),
        default_branch: branch.clone(),
        branch,
        before: fact(&["push_data", "commit_from"]).unwrap_or_else(|| "0".repeat(push.before.len())),
        after: fact(&["push_data", "commit_to"])?,
        user_id: event.get("author_id")?.as_u64()?,
        username: fact(&["author_username"])
            .or_else(|| fact(&["author", "username"]))
            .unwrap_or_default(),
    }))
}

/// Whether GitLab's push `events` hold the push the webhook named ([`confirm`]).
#[must_use]
pub fn is_verified_push(events: &[Value], push: &Push) -> bool {
    confirm(events, push).is_some()
}

/// The branch `name` of the project (its `commit.id` is the head).
#[must_use]
pub fn branch(project: &str, name: &str) -> Request {
    Request::new(format!(
        "{}/repository/branches/{}",
        project_path(project),
        api::encode_path(name)
    ))
}

/// The commit id of a branch answer.
#[must_use]
pub fn head_of(body: &Value) -> Option<&str> {
    text(body, &["commit", "id"])
}

/// Whether a merge base answer says `commit` is the base itself, that is
/// `commit` is the head or an ancestor of it.
#[must_use]
pub fn is_ancestor(body: &Value, commit: &str) -> bool {
    text(body, &["id"]) == Some(commit)
}

/// The file `path` at `reference`.
#[must_use]
pub fn file(project: &str, path: &str, reference: &str) -> Request {
    Request {
        query: vec![("ref", reference.to_owned())],
        ..Request::new(format!(
            "{}/repository/files/{}",
            project_path(project),
            api::encode_path(path)
        ))
    }
}

/// The text of a file answer: base64, UTF-8, at most
/// [`crate::pipeline::MAX_BYTES`] bytes (checked before and after decoding).
///
/// # Errors
///
/// One sentence why the content is no pipeline text.
pub fn content_of(body: &Value) -> Result<String, String> {
    if text(body, &["encoding"]) != Some("base64") {
        return Err("GitLab did not send the file as base64".to_owned());
    }
    let content = text(body, &["content"]).ok_or_else(|| "GitLab sent no content".to_owned())?;
    let too_large = || format!("the file has more than {} bytes", crate::pipeline::MAX_BYTES);
    if content.len() > crate::pipeline::MAX_BYTES.div_ceil(3) * 4 + 4 {
        return Err(too_large());
    }
    let clean: String = content.chars().filter(|c| !matches!(c, '\n' | '\r')).collect();
    let bytes = STANDARD
        .decode(clean)
        .map_err(|_| "the content is no valid base64".to_owned())?;
    if bytes.len() > crate::pipeline::MAX_BYTES {
        return Err(too_large());
    }
    String::from_utf8(bytes).map_err(|_| "the file is not UTF-8 text".to_owned())
}

/// A comment on commit `sha`.
#[must_use]
pub fn comment(project: &str, sha: &str, note: &str) -> Request {
    Request::write(
        Method::Post,
        format!(
            "{}/repository/commits/{}/comments",
            project_path(project),
            api::encode_path(sha)
        ),
        json!({ "note": note }),
    )
}

fn is_user_name(name: &str) -> bool {
    (1..=255).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

/// One problem as a bullet of inline code: no mention, reference, image or
/// markdown of its text renders. Backticks become `'`.
fn bullet(problem: &str) -> String {
    let flat: String = problem
        .chars()
        .map(|c| match c {
            '\n' | '\r' => ' ',
            '`' => '\'',
            other => other,
        })
        .collect();
    if flat.chars().count() > MAX_PROBLEM_CHARS {
        let cut: String = flat.chars().take(MAX_PROBLEM_CHARS - 1).collect();
        format!("- `{cut}…`")
    } else {
        format!("- `{flat}`")
    }
}

/// The note on a refused push (German): nothing was imported, one bullet
/// per problem. It mentions the pusher only when `username` is a safe
/// GitLab name, so no text of GitLab can mention anyone else.
#[must_use]
pub fn refusal_note(username: &str, problems: &[String]) -> String {
    let mention = if is_user_name(username) {
        format!("@{username} ")
    } else {
        String::new()
    };
    let list: Vec<String> = problems
        .iter()
        .take(MAX_PROBLEMS)
        .map(|problem| bullet(problem))
        .collect();
    let more = if problems.len() > MAX_PROBLEMS {
        format!("\n\n… und {} weitere Probleme.", problems.len() - MAX_PROBLEMS)
    } else {
        String::new()
    };
    format!(
        "{mention}Dieser Push hat nichts importiert, die Pipelines der Plattform bleiben unverändert:\n\n{}{more}\n\n\
         Bitte die Punkte beheben und erneut pushen.",
        list.join("\n")
    )
}

/// The branch of a proposal.
#[must_use]
pub fn branch_name(proposal: &Proposal) -> String {
    format!("ulb/pipeline-{}-{}", proposal.key, proposal.id)
}

/// The marker in the merge request's text that names proposal `id`.
#[must_use]
pub fn marker(id: &str) -> String {
    format!("<!-- ulb:PIPE-{id} -->")
}

/// The merge request's text: who asked, that review decides, and the marker.
fn description(proposal: &Proposal) -> String {
    format!(
        "Änderung an der Pipeline `{}` in `{}`, vorgeschlagen von {} in der BI-Plattform.\n\n\
         Die Plattform führt diesen Merge Request nie selbst zusammen: Das Review hier entscheidet. \
         Der Merge importiert die Datei als neue Version.\n\n{}",
        proposal.key,
        proposal.path,
        proposal.author,
        marker(&proposal.id)
    )
}

#[derive(Debug, Deserialize)]
struct Project {
    default_branch: Option<String>,
}

fn merge_requests_of(project: &str, branch: &str) -> Request {
    Request {
        query: vec![("state", "all".to_owned()), ("source_branch", branch.to_owned())],
        ..Request::new(format!("{}/merge_requests", project_path(project)))
    }
}

fn commit(proposal: &Proposal, branch: &str, base: &str, action: &str) -> Request {
    Request::write(
        Method::Post,
        format!("{}/repository/commits", project_path(&proposal.project)),
        json!({
            "branch": branch,
            "start_branch": base,
            "commit_message": format!("Pipeline {} ändern (PIPE-{})", proposal.key, proposal.id),
            "actions": [{ "action": action, "file_path": proposal.path, "content": proposal.file }],
        }),
    )
}

fn open(proposal: &Proposal, branch: &str, base: &str) -> Request {
    Request::write(
        Method::Post,
        format!("{}/merge_requests", project_path(&proposal.project)),
        json!({
            "source_branch": branch,
            "target_branch": base,
            "title": format!("Pipeline {} ändern", proposal.key),
            "description": description(proposal),
            "remove_source_branch": true,
        }),
    )
}

/// Whether the file of `proposal` exists on `base` (the commit updates it)
/// or not (the commit creates it).
async fn action_for(transport: &impl Transport, proposal: &Proposal, base: &str) -> Result<&'static str, Failure> {
    match api::fetch::<Value>(transport, &file(&proposal.project, &proposal.path, base)).await {
        Ok(_) => Ok("update"),
        Err(Failure::NotFound(_)) => Ok("create"),
        Err(failure) => Err(failure),
    }
}

/// The branch, commit and merge request of `proposal`, each made only once:
/// a repeated delivery finds the merge request by its marker, or the branch
/// (made together with the commit) and opens only the merge request.
///
/// # Errors
///
/// A [`Failure`] of GitLab; [`Failure::Invalid`] when the project has no
/// default branch.
pub async fn ensure(transport: &impl Transport, proposal: &Proposal) -> Result<MergeRequest, Failure> {
    let branch = branch_name(proposal);
    let found: Vec<MergeRequest> = api::fetch_all(transport, &merge_requests_of(&proposal.project, &branch)).await?;
    let mark = marker(&proposal.id);
    if let Some(found) = found
        .into_iter()
        .find(|request| request.description.as_deref().is_some_and(|text| text.contains(&mark)))
    {
        return Ok(found);
    }
    let project: Project = api::fetch(transport, &project(&proposal.project)).await?;
    let base = project
        .default_branch
        .ok_or_else(|| Failure::Invalid(format!("project {} has no default branch", proposal.project)))?;
    let branch_request = Request::new(format!(
        "{}/repository/branches/{}",
        project_path(&proposal.project),
        api::encode_path(&branch)
    ));
    let made = match api::fetch::<Value>(transport, &branch_request).await {
        Ok(_) => true,
        Err(Failure::NotFound(_)) => false,
        Err(failure) => return Err(failure),
    };
    if !made {
        let action = action_for(transport, proposal, &base).await?;
        api::fetch::<Value>(transport, &commit(proposal, &branch, &base, action)).await?;
    }
    api::fetch(transport, &open(proposal, &branch, &base)).await
}

#[cfg(test)]
#[path = "git_tests.rs"]
mod git_tests;
