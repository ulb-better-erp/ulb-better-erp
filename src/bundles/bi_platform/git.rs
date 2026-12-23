//! Pipelines in a GitLab repository (#424, PIPE-13). The rules are
//! `ulb_bundle_bi_platform::git`; here are the glue and the doors.
//!
//! * **Configuration:** `BI_PIPELINES_GITLAB_PROJECT` names the one project
//!   (such as `bi/pipelines`); the GitLab instance, token and webhook token
//!   are those of the bundle gitlab-sync. Unset: Git sync is off, the webhook
//!   ignores pushes and a proposal answers `409`.
//! * **Import:** `POST /webhooks/bi-pipelines` takes a push to the default
//!   branch of that project and queues [`ImportPush`]. The payload is only a
//!   pointer and a filter, GitLab is asked for the facts (#913): the
//!   default branch is the project's in GitLab, not the payload's; the
//!   commit must be the head of that branch or an ancestor of it; and the
//!   project's push events (Events API, three days back) must hold this push
//!   (author, branch, `commit_from`, `commit_to`); otherwise the push is
//!   ignored, without a comment. From then on only the event's facts are
//!   used ([`Confirmed`]): author id and name, branch, commits. A file name
//!   below `pipelines/` outside `A-Z a-z 0-9 . _ - /` refuses the push
//!   (#1003). The changed files come from the comparison of `before` and
//!   `after` (the tree at `after` for a new branch), never from the payload;
//!   a comparison GitLab cut (`compare_timeout`, `overflow`, no `diffs`) is
//!   refused, not guessed. Every file is read AT the pushed commit and saved
//!   as the pusher's version with `git_commit = after`, in canonical form,
//!   with the same checks as an import by the pusher's linked account. One
//!   refused file refuses the whole push: nothing is imported and the commit
//!   gets a comment (outbox). A file that is the latest version already adds
//!   nothing, so a repeated delivery is harmless.
//! * **Stale pushes:** `bi_pipelines.git_seen` is the newest commit processed
//!   for a pipeline (also when the file added no version). A file is stale
//!   when `git_seen` is another commit and `after` is its ancestor (merge
//!   base); GitLab answering `400`/`404` (an unknown old commit) is not
//!   stale. The merge base is asked BEFORE the transaction, against the
//!   `git_seen` it read; under the lock `git_seen` is read again and a change
//!   is a job error (`503`, it runs again), so no GitLab call is inside the
//!   transaction. Under the lock the stored `git_path` must be empty or the
//!   file's path, else the push is refused.
//! * **Propose:** a change of a Git-linked pipeline is a merge request
//!   ([`propose`]), opened through the outbox; the merge is a push to the
//!   default branch, which imports. The platform never merges.

use std::collections::{BTreeMap, BTreeSet};

use laravel::config::Section;
use laravel::db;
use laravel::http::StatusCode;
use laravel::queue::{Queueable, job};
use laravel::time::ToSpan as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use ulb_bundle_bi_platform::git::{self as rules, Confirmed, Proposal, Push};
use ulb_bundle_gitlab_sync::api::{self, Failure};
use ulb_bundle_gitlab_sync::delivery::{EVENT_HEADER, TOKEN_HEADER, token_matches};
use ulb_bundle_gitlab_sync::items::worth_retrying;
use ulb_core::outbox::Outcome;

use super::pipelines::{self, Checked, GitLink};
use super::{BiPipeline, KEY};
use crate::bundles::gitlab_sync::settings::{connect, webhook_token};
use crate::bundles::gitlab_sync::transport::Http;
use crate::events::log::identities;
use crate::http::webhooks::{Inbound, Webhook, WebhookFuture};
use crate::models::User;
use crate::outbox::connections::{self, GITLAB, ScheduledFlow};
use crate::outbox::{Connection, Delivery, HandlerFuture, OutboxHandler};

/// Outbox kind: comment on the commit of a refused push.
pub const COMMENT: &str = "gitlab.bi-pipelines.comment";

/// Outbox kind: open the merge request of a proposal.
pub const MERGE_REQUEST: &str = "gitlab.bi-pipelines.merge-request";

/// Most proposals one account makes in an hour.
pub const PER_HOUR: i64 = 20;

/// The job's name.
const JOB: &str = "bi_platform.git_import";

/// How many days back the job looks for a push's event in GitLab.
const EVENTS_BACK_DAYS: i64 = 3;

/// How long a failed import runs again (held connection, GitLab away): it
/// must end at least a day before [`EVENTS_BACK_DAYS`], or a late run would
/// find no event and drop the push.
const RETRY_FOR_HOURS: i64 = 24;

// Checked when building: retries end at least a day (GitLab's whole-day
// `after`) before the window of push events the job asks for.
const _: () = assert!(RETRY_FOR_HOURS > 0 && RETRY_FOR_HOURS + 24 <= EVENTS_BACK_DAYS * 24);

/// The setting of the one repository.
#[derive(Debug, Clone, Section)]
pub struct Repository {
    /// Full path of the project that holds `pipelines/`, such as
    /// `bi/pipelines`; none: Git sync is off.
    #[env("BI_PIPELINES_GITLAB_PROJECT")]
    pub project: Option<String>,
}

/// The configured project, if Git sync is on.
#[must_use]
pub fn configured() -> Option<String> {
    let project = laravel::config().section::<Repository>().project.clone()?;
    let project = project.trim();
    (!project.is_empty()).then(|| project.to_owned())
}

inventory::submit! {
    Webhook { bundle: KEY, path: "/webhooks/bi-pipelines", handle: pipelines_webhook, connection: GITLAB }
}

fn pipelines_webhook(inbound: Inbound) -> WebhookFuture {
    Box::pin(async move {
        // Without a configured token, or with another, the endpoint does
        // not exist for the caller.
        let Some(expected) = webhook_token() else {
            return Ok(StatusCode::NOT_FOUND);
        };
        if !token_matches(&expected, inbound.header(TOKEN_HEADER).unwrap_or_default()) {
            tracing::warn!("pipelines webhook with a wrong token");
            return Ok(StatusCode::NOT_FOUND);
        }
        let event = inbound.header(EVENT_HEADER).unwrap_or_default();
        if let (Some(project), Some(push)) = (configured(), rules::read_push(event, &inbound.body))
            && rules::imports(&push, &project)
        {
            ImportPush { push }.dispatch().await?;
        }
        Ok(StatusCode::NO_CONTENT)
    })
}

/// The import a push asked for.
#[derive(Debug, Queueable)]
pub struct ImportPush {
    pub push: Push,
}

inventory::submit! { ScheduledFlow { job: JOB, connection: GITLAB } }

// One line: `every_job_declares_its_flow_and_external_ones_ask_first` scans for it.
#[rustfmt::skip]
#[job(name = "bi_platform.git_import", timeout = 4.minutes(), retry_for = RETRY_FOR_HOURS.hours(), backoff = [1.minutes(), 5.minutes(), 15.minutes(), 30.minutes()])]
impl ImportPush {
    async fn handle(self) -> laravel::Result<()> {
        // Held after the webhook queued it: the job fails and runs again
        // (for [`RETRY_FOR_HOURS`]) instead of dropping the push, since no
        // later poll would bring it.
        if !connections::admit("bi_platform.git_import").await {
            return Err(laravel::abort_with(
                503,
                "the connection `gitlab` is not cleared for the pipelines' class; the push waits",
            ));
        }
        let Some(project) = configured().filter(|project| rules::imports(&self.push, project)) else {
            return Ok(());
        };
        let Ok((_, http)) = connect() else {
            tracing::warn!("a push of the pipelines repository came, GitLab is not configured");
            return Ok(());
        };
        import_push(&http, &project, &self.push).await
    }
}

/// The active account linked to GitLab user `user_id` (the immutable id,
/// not the name).
async fn account_of(user_id: u64) -> laravel::Result<Option<u64>> {
    let wanted = BTreeSet::from([(rules::LINK_SOURCE.to_owned(), user_id.to_string())]);
    let Some(id) = identities::linked(&wanted).await?.into_values().next() else {
        return Ok(None);
    };
    Ok(User::find(id)
        .await?
        .filter(|user| user.disabled_at.is_none())
        .map(|user| user.id))
}

/// Whether the pushed commit is the head of the default branch or an
/// ancestor of it: `false` when the push is from another branch, a fork or
/// unknown to GitLab (a forged `after`) and is ignored.
async fn is_on_branch(http: &Http, project: &str, push: &Push) -> laravel::Result<bool> {
    let unavailable = |failure: Failure| laravel::abort_with(502, format!("GitLab: {failure}"));
    let branch: Value = match api::fetch(http, &rules::branch(project, &push.default_branch)).await {
        Ok(branch) => branch,
        Err(Failure::NotFound(_)) => return Ok(false),
        Err(failure) => return Err(unavailable(failure)),
    };
    let Some(head) = rules::head_of(&branch) else {
        return Ok(false);
    };
    match api::fetch::<Value>(http, &rules::merge_base(project, &push.after, head)).await {
        Ok(base) => Ok(rules::is_ancestor(&base, &push.after)),
        Err(Failure::NotFound(_) | Failure::Status(400)) => Ok(false),
        Err(failure) => Err(unavailable(failure)),
    }
}

/// A failed read of GitLab: the job runs again when it may help, else the
/// text of the problem.
fn failed(failure: &Failure, what: &str) -> laravel::Result<String> {
    if worth_retrying(failure) {
        Err(laravel::abort_with(502, format!("GitLab: {failure}")))
    } else {
        Ok(format!("{what} konnte nicht gelesen werden: {failure}"))
    }
}

/// The pipeline files of the push, computed on the server: the comparison
/// of `before` and `after` (a first push of a branch: the tree at the pushed
/// commit, none without a `pipelines/` directory). A failure that may pass
/// is a job error; any other, and a comparison GitLab cut, is the problem text.
async fn changed_files(http: &Http, project: &str, push: &Confirmed) -> laravel::Result<Result<Vec<String>, String>> {
    let push = push.push();
    if push.before.bytes().all(|byte| byte == b'0') {
        return match api::fetch_all::<Value>(http, &rules::tree(project, &push.after)).await {
            Ok(items) => Ok(plain(rules::odd_in_tree(&items), rules::paths_in_tree(&items))),
            Err(Failure::NotFound(_)) => Ok(Ok(Vec::new())),
            Err(failure) => failed(&failure, "die Dateiliste des Commits").map(Err),
        };
    }
    match api::fetch::<Value>(http, &rules::compare(project, &push.before, &push.after)).await {
        Ok(body) if rules::compare_is_complete(&body) => {
            Ok(plain(rules::odd_in_compare(&body), rules::changed_in_compare(&body)))
        }
        Ok(_) => Ok(Err(
            "zu viele Änderungen in einem Push; bitte in kleineren Pushes".to_owned()
        )),
        Err(failure) => failed(&failure, "der Vergleich der Commits").map(Err),
    }
}

/// The pipeline files, or the problem when a file below `pipelines/` has a
/// name outside the plain character set (#1003).
fn plain(odd: Vec<String>, paths: Vec<String>) -> Result<Vec<String>, String> {
    if odd.is_empty() {
        Ok(paths)
    } else {
        Err(format!(
            "Dateinamen erlaubt nur A-Z a-z 0-9 . _ - /: {}",
            odd.join(", ")
        ))
    }
}

/// GitLab's push event of the push of the webhook ([`rules::confirm`]): a
/// push the payload merely claims proves nothing. A failure that may pass
/// is a job error; any other failure and no matching event ignore the push.
///
/// The events are asked for from three days before the job's clock: GitLab's
/// `after` is exclusive by whole day, so a push made near midnight, or a job
/// that runs again a day later, must still find its event. The wider window is
/// safe, as the exact author, ref and commit match decides, not the day.
async fn confirmed(http: &Http, project: &str, push: &Push) -> laravel::Result<Option<Confirmed>> {
    let day = laravel::now()
        .checked_sub(EVENTS_BACK_DAYS.days())
        .map_err(|error| laravel::abort_with(500, error.to_string()))?
        .strftime("%Y-%m-%d")
        .to_string();
    match api::fetch_all::<Value>(http, &rules::push_events(project, &day)).await {
        Ok(events) => Ok(rules::confirm(&events, push)),
        Err(failure) if worth_retrying(&failure) => Err(laravel::abort_with(502, format!("GitLab: {failure}"))),
        Err(failure) => {
            tracing::warn!(project, %failure, "the push events are not readable, push ignored");
            Ok(None)
        }
    }
}

/// The file at `commit`; `None` when GitLab has none there.
async fn read_file(http: &Http, project: &str, commit: &str, path: &str) -> Result<Option<String>, String> {
    match api::fetch::<Value>(http, &rules::file(project, path, commit)).await {
        Ok(body) => rules::content_of(&body)
            .map(Some)
            .map_err(|problem| format!("keine Pipeline-Datei: {problem}")),
        Err(Failure::NotFound(_)) => Ok(None),
        Err(failure) => Err(format!("GitLab liefert die Datei nicht: {failure}")),
    }
}

/// One file of a push that passed the import's checks.
struct Found {
    path: String,
    checked: Checked,
}

/// What a refusal of the checks says about one file.
fn problem_of(error: &laravel::Error) -> String {
    let text = error.to_string();
    let hidden = [StatusCode::NOT_FOUND, StatusCode::FORBIDDEN].contains(&error.status());
    if hidden || text.trim().is_empty() {
        // One text for a hidden pipeline and a missing clearance.
        "das verknüpfte Konto darf diese Pipeline nicht speichern".to_owned()
    } else {
        text
    }
}

/// Reads and checks every file as `user`; the files that pass and the
/// problems of those that do not.
async fn read_all(
    http: &Http,
    project: &str,
    commit: &str,
    user: u64,
    paths: &[String],
) -> laravel::Result<(Vec<Found>, Vec<String>)> {
    let (mut found, mut problems) = (Vec::new(), Vec::new());
    for path in paths {
        let text = match read_file(http, project, commit, path).await {
            Ok(Some(text)) => text,
            Ok(None) => continue,
            Err(problem) => {
                problems.push(format!("{path}: {problem}"));
                continue;
            }
        };
        match pipelines::check(user, &text).await {
            Ok(checked) => found.push(Found {
                path: path.clone(),
                checked,
            }),
            Err(error) if error.status().is_server_error() => return Err(error),
            Err(error) => problems.push(format!("{path}: {}", problem_of(&error))),
        }
    }
    Ok((found, problems))
}

/// What no file may do together: share a key, or write a pipeline that is
/// linked to another path.
fn conflicts(found: &[Found]) -> Vec<String> {
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    let mut problems = Vec::new();
    for file in found {
        let key = file.checked.spec.key.as_str();
        if let Some(first) = seen.get(key) {
            problems.push(format!("{}: der Schlüssel `{key}` steht schon in {first}", file.path));
        } else {
            seen.insert(key, &file.path);
        }
        if let Some(linked) = file.checked.git_path.as_deref().filter(|linked| *linked != file.path) {
            problems.push(format!(
                "{}: die Pipeline `{key}` ist mit {linked} verknüpft, nicht mit dieser Datei",
                file.path
            ));
        }
    }
    problems
}

/// Files whose path is linked to another pipeline than the file's key:
/// the key of a linked file may not change.
async fn relinked(found: &[Found]) -> laravel::Result<Vec<String>> {
    let mut problems = Vec::new();
    for file in found {
        let linked = BiPipeline::first_where(BiPipeline::git_path.eq(file.path.as_str())).await?;
        if let Some(linked) = linked.filter(|linked| linked.key != file.checked.spec.key) {
            problems.push(format!(
                "{}: die Datei ist mit der Pipeline `{}` verknüpft, der Schlüssel darf nicht geändert werden \
                 (Umbenennen: neue Datei anlegen und die alte stehen lassen)",
                file.path, linked.key
            ));
        }
    }
    Ok(problems)
}

/// The first 16 hex digits of the SHA-256 of `text`.
fn short_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Imports nothing: logs the problems and records the comment on the commit.
async fn refuse(project: &str, push: &Confirmed, problems: &[String]) -> laravel::Result<()> {
    let push = push.push();
    let note = rules::refusal_note(&push.username, problems);
    tracing::warn!(project, commit = %push.after, problems = problems.len(), "push of pipelines refused");
    let key = format!("{COMMENT}:{}:{}", push.after, short_hash(&note));
    let payload = json!({ "project": project, "sha": push.after, "note": note });
    db::transaction(async |_| {
        crate::outbox::record(COMMENT, &key, &payload).await?;
        Ok::<_, laravel::Error>(())
    })
    .await
}

/// Imports the changed files of `push`, all or none, read at the pushed
/// commit. A push whose commit is not on the default branch (the head or
/// an ancestor) imports nothing, silently.
///
/// # Errors
///
/// A database error, or GitLab is not reachable (the job runs again).
pub async fn import_push(http: &Http, project: &str, push: &Push) -> laravel::Result<()> {
    let Some(push) = on_default_branch(http, project, push).await? else {
        tracing::warn!(project, commit = %push.after, "push of pipelines is not to GitLab's default branch, ignored");
        return Ok(());
    };
    if !is_on_branch(http, project, &push).await? {
        tracing::warn!(project, commit = %push.after, "push of pipelines is not on the default branch, ignored");
        return Ok(());
    }
    let Some(push) = confirmed(http, project, &push).await? else {
        tracing::warn!(project, commit = %push.after, "push of pipelines has no push event in GitLab, ignored");
        return Ok(());
    };
    let paths = match changed_files(http, project, &push).await? {
        Ok(paths) => paths,
        Err(problem) => return refuse(project, &push, &[problem]).await,
    };
    if paths.is_empty() {
        return Ok(());
    }
    let facts = push.push();
    let Some(user) = account_of(facts.user_id).await? else {
        let problem = format!(
            "kein aktives Konto der Plattform ist mit dem GitLab-Konto {} verknüpft",
            facts.username
        );
        return refuse(project, &push, &[problem]).await;
    };
    let (found, mut problems) = read_all(http, project, &facts.after, user, &paths).await?;
    problems.extend(conflicts(&found));
    problems.extend(relinked(&found).await?);
    if !problems.is_empty() {
        return refuse(project, &push, &problems).await;
    }
    match store(http, project, user, &facts.after, &found).await {
        Err(error) if error.status().is_client_error() => refuse(project, &push, &[error.to_string()]).await,
        other => other,
    }
}

/// The push with the default branch GitLab names for `project`
/// ([`rules::on_default_branch`]), `None` when it is not a push to it (#913).
/// GitLab not knowing the project ignores the push; a failure that may pass
/// is a job error.
async fn on_default_branch(http: &Http, project: &str, push: &Push) -> laravel::Result<Option<Push>> {
    match api::fetch::<Value>(http, &rules::project(project)).await {
        Ok(body) => Ok(rules::on_default_branch(push, project, &body)),
        Err(failure) if worth_retrying(&failure) => Err(laravel::abort_with(502, format!("GitLab: {failure}"))),
        Err(failure) => {
            tracing::warn!(project, %failure, "the project is not readable, push ignored");
            Ok(None)
        }
    }
}

/// Whether `error` (a `409` of a save) is a limit of the warehouse, which
/// refuses the push, and not a save at the same moment, which runs again.
///
/// # Errors
///
/// A database error.
pub async fn at_limit(key: &str) -> laravel::Result<bool> {
    let versions: Option<i64> = db::query!(
        "SELECT count(*) FROM bi_pipeline_versions v JOIN bi_pipelines p ON p.id = v.pipeline_id WHERE p.key = {key}"
    )
    .scalar()
    .await?;
    if usize::try_from(versions.unwrap_or_default()).unwrap_or(usize::MAX) >= ulb_bundle_bi_platform::MAX_VERSIONS {
        return Ok(true);
    }
    // A new pipeline is the only save that adds to the pipeline count.
    let pipelines: Option<i64> = db::query!(
        "SELECT CASE WHEN EXISTS (SELECT 1 FROM bi_pipelines WHERE key = {key}) THEN 0 ELSE count(*) END
         FROM bi_pipelines"
    )
    .scalar()
    .await?;
    Ok(usize::try_from(pipelines.unwrap_or_default()).unwrap_or(usize::MAX) >= ulb_bundle_bi_platform::MAX_PIPELINES)
}

/// Saves one file; a `409` of the limits names the file (a refusal, `4xx`),
/// a `409` of a save at the same moment is a job error (`503`, it runs again).
async fn save_file(user: u64, commit: &str, file: &Found) -> laravel::Result<()> {
    let Checked { spec, sources, .. } = &file.checked;
    if pipelines::is_current(spec, &file.path).await? {
        return Ok(());
    }
    let link = GitLink {
        path: &file.path,
        commit,
    };
    match pipelines::save_linked(user, spec, sources, Some(link)).await {
        Ok(_) => Ok(()),
        Err(error) if error.status() == StatusCode::CONFLICT && !at_limit(&spec.key).await? => Err(
            laravel::abort_with(503, format!("{}: saved at the same moment, to run again", file.path)),
        ),
        Err(error) if error.status().is_client_error() => {
            Err(laravel::abort_with(error.status(), format!("{}: {error}", file.path)))
        }
        Err(error) => Err(error),
    }
}

/// The newest Git commit processed for pipeline `key` (`git_seen`).
async fn git_seen(key: &str) -> laravel::Result<Option<String>> {
    let seen: Option<Option<String>> = db::query!("SELECT git_seen FROM bi_pipelines WHERE key = {key}")
        .scalar()
        .await?;
    Ok(seen.flatten())
}

/// The `git_path` of pipeline `key`, if it exists and is linked.
async fn git_path(key: &str) -> laravel::Result<Option<String>> {
    let path: Option<Option<String>> = db::query!("SELECT git_path FROM bi_pipelines WHERE key = {key}")
        .scalar()
        .await?;
    Ok(path.flatten())
}

/// What the stale check found out about one file.
enum Seen {
    /// The file is processed; `git_seen` was this when it was looked at.
    Fresh(Option<String>),
    /// The platform holds newer Git content: nothing is saved or seen.
    Stale,
    /// GitLab could not tell, the file is skipped.
    Skipped,
}

/// Whether `commit` is an ancestor of the newest commit seen `seen`: the
/// merge base of both is `commit`. GitLab not knowing `seen` (`400`, `404`,
/// after a force push and garbage collection) is not stale, `commit` was
/// just verified on the branch. A failure that may pass is a job error, any
/// other skips the file. No transaction is open here.
async fn is_stale(http: &Http, project: &str, commit: &str, key: &str) -> laravel::Result<Seen> {
    let seen = git_seen(key).await?;
    let Some(latest) = seen.as_deref().filter(|latest| *latest != commit) else {
        return Ok(Seen::Fresh(seen));
    };
    match api::fetch::<Value>(http, &rules::merge_base(project, commit, latest)).await {
        Ok(base) if rules::is_ancestor(&base, commit) => Ok(Seen::Stale),
        Ok(_) | Err(Failure::NotFound(_) | Failure::Status(400)) => Ok(Seen::Fresh(seen)),
        Err(failure) if worth_retrying(&failure) => Err(laravel::abort_with(502, format!("GitLab: {failure}"))),
        Err(failure) => {
            tracing::warn!(project, commit, key, %failure, "stale check failed, file skipped");
            Ok(Seen::Skipped)
        }
    }
}

/// The files to process with the `git_seen` each was checked against.
async fn fresh_files<'a>(
    http: &Http,
    project: &str,
    commit: &str,
    found: &'a [Found],
) -> laravel::Result<Vec<(&'a Found, Option<String>)>> {
    let mut fresh = Vec::new();
    for file in found {
        match is_stale(http, project, commit, &file.checked.spec.key).await? {
            Seen::Fresh(seen) => fresh.push((file, seen)),
            Seen::Stale | Seen::Skipped => {}
        }
    }
    Ok(fresh)
}

/// Under the lock: `git_seen` is what the stale check read and the path is
/// not linked elsewhere, then the file is saved and seen.
async fn process(user: u64, commit: &str, file: &Found, checked_against: Option<&str>) -> laravel::Result<()> {
    let key = file.checked.spec.key.as_str();
    let seen = git_seen(key).await?;
    if seen.as_deref() == Some(commit) && checked_against != Some(commit) {
        // The same push ran at the same moment and finished first.
        return Ok(());
    }
    if seen.as_deref() != checked_against {
        return Err(laravel::abort_with(
            503,
            format!("{}: processed at the same moment, to run again", file.path),
        ));
    }
    if git_path(key).await?.is_some_and(|linked| linked != file.path) {
        return Err(laravel::abort_with(
            409,
            format!(
                "{}: die Pipeline `{key}` ist inzwischen mit einer anderen Datei verknüpft",
                file.path
            ),
        ));
    }
    save_file(user, commit, file).await?;
    db::query!("UPDATE bi_pipelines SET git_seen = {commit} WHERE key = {key}")
        .statement()
        .await?;
    Ok(())
}

/// Saves the files that are not stale and not the latest version already,
/// in one transaction. The stale checks (GitLab) come first, outside the
/// transaction; then every pipeline's lock is taken (in the order of
/// [`rules::lock_ids`], so two jobs cannot deadlock) and each file is looked
/// at; a refusal (4xx) names the file and rolls everything back.
async fn store(http: &Http, project: &str, user: u64, commit: &str, found: &[Found]) -> laravel::Result<()> {
    let fresh = fresh_files(http, project, commit, found).await?;
    let locks = rules::lock_ids(fresh.iter().map(|(file, _)| file.checked.spec.key.as_str()));
    db::transaction(async |tx| {
        let class = rules::LOCK_CLASS;
        for lock in locks {
            db::query!(tx, "SELECT pg_advisory_xact_lock({class}, {lock})")
                .statement()
                .await?;
        }
        for (file, seen) in &fresh {
            process(user, commit, file, seen.as_deref()).await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await
}

// --- The comment on a refused push ----------------------------------------

inventory::submit! { OutboxHandler {
    kind: COMMENT,
    run: deliver_comment,
    connection: Connection::External { kind: "gitlab", carries: ulb_core::InformationClass::V2 },
} }

#[derive(Debug, Deserialize)]
struct CommentPayload {
    project: String,
    sha: String,
    note: String,
}

/// The transport, or a retry: GitLab may be configured later.
fn gitlab() -> Result<Http, Outcome> {
    connect()
        .map(|(_, http)| http)
        .map_err(|_| Outcome::Retry("GitLab is not configured".to_owned()))
}

/// What the outbox does with GitLab's failure.
fn outcome_of(failure: &Failure) -> Outcome {
    if worth_retrying(failure) {
        Outcome::Retry(failure.to_string())
    } else {
        Outcome::Reject(failure.to_string())
    }
}

fn deliver_comment(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        let Ok(payload) = serde_json::from_value::<CommentPayload>(delivery.payload) else {
            return Outcome::Reject("payload is no comment on a push".to_owned());
        };
        let http = match gitlab() {
            Ok(http) => http,
            Err(outcome) => return outcome,
        };
        match api::fetch::<Value>(&http, &rules::comment(&payload.project, &payload.sha, &payload.note)).await {
            Ok(_) => Outcome::Delivered,
            Err(failure) => outcome_of(&failure),
        }
    })
}

// --- The proposal ----------------------------------------------------------

/// Where a proposal goes.
const PROPOSALS: Connection = Connection::External {
    kind: "gitlab",
    carries: ulb_core::InformationClass::V2,
};

inventory::submit! { OutboxHandler {
    kind: MERGE_REQUEST,
    run: deliver_proposal,
    connection: PROPOSALS,
} }

// The source services of the file a proposal carries (#914): the file
// names them and what is read from them, so it leaves only while the data
// class of each fits GitLab's clearance.
inventory::submit! { crate::outbox::connections::carried::CarriedServices {
    kind: MERGE_REQUEST,
    services: |payload| Box::pin(async move {
        let proposal: Proposal =
            serde_json::from_value(payload).map_err(|error| laravel::abort_with(422, error.to_string()))?;
        let spec = ulb_bundle_bi_platform::pipeline::parse(&proposal.file)
            .map_err(|_| laravel::abort_with(422, "the proposal's file is no pipeline"))?;
        Ok(ulb_bundle_bi_platform::pipeline_sources(&spec))
    }),
    asked_by_handler: false,
} }

fn deliver_proposal(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        let Ok(proposal) = serde_json::from_value::<Proposal>(delivery.payload) else {
            return Outcome::Reject("payload is no pipeline proposal".to_owned());
        };
        let http = match gitlab() {
            Ok(http) => http,
            Err(outcome) => return outcome,
        };
        match rules::ensure(&http, &proposal).await {
            Ok(_) => Outcome::Delivered,
            Err(failure) => outcome_of(&failure),
        }
    })
}

/// The answer of a proposal: the branch the merge request comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Proposed {
    pub key: String,
    pub branch: String,
    /// Always `pending`: the outbox opens the merge request.
    pub state: &'static str,
}

/// 16 hex digits from the system's random source.
fn random_id() -> laravel::Result<String> {
    let bytes = ulb_core::secrets::random32().map_err(|error| laravel::abort_with(500, error.to_string()))?;
    Ok(bytes.iter().take(8).map(|byte| format!("{byte:02x}")).collect())
}

/// The path of the file of pipeline `key`: where it is linked, or the
/// directory's top for a new one.
async fn path_of(key: &str) -> laravel::Result<String> {
    let linked = BiPipeline::first_where(BiPipeline::key.eq(key)).await?;
    Ok(linked
        .and_then(|pipeline| pipeline.git_path)
        .unwrap_or_else(|| format!("{}{key}.py", rules::DIRECTORY)))
}

/// Who asked, as the merge request names them: the name only, like the
/// catalog's merge requests (no e-mail address leaves the platform).
async fn author_of(user_id: u64) -> laravel::Result<String> {
    Ok(User::find(user_id)
        .await?
        .map_or_else(|| format!("Konto {user_id}"), |user| user.name))
}

/// Dedupe keys of an account's proposals start with this.
fn key_prefix(user_id: u64) -> String {
    format!("{MERGE_REQUEST}:{user_id}:")
}

async fn within_limit(user_id: u64) -> laravel::Result<bool> {
    let now = laravel::now().timestamp();
    let pattern = format!("{}%", key_prefix(user_id));
    let recent: Option<i64> = db::query!(
        "SELECT count(*) FROM outbox_entries WHERE kind = {MERGE_REQUEST} AND dedupe_key LIKE {pattern}
             AND created_at > {now} - interval '1 hour'"
    )
    .scalar()
    .await?;
    Ok(recent.unwrap_or_default() < PER_HOUR)
}

/// Proposes `text` as the new file of pipeline `key`: checked like an
/// import (`403` without [`AUTHOR`] first, `404` for a hidden pipeline,
/// `422` for the file's problems), the file's key must be `key`; recorded
/// with its outbox entry in one transaction. The merge request opens when
/// the outbox delivers.
///
/// # Errors
///
/// `403`, `404`, `422`; `409` when Git sync is not configured; `429` over
/// [`PER_HOUR`]; a database error.
pub async fn propose(user_id: u64, key: &str, text: &str) -> laravel::Result<Proposed> {
    let checked = pipelines::check(user_id, text).await?;
    if checked.spec.key != key {
        return Err(laravel::abort_with(
            422,
            format!("the file is the pipeline `{}`, not `{key}`", checked.spec.key),
        ));
    }
    let Some(project) = configured() else {
        return Err(laravel::abort_with(
            409,
            "Git sync is not configured (BI_PIPELINES_GITLAB_PROJECT)",
        ));
    };
    // The author learns at once why the proposal would wait; the outbox
    // asks again at every delivery.
    if let Some(reason) = crate::outbox::connections::carried::held_by_class(PROPOSALS, &checked.sources).await {
        return Err(laravel::abort_with(409, reason));
    }
    if !within_limit(user_id).await? {
        return Err(laravel::abort_with(
            429,
            format!("at most {PER_HOUR} pipeline proposals per hour"),
        ));
    }
    let proposal = Proposal {
        id: random_id()?,
        project,
        path: path_of(key).await?,
        key: key.to_owned(),
        file: ulb_bundle_bi_platform::pipeline::write(&checked.spec),
        author: author_of(user_id).await?,
    };
    let branch = rules::branch_name(&proposal);
    let dedupe = format!("{}{}", key_prefix(user_id), proposal.id);
    let payload = serde_json::to_value(&proposal).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    db::transaction(async |_| {
        crate::outbox::record(MERGE_REQUEST, &dedupe, &payload).await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    Ok(Proposed {
        key: key.to_owned(),
        branch,
        state: "pending",
    })
}
