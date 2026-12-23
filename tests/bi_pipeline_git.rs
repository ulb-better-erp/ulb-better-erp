//! Bundle `bi-platform`, slice #424 (PIPE-13): pipelines in a GitLab
//! repository. A push to the default branch imports the changed files of
//! `pipelines/` as versions of the pusher's linked account, in canonical
//! form; a push that cannot be imported whole imports nothing and GitLab
//! gets a comment on the commit. Saving a Git-linked pipeline opens a merge
//! request through the outbox instead of a version. GitLab is a fake of the
//! test's own serving `crates/bundles/bi-platform/recorded/git_sync.json`;
//! the queue runs synchronously, so the webhook's job has run when its
//! answer arrives.

use std::sync::{Arc, Mutex};

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};
use ulb_bundle_bi_platform::git::LINK_SOURCE;
use ulb_core::events::GITLAB;
use ulb_core::zone::data_access::READ_V2;

mod doors;
mod fake_gitlab;

use fake_gitlab::FakeGitLab;

const VIEW: &str = app::bundles::bi_platform::pipelines::VIEW;
const AUTHOR: &str = app::bundles::bi_platform::pipelines::AUTHOR;

const CASSETTE: &str = "crates/bundles/bi-platform/recorded/git_sync.json";
const PROJECT: &str = "bi/pipelines";
const API: &str = "/api/v4/projects/bi%2Fpipelines";
const HOOK: &str = "/webhooks/bi-pipelines";

const PROPOSE: &str = "bi_platform.pipelines.propose";
const IMPORT: &str = "bi_platform.pipelines.import";
const RESTORE: &str = "bi_platform.pipelines.restore";
const EXPORT: &str = "bi_platform.pipelines.export";
const VERSIONS: &str = "bi_platform.pipelines.versions";

/// The pushes of the cassette: before, A1 (opac_tickets.py and the
/// non-canonical team/opac_loans.py), A2 (opac_tickets.py and budget.py
/// with a V2 source), A3 (opac_tickets.py also at copy/opac_tickets.py).
const BEFORE: &str = "0a14993621c79c41b0facc2961cb877d661615f3";
const A1: &str = "512ca493fb5531e888f566c7a91760e780b36b67";
const A2: &str = "68a01230473f74b29ba544714815b993e11dd197";
const A3: &str = "ae71e203673dcde4c631e2b0f4de2119cc62c354";
const ZEROS: &str = "0000000000000000000000000000000000000000";
/// A4 holds probe.py (key `hidden`, V1); A5 holds opac_tickets.py with the
/// key `opac_renamed`; FORK is a commit that is not on `main` (its merge
/// base with the head A1 is BEFORE).
const A4: &str = "9c2e4f6a8b0d1c3e5f7a9b1d3f5e7c9a1b3d5f70";
const A5: &str = "d4e6f8a0b2c4d6e8f0a2b4c6d8e0f2a4b6c8d0e2";
const FORK: &str = "f1e2d3c4b5a69788796a5b4c3d2e1f0a9b8c7d6e";
/// Review round 2: LATER is a later head of `main` (parent A1) whose
/// opac_tickets.py has another title; GitLab does not know LOST (merge base
/// 404) and cannot answer for ODD (merge base 400). Review round 3: the
/// merge base of LATER and A1 is A1, of A2 and LATER is A1 (A2 after a force
/// push of `main`).
const LATER: &str = "c3a5e7f9b1d3f5a7c9e1b3d5f7a9c1e3b5d7f9a1";
const LOST: &str = "e5f7a9c1b3d5e7f9a1c3b5d7e9f1a3c5b7d9e1f3";
const ODD: &str = "a7c9e1b3d5f7a9c1e3b5d7f9a1c3e5b7d9f1a3c5";
/// Review round 4: REVERT is a head of `main` after LATER whose
/// opac_tickets.py is A1's text again; the merge base of LATER and REVERT
/// is LATER, of REVERT and A1 is A1.
const REVERT: &str = "b2d4f6a8c0e2b4d6f8a0c2e4b6d8f0a2c4e6b8d0";

const TICKETS: &str = "pipelines/opac_tickets.py";
const LOANS: &str = "pipelines/team/opac_loans.py";
const BUDGET: &str = "pipelines/budget.py";
const COPY: &str = "pipelines/copy/opac_tickets.py";
const PROBE: &str = "pipelines/probe.py";
const GONE: &str = "pipelines/gone.py";

/// A GitLab account as a push names it: the immutable id and the name.
struct Pusher {
    id: u64,
    name: &'static str,
}

const JDOE: Pusher = Pusher { id: 41, name: "jdoe" };
const VREADER: Pusher = Pusher {
    id: 42,
    name: "vreader",
};
const GHOST: Pusher = Pusher { id: 43, name: "ghost" };

const OPAC: &str = "component:default/opac";
const BUDGET_SERVICE: &str = "component:default/budget";

// --- GitLab ------------------------------------------------------------------

/// The fakes this file started, so a test finds its own.
static RUNNING: Mutex<Vec<Arc<FakeGitLab>>> = Mutex::new(Vec::new());

/// The frozen clock of every test: three days before it is 2026-12-19.
const CLOCK: &str = "2026-12-22T12:00:00Z";

fn start(project: Option<&str>) -> Application {
    let fake = Arc::new(FakeGitLab::start_with(&["healthy", CASSETTE]));
    let mut builder = app::testing::configure()
        .with_env("GITLAB_URL", &fake.url)
        .with_env("GITLAB_TOKEN_FILE", &fake.token_file)
        .with_env("GITLAB_ROOT_GROUP", "ulb/it")
        .with_env("GITLAB_WEBHOOK_TOKEN_FILE", &fake.webhook_token_file);
    if let Some(project) = project {
        builder = builder.with_env("BI_PIPELINES_GITLAB_PROJECT", project);
    }
    RUNNING.lock().expect("running").push(fake);
    let app = builder.create();
    // The job asks for the push events from three days before its clock; the
    // clock is a fixed instant, so the cassette's `after=2026-12-19` matches
    // on every real day (#424 review 4, F2; review 5, B1).
    app.travel_to(utc(CLOCK));
    app
}

/// Git sync configured for `bi/pipelines`.
fn with_git() -> Application {
    start(Some(PROJECT))
}

/// GitLab configured, Git sync not.
fn without_git() -> Application {
    start(None)
}

fn gitlab() -> Arc<FakeGitLab> {
    let url = laravel::config()
        .section::<app::bundles::gitlab_sync::settings::GitLab>()
        .url
        .clone()
        .expect("GITLAB_URL");
    RUNNING
        .lock()
        .expect("running")
        .iter()
        .find(|fake| fake.url == url)
        .cloned()
        .expect("a fake started here")
}

/// The bodies GitLab received for `key`, such as `POST /api/v4/...`.
fn received(key: &str) -> Vec<Value> {
    gitlab()
        .seen()
        .into_iter()
        .filter(|seen| seen.key == key)
        .map(|seen| seen.body)
        .collect()
}

fn comments_on(sha: &str) -> Vec<String> {
    received(&format!("POST {API}/repository/commits/{sha}/comments"))
        .into_iter()
        .map(|body| body["note"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn base64_decode(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let values: Vec<u32> = text
        .bytes()
        .filter(|byte| *byte != b'=' && !byte.is_ascii_whitespace())
        .map(|byte| u32::try_from(ALPHABET.iter().position(|a| *a == byte).expect("base64")).expect("6 bits"))
        .collect();
    let mut out = Vec::new();
    for chunk in values.chunks(4) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0_u32, |n, (i, v)| n | (v << (18 - 6 * i)));
        for index in 0..chunk.len().saturating_sub(1) {
            out.push(u8::try_from((n >> (16 - 8 * index)) & 0xff).expect("byte"));
        }
    }
    out
}

/// The text of `path` at `reference` as the cassette records it.
fn recorded(path: &str, reference: &str) -> String {
    let cassette: Value = serde_json::from_str(&std::fs::read_to_string(CASSETTE).expect("cassette")).expect("json");
    let target = format!("{API}/repository/files/{}?ref={reference}", path.replace('/', "%2F"));
    let found = cassette["interactions"]
        .as_array()
        .expect("interactions")
        .iter()
        .find(|interaction| interaction["target"] == target.as_str())
        .unwrap_or_else(|| panic!("no recorded {target}"));
    String::from_utf8(base64_decode(found["body"]["content"].as_str().expect("content"))).expect("UTF-8")
}

/// The head of `main` is `sha` from now on (the cassette's is A1).
fn head_at(sha: &str) {
    let branch = json!({ "name": "main", "default": true, "protected": true, "commit": { "id": sha } });
    gitlab().answer(&format!("GET {API}/repository/branches/main"), 200, branch);
}

/// Whether GitLab was asked for anything at all about commit `sha`'s files.
fn read_at(sha: &str) -> bool {
    gitlab()
        .seen()
        .iter()
        .any(|seen| seen.key.starts_with(&format!("GET {API}/repository/files/")) && seen.key.ends_with(sha))
}

fn canonical(text: &str) -> String {
    let spec = ulb_bundle_bi_platform::pipeline::parse(text).expect("parses");
    ulb_bundle_bi_platform::pipeline::write(&spec)
}

// --- Push hooks --------------------------------------------------------------

/// A push to `main` of `bi/pipelines` by `pusher`, one commit adding `files`.
fn push(after: &str, pusher: &Pusher, files: &[&str]) -> Value {
    json!({
        "object_kind": "push",
        "event_name": "push",
        "before": BEFORE,
        "after": after,
        "ref": "refs/heads/main",
        "ref_protected": true,
        "checkout_sha": after,
        "user_id": pusher.id,
        "user_name": "Jane Doe",
        "user_username": pusher.name,
        "user_email": "",
        "user_avatar": "https://git.example.test/uploads/-/system/user/avatar/41/avatar.png",
        "project_id": 201,
        "project": {
            "id": 201, "name": "pipelines", "namespace": "bi", "path_with_namespace": PROJECT,
            "default_branch": "main", "visibility_level": 10,
            "web_url": "https://git.example.test/bi/pipelines",
            "git_http_url": "https://git.example.test/bi/pipelines.git",
            "git_ssh_url": "git@git.example.test:bi/pipelines.git",
        },
        "commits": [{
            "id": after,
            "message": "Pipelines geändert\n",
            "title": "Pipelines geändert",
            "timestamp": "2026-12-20T09:00:00+01:00",
            "url": format!("https://git.example.test/bi/pipelines/-/commit/{after}"),
            "author": { "name": "Jane Doe", "email": "jdoe@example.test" },
            "added": files,
            "modified": ["README.md"],
            "removed": [],
        }],
        "total_commits_count": 1,
        "push_options": {},
        "repository": {
            "name": "pipelines",
            "url": "git@git.example.test:bi/pipelines.git",
            "homepage": "https://git.example.test/bi/pipelines",
            "visibility_level": 10,
        },
    })
}

async fn post_push(app: &Application, token: Option<&str>, body: &Value) -> u16 {
    let mut request = app.post(HOOK).header("x-gitlab-event", "Push Hook");
    if let Some(token) = token {
        request = request.header("x-gitlab-token", token);
    }
    request.json(body.clone()).await.status().as_u16()
}

/// Announces `body` to GitLab ([`announce`]) and posts it with the right
/// token; the webhook answers 204.
async fn pushed(app: &Application, body: &Value) {
    assert_eq!(delivered(app, body).await, 204);
}

/// Posts `body` with the right token and nothing announced; the webhook's answer.
async fn sent(app: &Application, body: &Value) -> u16 {
    let token = gitlab().webhook_token.clone();
    post_push(app, Some(&token), body).await
}

/// Announces `body` to GitLab ([`announce`]) and posts it with the right
/// token; the webhook's answer.
async fn delivered(app: &Application, body: &Value) -> u16 {
    announce(body);
    sent(app, body).await
}

// --- What GitLab knows of a push (#424 review 4, F2) --------------------------

/// The push events of the tests, by the fake's URL.
static EVENTS: Mutex<Vec<(String, Value)>> = Mutex::new(Vec::new());

/// The day the job asks for the push events after: three days before its
/// clock, in UTC. GitLab's `after` is exclusive by whole day, so a push just
/// before midnight or a job run again later still finds its event (#424
/// review 5, B1).
fn events_since() -> String {
    use laravel::time::ToSpan as _;
    laravel::now()
        .checked_sub(3.days())
        .expect("three days earlier")
        .strftime("%Y-%m-%d")
        .to_string()
}

/// The request of the project's push events after `day`, first page.
fn events_after(day: &str) -> String {
    format!("GET {API}/events?action=pushed&after={day}&per_page=100&page=1")
}

/// The request of the project's push events the job makes, first page.
fn events_key() -> String {
    events_after(&events_since())
}

/// The push event GitLab lists for the push of `body`.
fn event_of(body: &Value) -> Value {
    let before = body["before"].as_str().expect("before");
    let commit_from = if before == ZEROS { Value::Null } else { json!(before) };
    let branch = body["ref"].as_str().expect("ref").trim_start_matches("refs/heads/");
    json!({
        "id": 5200, "project_id": 201, "action_name": "pushed to", "target_type": null,
        "author_id": body["user_id"], "author_username": body["user_username"],
        "created_at": "2026-12-20T08:00:05.000Z",
        "push_data": {
            "commit_count": 1, "action": "pushed", "ref_type": "branch", "commit_from": commit_from,
            "commit_to": body["after"], "ref": branch, "commit_title": "Pipelines geändert", "ref_count": null,
        },
    })
}

/// GitLab lists the push event of `body` among the test's earlier ones.
fn verified(body: &Value) {
    let fake = gitlab();
    let mut events = EVENTS.lock().expect("events");
    events.push((fake.url.clone(), event_of(body)));
    let listed: Vec<Value> = events
        .iter()
        .filter(|(url, _)| *url == fake.url)
        .map(|(_, event)| event.clone())
        .collect();
    fake.answer(&events_key(), 200, Value::Array(listed));
}

/// The paths the commits of `body` add or change.
fn paths_of(body: &Value) -> Vec<Value> {
    let commits = body["commits"].as_array().map_or(&[][..], Vec::as_slice);
    commits
        .iter()
        .flat_map(|commit| ["added", "modified"].map(|list| commit[list].clone()))
        .filter_map(|list| list.as_array().cloned())
        .flatten()
        .collect()
}

/// GitLab verifies the push of `body` and its comparison (its tree, for a
/// new branch) holds exactly the paths its commits name.
fn announce(body: &Value) {
    verified(body);
    let (before, after) = (
        body["before"].as_str().expect("before"),
        body["after"].as_str().expect("after"),
    );
    let paths = paths_of(body);
    if before == ZEROS {
        let items: Vec<Value> = paths
            .iter()
            .map(|path| json!({ "type": "blob", "path": path }))
            .collect();
        gitlab().answer(&tree_at(after), 200, Value::Array(items));
    } else {
        let diffs: Vec<Value> = paths
            .iter()
            .map(|path| json!({ "old_path": path, "new_path": path, "new_file": false, "deleted_file": false }))
            .collect();
        let compare = format!("GET {API}/repository/compare?from={before}&to={after}");
        let answer = json!({ "commits": [], "diffs": diffs, "compare_timeout": false, "compare_same_ref": false });
        gitlab().answer(&compare, 200, answer);
    }
}

// --- Accounts and catalog ----------------------------------------------------

async fn root() -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: "wurzel",
        label: "Wurzel",
        isolated: false,
        owns_services: true
    })
    .await
    .expect("kind");
    create!(OrgUnit {
        parent_id: None,
        kind_id: kind.id,
        name: "wurzel"
    })
    .await
    .expect("root")
}

/// A member of `root` holding `keys` there.
async fn person(root: &OrgUnit, keys: &[&str]) -> User {
    let user = User::factory().create().await.expect("account");
    create!(OrgUnitMember {
        org_unit_id: root.id,
        user_id: user.id
    })
    .await
    .expect("member");
    let role = create!(Role {
        org_unit_id: root.id,
        name: format!("rolle_{}", user.id)
    })
    .await
    .expect("role");
    for key in keys {
        create!(RolePermission {
            role_id: role.id,
            permission: *key
        })
        .await
        .expect("permission");
    }
    create!(RoleAssignment {
        role_id: role.id,
        user_id: user.id,
        org_unit_id: root.id
    })
    .await
    .expect("assignment");
    user
}

async fn service(reference: &str, class: &str, owner: &OrgUnit) {
    let mut values = Map::new();
    values.insert("confidentiality_data".to_owned(), json!(class));
    values.insert("confidentiality_code".to_owned(), json!("V1"));
    values.insert("confidentiality_docs".to_owned(), json!("V1"));
    values.insert("owning_unit".to_owned(), json!(owner.id));
    app::bundles::software_catalog::meta::store(reference, &values)
        .await
        .expect("service");
}

/// Links `pusher` to `user` by the GitLab user id (#424 fix 3).
async fn link(pusher: &Pusher, user: &User) {
    app::events::log::identities::link(LINK_SOURCE, &pusher.id.to_string(), user.id)
        .await
        .expect("database")
        .expect("link");
}

/// The root, OPAC (V1) and budget (V2) in the catalog, a V1 author linked
/// as GitLab's `jdoe` (user 41), and a reader who sees everything.
struct Org {
    root: OrgUnit,
    author: User,
    reader: User,
}

async fn org() -> Org {
    let root = root().await;
    service(OPAC, "V1", &root).await;
    service(BUDGET_SERVICE, "V2", &root).await;
    let author = person(&root, &[AUTHOR]).await;
    link(&JDOE, &author).await;
    let reader = person(&root, &[VIEW, READ_V2]).await;
    Org { root, author, reader }
}

// --- Commands ----------------------------------------------------------------

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

async fn rest(app: &Application, user: &User, name: &str, input: Value) -> (u16, Value) {
    doors::rest(app, user, command(name), &input).await
}

/// A proposal through both doors; they must answer alike.
async fn propose_both(app: &Application, user: &User, key: &str, file: &str) -> (u16, Value) {
    let input = json!({ "key": key, "file": file });
    let rest = doors::rest(app, user, command(PROPOSE), &input).await;
    let mcp = doors::tool(app, user, command(PROPOSE), &input).await;
    assert_eq!(rest.0, mcp.0, "{key}: REST {} MCP {}", rest.1, mcp.1);
    rest
}

/// The versions of `key` as `(number, created_by)`, newest first; empty when there is none.
async fn versions(app: &Application, reader: &User, key: &str) -> Vec<(i64, u64)> {
    let (status, body) = rest(app, reader, VERSIONS, json!({ "key": key })).await;
    if status == 404 {
        return Vec::new();
    }
    assert_eq!(status, 200, "the body");
    body["versions"]
        .as_array()
        .expect("versions")
        .iter()
        .map(|v| {
            (
                v["number"].as_i64().expect("number"),
                v["created_by"].as_u64().expect("by"),
            )
        })
        .collect()
}

async fn exported(app: &Application, reader: &User, key: &str) -> String {
    let (status, body) = rest(app, reader, EXPORT, json!({ "key": key })).await;
    assert_eq!(status, 200, "the body");
    body["file"].as_str().expect("file").to_owned()
}

async fn all_versions() -> i64 {
    db::query!("SELECT COUNT(*) FROM bi_pipeline_versions")
        .scalar::<i64>()
        .await
        .expect("count")
        .unwrap_or_default()
}

/// `git_path` of pipeline `key` and `git_commit` of its latest version.
async fn git_link(key: &str) -> (String, String) {
    let path = db::query!("SELECT git_path FROM bi_pipelines WHERE key = {key}")
        .scalar::<String>()
        .await
        .expect("git_path")
        .expect("a path");
    let commit = db::query!(
        "SELECT v.git_commit FROM bi_pipeline_versions v JOIN bi_pipelines p ON p.id = v.pipeline_id
         WHERE p.key = {key} ORDER BY v.number DESC LIMIT 1"
    )
    .scalar::<String>()
    .await
    .expect("git_commit")
    .expect("a commit");
    (path, commit)
}

/// `git_seen` of pipeline `key`: the newest Git commit processed for it (#424 review 4, F1).
async fn git_seen(key: &str) -> Option<String> {
    let seen: Option<Option<String>> = db::query!("SELECT git_seen FROM bi_pipelines WHERE key = {key}")
        .scalar()
        .await
        .expect("git_seen");
    seen.flatten()
}

async fn deliver() -> u32 {
    app::outbox::deliver_due(10).await.expect("delivery").done
}

// --- Acceptance --------------------------------------------------------------

#[laravel::test(app = with_git)]
async fn a_push_to_the_default_branch_imports_the_changed_files_as_the_pushers_versions_req_pipe_13_1_158e(
    app: Application,
) {
    let org = org().await;
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(1, org.author.id)],
        "one version, saved as the pusher's linked account"
    );
    assert_eq!(exported(&app, &org.reader, "opac_tickets").await, recorded(TICKETS, A1));
    assert_eq!(git_link("opac_tickets").await, (TICKETS.to_owned(), A1.to_owned()));
    assert_eq!(
        versions(&app, &org.reader, "opac_loans").await,
        [],
        "only the changed files of the push"
    );
    let asked: Vec<String> = gitlab().seen().into_iter().map(|seen| seen.key).collect();
    for wanted in [
        format!("GET {API}/repository/branches/main"),
        format!("GET {API}/repository/merge_base?refs[]={A1}&refs[]={A1}"),
        events_key(),
        format!("GET {API}/repository/compare?from={BEFORE}&to={A1}"),
        format!("GET {API}/repository/files/pipelines%2Fopac_tickets.py?ref={A1}"),
    ] {
        assert!(
            asked.contains(&wanted),
            "the pushed commit is checked against main and GitLab's push events, its changes \
             compared and its file read there: {wanted} in {asked:?}"
        );
    }
    assert_eq!(deliver().await, 0, "nothing to tell GitLab");
    assert!(comments_on(A1).is_empty());
}

#[laravel::test(app = with_git)]
async fn saving_a_git_linked_pipeline_opens_a_merge_request_instead_of_a_version_req_pipe_13_2_09a3(app: Application) {
    let org = org().await;
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    let changed = recorded(TICKETS, A1).replace("title=\"OPAC tickets per day\"", "title='OPAC-Tickets je Tag'");
    let (status, body) = propose_both(&app, &org.author, "opac_tickets", &changed).await;
    assert_eq!(status, 202, "the body");
    assert_eq!(
        (body["key"].as_str(), body["state"].as_str()),
        (Some("opac_tickets"), Some("pending"))
    );
    let branch = body["branch"].as_str().expect("branch").to_owned();
    assert!(branch.starts_with("ulb/pipeline-opac_tickets-"), "{branch}");
    assert!(
        received(&format!("POST {API}/repository/commits")).is_empty(),
        "nothing before the outbox"
    );

    let search = format!(
        "GET {API}/merge_requests?state=all&source_branch={}&per_page=100&page=1",
        branch.replace('/', "%2F")
    );
    gitlab().answer(&search, 200, json!([]));
    assert!(deliver().await >= 1);
    let commits = received(&format!("POST {API}/repository/commits"));
    let ours: Vec<&Value> = commits
        .iter()
        .filter(|commit| commit["branch"] == branch.as_str())
        .collect();
    assert_eq!(ours.len(), 1, "{commits:?}");
    assert_eq!(ours[0]["start_branch"], "main");
    assert_eq!(ours[0]["actions"][0]["action"], "update");
    assert_eq!(ours[0]["actions"][0]["file_path"], TICKETS);
    assert_eq!(ours[0]["actions"][0]["content"], canonical(&changed));
    let opened = received(&format!("POST {API}/merge_requests"));
    assert!(
        opened.iter().any(|mr| mr["source_branch"] == branch.as_str()
            && mr["description"]
                .as_str()
                .unwrap_or_default()
                .contains(&org.author.name)),
        "the merge request names who asked: {opened:?}"
    );
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(1, org.author.id)],
        "no version: GitLab's merge imports"
    );
}

#[laravel::test(app = with_git)]
async fn a_file_pushed_in_non_canonical_form_is_imported_in_canonical_form_req_pipe_13_3_34aa(app: Application) {
    let org = org().await;
    let written = recorded(LOANS, A1);
    assert_ne!(canonical(&written), written, "the cassette's file is not canonical");
    pushed(&app, &push(A1, &JDOE, &[LOANS])).await;
    assert_eq!(versions(&app, &org.reader, "opac_loans").await, [(1, org.author.id)]);
    assert_eq!(exported(&app, &org.reader, "opac_loans").await, canonical(&written));
    assert_eq!(git_link("opac_loans").await, (LOANS.to_owned(), A1.to_owned()));
}

/// Pushes `files` at `after` (the head of `main`) as `pusher`; nothing is
/// imported and the commit gets one comment that names every refused file.
async fn refused(app: &Application, reader: &User, pusher: &Pusher, after: &str, files: &[&str]) -> String {
    let (stored, tickets) = (all_versions().await, versions(app, reader, "opac_tickets").await);
    let before = comments_on(after).len();
    head_at(after);
    pushed(app, &push(after, pusher, files)).await;
    assert_eq!(
        all_versions().await,
        stored,
        "the username at {after}: nothing imported"
    );
    assert_eq!(versions(app, reader, "opac_tickets").await, tickets);
    deliver().await;
    let comments = comments_on(after);
    assert_eq!(comments.len(), before + 1, "the username: one comment on the commit");
    comments.last().cloned().unwrap_or_default()
}

#[laravel::test(app = with_git)]
async fn a_push_without_the_author_key_the_clearance_or_a_linked_account_imports_nothing_and_notifies_req_pipe_13_4_42ca(
    app: Application,
) {
    let org = org().await;
    let viewer = person(&org.root, &[VIEW]).await;
    link(&VREADER, &viewer).await;
    let note = refused(&app, &org.reader, &VREADER, A1, &[TICKETS]).await;
    assert!(note.starts_with("@vreader "), "the note");

    let note = refused(&app, &org.reader, &JDOE, A2, &[TICKETS, BUDGET]).await;
    assert!(note.starts_with("@jdoe "), "the note");
    assert!(note.contains(BUDGET), "the file above the clearance is named: the note");
    assert!(!note.contains(TICKETS), "a good file is no problem: the note");

    let note = refused(&app, &org.reader, &GHOST, A1, &[TICKETS]).await;
    assert!(note.starts_with("@ghost "), "the note");
}

// --- More pushes -------------------------------------------------------------

#[laravel::test(app = with_git)]
async fn a_disabled_account_imports_nothing(app: Application) {
    let org = org().await;
    let id = org.author.id;
    db::query!("UPDATE users SET disabled_at = now() WHERE id = {id}")
        .update()
        .await
        .expect("disabled");
    refused(&app, &org.reader, &JDOE, A1, &[TICKETS]).await;
}

#[laravel::test(app = with_git)]
async fn one_key_twice_or_at_another_path_imports_nothing(app: Application) {
    let org = org().await;
    let note = refused(&app, &org.reader, &JDOE, A3, &[TICKETS, COPY]).await;
    assert!(note.contains(COPY), "two files with one key: the note");

    head_at(A1);
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    assert_eq!(all_versions().await, 1);
    let before = comments_on(A3).len();
    head_at(A3);
    pushed(&app, &push(A3, &JDOE, &[COPY])).await;
    assert_eq!(all_versions().await, 1, "opac_tickets is linked to {TICKETS}");
    deliver().await;
    let comments = comments_on(A3);
    assert_eq!(comments.len(), before + 1);
    assert!(comments.last().is_some_and(|note| note.contains(COPY)), "the comments");
}

#[laravel::test(app = with_git)]
async fn a_repeated_delivery_adds_no_version(app: Application) {
    let org = org().await;
    let body = push(A1, &JDOE, &[TICKETS, LOANS]);
    pushed(&app, &body).await;
    pushed(&app, &body).await;
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);
    assert_eq!(versions(&app, &org.reader, "opac_loans").await, [(1, org.author.id)]);
    assert_eq!(all_versions().await, 2);
    deliver().await;
    assert!(comments_on(A1).is_empty(), "a repeated delivery is no problem");
}

#[laravel::test(app = with_git)]
async fn a_push_reads_its_changes_from_the_comparison_not_from_the_payload(app: Application) {
    let org = org().await;
    let body = push(A1, &JDOE, &[]);
    verified(&body);
    assert_eq!(sent(&app, &body).await, 204, "the payload names no pipeline file");
    let compare = format!("GET {API}/repository/compare?from={BEFORE}&to={A1}");
    assert!(
        gitlab().seen().iter().any(|seen| seen.key == compare),
        "the comparison is read"
    );
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);
    assert_eq!(versions(&app, &org.reader, "opac_loans").await, [(1, org.author.id)]);
    assert_eq!(
        all_versions().await,
        2,
        "README.md and the deleted file are no pipelines"
    );
}

/// Pushes GitLab sends that the platform does not import.
fn ignored_pushes() -> Vec<(&'static str, Value)> {
    let mut other_branch = push(A1, &JDOE, &[TICKETS]);
    other_branch["ref"] = json!("refs/heads/feature/neu");
    let mut other_project = push(A1, &JDOE, &[TICKETS]);
    other_project["project"]["path_with_namespace"] = json!("bi/other");
    let mut deleted = push(ZEROS, &JDOE, &[TICKETS]);
    deleted["commits"] = json!([]);
    deleted["total_commits_count"] = json!(0);
    let mut tag = push(A1, &JDOE, &[TICKETS]);
    tag["object_kind"] = json!("tag_push");
    tag["ref"] = json!("refs/tags/v1.0");
    let mut path_like = push(A1, &JDOE, &[TICKETS]);
    path_like["after"] = json!("../../../projects/1/repository/files/x");
    let mut by_name = push(A1, &JDOE, &[TICKETS]);
    by_name["after"] = json!("main");
    let mut nameless = push(A1, &JDOE, &[TICKETS]);
    nameless.as_object_mut().expect("object").remove("user_id");
    vec![
        ("another branch", other_branch),
        ("another project", other_project),
        ("a deleted branch", deleted),
        ("a tag", tag),
        ("a path as the commit", path_like),
        ("a branch name as the commit", by_name),
        ("no user id", nameless),
    ]
}

#[laravel::test(app = with_git)]
async fn pushes_of_other_branches_projects_tags_or_deletions_are_ignored(app: Application) {
    org().await;
    let token = gitlab().webhook_token.clone();
    for (what, body) in ignored_pushes() {
        let before = gitlab().seen().len();
        let event = if body["object_kind"] == "tag_push" {
            "Tag Push Hook"
        } else {
            "Push Hook"
        };
        let status = app
            .post(HOOK)
            .header("x-gitlab-token", token.as_str())
            .header("x-gitlab-event", event)
            .json(body)
            .await
            .status()
            .as_u16();
        assert_eq!(status, 204, "{what}");
        assert_eq!(gitlab().seen().len(), before, "{what}: GitLab is not asked");
    }
    assert_eq!(all_versions().await, 0);
    assert_eq!(deliver().await, 0, "no comment either");
}

#[laravel::test(app = with_git)]
async fn the_webhook_exists_only_with_its_token(app: Application) {
    org().await;
    let token = gitlab().webhook_token.clone();
    let body = push(A1, &JDOE, &[TICKETS]);
    let before = gitlab().seen().len();
    for wrong in ["", "wrong", format!("{token}x").as_str()] {
        assert_eq!(post_push(&app, Some(wrong), &body).await, 404, "{wrong:?}");
    }
    assert_eq!(post_push(&app, None, &body).await, 404);
    assert_eq!(gitlab().seen().len(), before, "GitLab is not asked");
    assert_eq!(all_versions().await, 0);
    assert_eq!(delivered(&app, &body).await, 204, "the right token reaches the hook");
    assert_eq!(all_versions().await, 1);
}

// --- Git-linked pipelines and proposals --------------------------------------

#[laravel::test(app = with_git)]
async fn a_git_linked_pipeline_is_neither_imported_nor_restored_here(app: Application) {
    let org = org().await;
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    let changed = recorded(TICKETS, A1).replace("OPAC tickets per day", "Anders");
    let (status, body) = rest(&app, &org.author, IMPORT, json!({ "file": changed })).await;
    assert_eq!(status, 409, "the body");
    assert!(
        body.to_string().contains(PROPOSE),
        "the hint names the proposal: the body"
    );
    let (status, body) = rest(
        &app,
        &org.author,
        RESTORE,
        json!({ "key": "opac_tickets", "number": 1 }),
    )
    .await;
    assert_eq!(status, 409, "the body");
    assert!(body.to_string().contains(PROPOSE), "the body");
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);
}

/// A canonical file with `key` and one source reading `service`.
fn file(key: &str, service: &str) -> String {
    format!(
        "\"\"\"A test pipeline.\"\"\"\n\nfrom ulb_pipelines import pipeline, source, sql\n\n\
         pipeline(key=\"{key}\", title=\"Test\", schedule=None)\n\n\n\
         @source(api=\"/api/tickets\", services=[\"{service}\"])\ndef bronze_{key}(): ...\n\n\n\
         @sql(layer=\"gold\")\ndef gold_{key}(bronze_{key}):\n    \"\"\"Rows.\"\"\"\n    return \"\"\"\n        \
         SELECT count(*) AS n FROM {{bronze_{key}}}\n        \"\"\"\n"
    )
}

#[laravel::test(app = with_git)]
async fn a_proposal_is_refused_on_both_doors_like_an_import(app: Application) {
    let org = org().await;
    let viewer = person(&org.root, &[VIEW, READ_V2]).await;
    let ok = file("opac_new", OPAC);
    assert_eq!(
        propose_both(&app, &viewer, "opac_new", &ok).await.0,
        403,
        "the author key first"
    );
    assert_eq!(propose_both(&app, &viewer, "hidden", &ok).await.0, 403);

    let v2_author = person(&org.root, &[AUTHOR, READ_V2]).await;
    let (status, _body) = rest(
        &app,
        &v2_author,
        IMPORT,
        json!({ "file": file("hidden", BUDGET_SERVICE) }),
    )
    .await;
    assert_eq!(status, 201, "the body");
    let (status, _) = propose_both(&app, &org.author, "hidden", &file("hidden", OPAC)).await;
    assert_eq!(status, 404, "a hidden pipeline answers like a missing one");

    let above = file("opac_new", BUDGET_SERVICE);
    assert_eq!(
        propose_both(&app, &org.author, "opac_new", &above).await.0,
        403,
        "clearance"
    );
    assert_eq!(
        propose_both(&app, &org.author, "other_key", &ok).await.0,
        422,
        "the file's key"
    );
    assert_eq!(propose_both(&app, &org.author, "opac_new", "import os\n").await.0, 422);
    assert_eq!(deliver().await, 0, "nothing recorded");
}

#[laravel::test(app = with_git)]
async fn a_new_pipeline_is_proposed_as_a_new_file(app: Application) {
    let org = org().await;
    let text = file("opac_new", OPAC);
    let (status, body) = rest(&app, &org.author, PROPOSE, json!({ "key": "opac_new", "file": text })).await;
    assert_eq!(status, 202, "the body");
    assert_eq!(body["state"], "pending");
    let branch = body["branch"].as_str().expect("branch").to_owned();
    assert!(branch.starts_with("ulb/pipeline-opac_new-"), "{branch}");
    let search = format!(
        "GET {API}/merge_requests?state=all&source_branch={}&per_page=100&page=1",
        branch.replace('/', "%2F")
    );
    gitlab().answer(&search, 200, json!([]));
    assert_eq!(deliver().await, 1);
    let commits = received(&format!("POST {API}/repository/commits"));
    assert_eq!(commits.len(), 1, "{commits:?}");
    assert_eq!(commits[0]["branch"], branch.as_str());
    assert_eq!(commits[0]["actions"][0]["action"], "create", "no file at main yet");
    assert_eq!(commits[0]["actions"][0]["file_path"], "pipelines/opac_new.py");
    assert_eq!(commits[0]["actions"][0]["content"], text);
    assert_eq!(received(&format!("POST {API}/merge_requests")).len(), 1);
    assert_eq!(all_versions().await, 0, "a proposal is no version");
}

#[laravel::test(app = with_git)]
async fn proposals_are_limited_per_account_and_hour(app: Application) {
    let org = org().await;
    let text = file("opac_new", OPAC);
    for index in 0..20 {
        let (status, _body) = rest(&app, &org.author, PROPOSE, json!({ "key": "opac_new", "file": text })).await;
        assert_eq!(status, 202, "{index}: the body");
    }
    let (status, _body) = rest(&app, &org.author, PROPOSE, json!({ "key": "opac_new", "file": text })).await;
    assert_eq!(status, 429, "the body");
}

/// The limit counts each account's own proposals: another author's do not
/// use up A's 20, and A at the limit does not stop B.
#[laravel::test(app = with_git)]
async fn the_proposal_limit_counts_each_account_alone(app: Application) {
    let org = org().await;
    let other = person(&org.root, &[AUTHOR]).await;
    let input = json!({ "key": "opac_new", "file": file("opac_new", OPAC) });
    let (status, _body) = rest(&app, &other, PROPOSE, input.clone()).await;
    assert_eq!(status, 202, "B's first: the body");
    for index in 0..20 {
        let (status, _body) = rest(&app, &org.author, PROPOSE, input.clone()).await;
        assert_eq!(status, 202, "A's {index}: B's proposal is not counted for A: the body");
    }
    let (status, _body) = rest(&app, &org.author, PROPOSE, input.clone()).await;
    assert_eq!(status, 429, "A's 21st: the body");
    let (status, _body) = rest(&app, &other, PROPOSE, input).await;
    assert_eq!(status, 202, "B's second: A's limit is not B's: the body");
}

#[laravel::test(app = without_git)]
async fn without_git_sync_the_webhook_ignores_pushes_and_proposals_are_409(app: Application) {
    let org = org().await;
    let before = gitlab().seen().len();
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    assert_eq!(gitlab().seen().len(), before, "GitLab is not asked");
    assert_eq!(all_versions().await, 0);
    let (status, _body) = propose_both(&app, &org.author, "opac_new", &file("opac_new", OPAC)).await;
    assert_eq!(status, 409, "the body");
    assert_eq!(deliver().await, 0);
}

// --- Review round 1 (#424 fixes 1 to 7) --------------------------------------

/// Whether GitLab was asked for `path` at any commit.
fn read_any(path: &str) -> bool {
    let wanted = format!("GET {API}/repository/files/{}?", path.replace('/', "%2F"));
    gitlab().seen().iter().any(|seen| seen.key.starts_with(&wanted))
}

#[laravel::test(app = with_git)]
async fn a_late_push_reads_every_file_at_its_own_commit(app: Application) {
    let org = org().await;
    head_at(LATER);
    pushed(&app, &push(A1, &JDOE, &[TICKETS, LOANS])).await;
    for (key, path) in [("opac_tickets", TICKETS), ("opac_loans", LOANS)] {
        assert_eq!(versions(&app, &org.reader, key).await, [(1, org.author.id)], "{key}");
        assert_eq!(
            exported(&app, &org.reader, key).await,
            canonical(&recorded(path, A1)),
            "{key}: exactly what the push holds"
        );
        assert_eq!(
            git_link(key).await,
            (path.to_owned(), A1.to_owned()),
            "{key}: the version names the pushed commit"
        );
    }
    assert!(!read_at(LATER), "nothing is read at the head");
    let compare = format!("GET {API}/repository/compare?from={BEFORE}&to={A1}");
    assert!(
        asked().contains(&compare),
        "the changes up to the pushed commit, not the head"
    );
    assert_eq!(deliver().await, 0, "nothing to tell GitLab");
}

/// The keys of the requests GitLab received.
fn asked() -> Vec<String> {
    gitlab().seen().into_iter().map(|seen| seen.key).collect()
}

/// The merge base request of `a` and `b`.
fn merge_base_of(a: &str, b: &str) -> String {
    format!("GET {API}/repository/merge_base?refs[]={a}&refs[]={b}")
}

#[laravel::test(app = with_git)]
async fn an_old_push_delivered_after_a_newer_one_adds_no_version_even_when_its_text_differs(app: Application) {
    let org = org().await;
    head_at(LATER);
    pushed(&app, &push(LATER, &JDOE, &[TICKETS])).await;
    assert_eq!(git_link("opac_tickets").await, (TICKETS.to_owned(), LATER.to_owned()));
    assert_ne!(
        canonical(&recorded(TICKETS, A1)),
        canonical(&recorded(TICKETS, LATER)),
        "the old push holds another text"
    );
    pushed(&app, &push(A1, &JDOE, &[TICKETS, LOANS])).await;
    assert!(read_at(A1), "the old push's files are read at its own commit");
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(1, org.author.id)],
        "A1 is an ancestor of LATER: the platform holds newer Git content"
    );
    assert_eq!(
        exported(&app, &org.reader, "opac_tickets").await,
        canonical(&recorded(TICKETS, LATER))
    );
    assert_eq!(git_link("opac_tickets").await, (TICKETS.to_owned(), LATER.to_owned()));
    assert_eq!(
        git_link("opac_loans").await,
        (LOANS.to_owned(), A1.to_owned()),
        "a file without a newer version imports"
    );
    assert_eq!(deliver().await, 0, "no comment");
    assert!(comments_on(A1).is_empty());
}

#[laravel::test(app = with_git)]
async fn a_newer_or_force_pushed_commit_imports_over_the_latest_version(app: Application) {
    let org = org().await;
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    head_at(LATER);
    pushed(&app, &push(LATER, &JDOE, &[TICKETS])).await;
    assert_eq!(
        git_link("opac_tickets").await,
        (TICKETS.to_owned(), LATER.to_owned()),
        "the latest version's A1 is older: the merge base is A1, not LATER"
    );
    head_at(A2);
    pushed(&app, &push(A2, &JDOE, &[TICKETS])).await;
    let id = org.author.id;
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(3, id), (2, id), (1, id)]
    );
    assert_eq!(
        git_link("opac_tickets").await,
        (TICKETS.to_owned(), A2.to_owned()),
        "diverged history after a force push: the merge base is A1, not A2"
    );
    assert_eq!(
        exported(&app, &org.reader, "opac_tickets").await,
        canonical(&recorded(TICKETS, A2))
    );
    let asked = asked();
    for (pushed_commit, latest) in [(LATER, A1), (A2, LATER)] {
        let wanted = merge_base_of(pushed_commit, latest);
        assert!(
            asked.contains(&wanted),
            "the pushed commit against the latest version's: {wanted}"
        );
    }
    assert_eq!(deliver().await, 0);
}

#[laravel::test(app = with_git)]
async fn a_failed_check_against_the_newest_commit_seen_is_retried_or_skips_the_file(app: Application) {
    let org = org().await;
    head_at(LATER);
    pushed(&app, &push(LATER, &JDOE, &[TICKETS])).await;
    head_at(A1);
    let base = merge_base_of(A1, LATER);
    gitlab().answer(&base, 503, json!({ "message": "503 Service Unavailable" }));
    let status = delivered(&app, &push(A1, &JDOE, &[TICKETS])).await;
    assert!(
        (500..600).contains(&status),
        "GitLab is down: the job fails and runs again, {status}"
    );
    assert!(asked().contains(&base), "the stale check is asked: {base}");
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);

    gitlab().answer(&base, 422, json!({ "message": "422 Unprocessable" }));
    assert_eq!(delivered(&app, &push(A1, &JDOE, &[TICKETS])).await, 204, "skipped");
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);
    assert_eq!(git_link("opac_tickets").await, (TICKETS.to_owned(), LATER.to_owned()));
    assert_eq!(
        git_seen("opac_tickets").await.as_deref(),
        Some(LATER),
        "a skipped file is not seen"
    );
    assert_eq!(deliver().await, 0, "no comment");
    assert!(comments_on(A1).is_empty());
}

#[laravel::test(app = with_git)]
async fn a_newest_commit_gitlab_no_longer_knows_does_not_make_a_push_stale(app: Application) {
    let org = org().await;
    head_at(LATER);
    pushed(&app, &push(LATER, &JDOE, &[TICKETS])).await;
    head_at(A1);
    let base = merge_base_of(A1, LATER);
    gitlab().answer(&base, 404, json!({ "message": "404 Commit Not Found" }));
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    assert!(asked().contains(&base), "{base}");
    let id = org.author.id;
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(2, id), (1, id)],
        "LATER is gone after a force push: A1 was just verified on main and imports"
    );
    assert_eq!(git_link("opac_tickets").await, (TICKETS.to_owned(), A1.to_owned()));

    head_at(LATER);
    let base = merge_base_of(LATER, A1);
    gitlab().answer(&base, 400, json!({ "message": "Could not find merge base" }));
    pushed(&app, &push(LATER, &JDOE, &[TICKETS])).await;
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(3, id), (2, id), (1, id)],
        "400: not stale either"
    );
    assert_eq!(git_seen("opac_tickets").await.as_deref(), Some(LATER));
    assert_eq!(deliver().await, 0, "no comment");
}

#[laravel::test(app = with_git)]
async fn a_commit_not_on_the_default_branch_imports_nothing_and_posts_no_comment(app: Application) {
    org().await;
    pushed(&app, &push(FORK, &JDOE, &[TICKETS])).await;
    let asked: Vec<String> = gitlab().seen().into_iter().map(|seen| seen.key).collect();
    assert!(
        asked.contains(&format!("GET {API}/repository/merge_base?refs[]={FORK}&refs[]={A1}")),
        "{asked:?}"
    );
    assert!(
        !asked.iter().any(|key| key.contains("/repository/files/")),
        "no file is read: {asked:?}"
    );
    assert!(!asked.contains(&events_key()), "the branch is checked first: {asked:?}");
    assert_eq!(all_versions().await, 0);
    assert_eq!(deliver().await, 0, "ignored silently");
    assert!(comments_on(FORK).is_empty());
}

#[laravel::test(app = with_git)]
async fn a_file_removed_after_the_push_is_skipped(app: Application) {
    let org = org().await;
    pushed(&app, &push(A1, &JDOE, &[TICKETS, GONE])).await;
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);
    assert_eq!(all_versions().await, 1);
    assert_eq!(deliver().await, 0, "a file gone at the head is no problem");
    assert!(comments_on(A1).is_empty());
}

#[laravel::test(app = with_git)]
async fn an_account_linked_by_its_gitlab_name_alone_imports_nothing(app: Application) {
    let org = org().await;
    let author = person(&org.root, &[AUTHOR]).await;
    app::events::log::identities::link(GITLAB, VREADER.name, author.id)
        .await
        .expect("database")
        .expect("link");
    let note = refused(&app, &org.reader, &VREADER, A1, &[TICKETS]).await;
    assert!(note.starts_with("@vreader "), "the note");

    link(&VREADER, &author).await;
    pushed(&app, &push(A1, &VREADER, &[TICKETS])).await;
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(1, author.id)],
        "linked by the user id"
    );
}

#[laravel::test(app = with_git)]
async fn a_hidden_pipeline_and_a_missing_clearance_read_alike(app: Application) {
    let org = org().await;
    let clearance = refused(&app, &org.reader, &JDOE, A2, &[BUDGET]).await;
    let v2_author = person(&org.root, &[AUTHOR, READ_V2]).await;
    let hidden_file = json!({ "file": file("hidden", BUDGET_SERVICE) });
    let (status, _body) = rest(&app, &v2_author, IMPORT, hidden_file).await;
    assert_eq!(status, 201, "the body");
    let hidden = refused(&app, &org.reader, &JDOE, A4, &[PROBE]).await;
    assert!(clearance.contains(BUDGET), "{clearance}");
    assert!(hidden.contains(PROBE), "{hidden}");
    assert_eq!(
        hidden.replace(PROBE, "<Datei>"),
        clearance.replace(BUDGET, "<Datei>"),
        "the note does not tell that a hidden pipeline exists"
    );
}

/// Adds versions to pipeline `key` until it holds `MAX_VERSIONS`, each
/// with another text than the first.
async fn fill_versions(key: &str) {
    let most = i64::try_from(ulb_bundle_bi_platform::MAX_VERSIONS).expect("limit");
    db::query!(
        "INSERT INTO bi_pipeline_versions (pipeline_id, number, text, spec, sources, git_commit, created_by, saved_at)
         SELECT v.pipeline_id, n, v.text || '# ' || n, v.spec, v.sources, v.git_commit, v.created_by, v.saved_at
         FROM bi_pipeline_versions v JOIN bi_pipelines p ON p.id = v.pipeline_id, generate_series(2, {most}) AS n
         WHERE p.key = {key} AND v.number = 1"
    )
    .statement()
    .await
    .expect("versions");
}

#[laravel::test(app = with_git)]
async fn a_push_the_limits_refuse_is_commented_and_saves_nothing(app: Application) {
    let org = org().await;
    pushed(&app, &push(A1, &JDOE, &[LOANS])).await;
    fill_versions("opac_loans").await;
    let full = all_versions().await;
    assert_eq!(
        full,
        i64::try_from(ulb_bundle_bi_platform::MAX_VERSIONS).expect("limit")
    );
    let note = refused(&app, &org.reader, &JDOE, A1, &[TICKETS, LOANS]).await;
    assert!(note.contains(LOANS), "the file over the limit is named: the note");
    assert!(
        versions(&app, &org.reader, "opac_tickets").await.is_empty(),
        "the good file is rolled back"
    );
}

#[laravel::test(app = with_git)]
async fn a_changed_key_in_a_linked_file_imports_nothing(app: Application) {
    let org = org().await;
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    let note = refused(&app, &org.reader, &JDOE, A5, &[TICKETS]).await;
    assert!(note.contains(TICKETS), "the note");
    assert!(versions(&app, &org.reader, "opac_renamed").await.is_empty());
    assert_eq!(git_link("opac_tickets").await, (TICKETS.to_owned(), A1.to_owned()));
}

// --- Review round 2 (#424 M1, L1, L2, L3) -------------------------------------

/// Nothing was imported and GitLab gets no comment on `sha`.
async fn nothing_happened(sha: &str) {
    assert_eq!(all_versions().await, 0, "no version");
    assert_eq!(deliver().await, 0, "no comment recorded");
    assert!(comments_on(sha).is_empty());
}

#[laravel::test(app = with_git)]
async fn a_later_push_is_never_imported_under_an_earlier_pushers_rights(app: Application) {
    let org = org().await;
    let own = canonical(&recorded(TICKETS, A1));
    head_at(LATER);
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(1, org.author.id)],
        "jdoe's own commit is jdoe's version"
    );
    assert_eq!(
        exported(&app, &org.reader, "opac_tickets").await,
        own,
        "not ghost's change at the head"
    );
    assert_eq!(git_link("opac_tickets").await, (TICKETS.to_owned(), A1.to_owned()));
    assert!(!read_at(LATER), "nothing is read at the head");

    let note = refused(&app, &org.reader, &GHOST, LATER, &[TICKETS]).await;
    assert!(
        note.starts_with("@ghost "),
        "the later push's own job refuses it: the note"
    );
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);
    assert_eq!(
        exported(&app, &org.reader, "opac_tickets").await,
        own,
        "ghost's content never becomes a version"
    );
}

#[laravel::test(app = with_git)]
async fn two_runs_of_one_push_at_once_save_one_version_and_post_no_comment(app: Application) {
    let org = org().await;
    let token = gitlab().webhook_token.clone();
    let body = push(A1, &JDOE, &[TICKETS, LOANS]);
    announce(&body);
    let requests = (0..2).map(|_| {
        app.post(HOOK)
            .header("x-gitlab-token", token.as_str())
            .header("x-gitlab-event", "Push Hook")
            .json(body.clone())
            .into_future()
    });
    let statuses: Vec<u16> = app::testing::at_once(requests)
        .await
        .iter()
        .map(|response| response.status().as_u16())
        .collect();
    assert_eq!(
        statuses,
        [204, 204],
        "the second run waits and finds the versions saved"
    );
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);
    assert_eq!(versions(&app, &org.reader, "opac_loans").await, [(1, org.author.id)]);
    assert_eq!(all_versions().await, 2, "exactly one version each");
    assert_eq!(deliver().await, 0, "a run at the same moment is no refusal");
    assert!(comments_on(A1).is_empty());
}

/// A session of its own on the test's database, outside the framework's
/// single test connection, to hold the lock of a pipeline (the pattern of
/// `tests/events.rs`).
async fn second_session() -> laravel::db::sqlx::PgConnection {
    use laravel::db::sqlx::Connection as _;
    use laravel::db::sqlx::postgres::{PgConnectOptions, PgConnection};

    let database: String = db::query!("SELECT current_database()")
        .scalar()
        .await
        .expect("database")
        .expect("a name");
    let config = laravel::config();
    let source = &config.database.connections[&config.database.default].source;
    let laravel::config::database::Source::Url(url) = source else {
        panic!("the test database is configured by URL");
    };
    let options: PgConnectOptions = url.parse().expect("a PostgreSQL URL");
    PgConnection::connect_with(&options.database(&database))
        .await
        .expect("a second session")
}

/// Holds (`true`) or frees the lock of pipeline `key` in `session`.
async fn hold(session: &mut laravel::db::sqlx::PgConnection, key: &str, held: bool) {
    let sql = if held {
        "SELECT pg_advisory_lock($1, $2)"
    } else {
        "SELECT pg_advisory_unlock($1, $2)"
    };
    laravel::db::sqlx::query(sql)
        .bind(ulb_bundle_bi_platform::git::LOCK_CLASS)
        .bind(ulb_bundle_bi_platform::git::lock_key(key))
        .execute(session)
        .await
        .expect("advisory lock");
}

/// The import of `body`'s push, as the queued job runs it.
async fn import(body: Value) -> laravel::Result<()> {
    announce(&body);
    let push = ulb_bundle_bi_platform::git::read_push("Push Hook", &body).expect("a push");
    let (_, http) = app::bundles::gitlab_sync::settings::connect().expect("GitLab");
    app::bundles::bi_platform::git::import_push(&http, PROJECT, &push).await
}

#[laravel::test(app = with_git)]
async fn an_import_waits_for_the_lock_of_its_pipeline_before_it_looks_at_the_latest_version(app: Application) {
    use laravel::db::sqlx::Connection as _;

    let org = org().await;
    let mut other = second_session().await;
    hold(&mut other, "opac_tickets", true).await;
    let waiting = laravel::task::spawn(import(push(A1, &JDOE, &[TICKETS])));
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!waiting.is_finished(), "the import must wait for the pipeline's lock");
    hold(&mut other, "opac_tickets", false).await;
    tokio::time::timeout(std::time::Duration::from_secs(10), waiting)
        .await
        .expect("the import goes on once the lock is free")
        .expect("task")
        .expect("imported");
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);
    other.close().await.expect("close");
}

#[laravel::test(app = with_git)]
async fn a_push_whose_branch_or_merge_base_gitlab_does_not_know_is_ignored(app: Application) {
    org().await;
    let mut trunk = push(A1, &JDOE, &[TICKETS]);
    trunk["ref"] = json!("refs/heads/trunk");
    trunk["project"]["default_branch"] = json!("trunk");
    assert_eq!(
        delivered(&app, &trunk).await,
        204,
        "a branch GitLab does not call the default"
    );
    let asked = format!("GET {API}/repository/branches/trunk");
    assert!(
        !gitlab().seen().iter().any(|seen| seen.key == asked),
        "GitLab's default branch is main, the payload's name is never asked for (#913): {asked}"
    );
    for (what, after) in [("unknown commit (404)", LOST), ("no merge base (400)", ODD)] {
        assert_eq!(delivered(&app, &push(after, &JDOE, &[TICKETS])).await, 204, "{what}");
        nothing_happened(after).await;
    }
    assert!(!read_any(TICKETS), "no file is read");
    nothing_happened(A1).await;
}

#[laravel::test(app = with_git)]
async fn a_push_whose_comparison_fails_is_retried_not_refused(app: Application) {
    org().await;
    head_at(A2);
    let body = push(A2, &JDOE, &[TICKETS]);
    verified(&body);
    let status = sent(&app, &body).await;
    assert!(
        (500..600).contains(&status),
        "GitLab answered 503: the job runs again, {status}"
    );
    let compare = format!("GET {API}/repository/compare?from={BEFORE}&to={A2}");
    assert!(gitlab().seen().iter().any(|seen| seen.key == compare), "{compare}");
    nothing_happened(A2).await;
}

/// The first push of a branch (`before` all zeros) to `after`, verified
/// by GitLab's push event; its tree is the cassette's or the test's.
fn first_push(after: &str) -> Value {
    let mut body = push(after, &JDOE, &[]);
    body["before"] = json!(ZEROS);
    verified(&body);
    body
}

/// The tree request of `pipelines/` at `reference`, first page.
fn tree_at(reference: &str) -> String {
    format!("GET {API}/repository/tree?path=pipelines&recursive=true&ref={reference}&per_page=100&page=1")
}

#[laravel::test(app = with_git)]
async fn the_first_push_of_a_branch_reads_the_tree_of_its_commit(app: Application) {
    let org = org().await;
    head_at(LATER);
    assert_eq!(sent(&app, &first_push(A1)).await, 204);
    let seen = asked();
    assert!(seen.contains(&tree_at(A1)), "{seen:?}");
    assert!(!seen.contains(&tree_at(LATER)), "not the tree of the head: {seen:?}");
    assert!(
        !seen.iter().any(|key| key.contains("/repository/compare")),
        "nothing to compare against: {seen:?}"
    );
    assert!(!read_at(LATER), "no file is read at the head");
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);
    assert_eq!(versions(&app, &org.reader, "opac_loans").await, [(1, org.author.id)]);
    assert_eq!(git_link("opac_loans").await, (LOANS.to_owned(), A1.to_owned()));
    assert_eq!(all_versions().await, 2, "README.md is no pipeline");
    assert_eq!(deliver().await, 0);
}

// --- Review round 3 (#424 D1 to D6) -------------------------------------------

#[laravel::test(app = with_git)]
async fn a_first_push_without_the_pipelines_directory_imports_nothing_silently(app: Application) {
    org().await;
    head_at(A2);
    gitlab().answer(&tree_at(A2), 404, json!({ "message": "404 Tree Not Found" }));
    assert_eq!(sent(&app, &first_push(A2)).await, 204);
    assert!(asked().contains(&tree_at(A2)), "the tree is asked");
    nothing_happened(A2).await;
}

/// Comparisons GitLab cut or sent without a list, by the push they answer;
/// what they do list is a pipeline file of that commit.
const CUT_COMPARISONS: [(&str, &str); 4] = [
    (
        A1,
        r#"{ "compare_timeout": true, "diffs": [
             { "old_path": "pipelines/opac_tickets.py", "new_path": "pipelines/opac_tickets.py", "deleted_file": false } ] }"#,
    ),
    (
        A2,
        r#"{ "overflow": true, "diffs": [
             { "old_path": "pipelines/opac_tickets.py", "new_path": "pipelines/opac_tickets.py", "deleted_file": false } ] }"#,
    ),
    (A3, r#"{ "commits": [], "compare_timeout": false }"#),
    (
        A4,
        r#"{ "diffs": { "old_path": "pipelines/probe.py", "new_path": "pipelines/probe.py" } }"#,
    ),
];

#[laravel::test(app = with_git)]
async fn a_push_whose_comparison_gitlab_cut_imports_nothing_and_notifies(app: Application) {
    org().await;
    for (after, answer) in CUT_COMPARISONS {
        head_at(after);
        let compare = format!("GET {API}/repository/compare?from={BEFORE}&to={after}");
        gitlab().answer(&compare, 200, serde_json::from_str(answer).expect("json"));
        let body = push(after, &JDOE, &[TICKETS]);
        verified(&body);
        assert_eq!(sent(&app, &body).await, 204, "{after}");
        assert_eq!(all_versions().await, 0, "{after}: nothing imported");
        deliver().await;
        let comments = comments_on(after);
        assert_eq!(comments.len(), 1, "{after}: one comment the comments");
        assert!(
            comments[0].contains("zu viele Änderungen in einem Push"),
            "{after}: {}",
            comments[0]
        );
    }
}

/// Adds pipelines owned by `user` until the warehouse holds `MAX_PIPELINES`.
async fn fill_pipelines(user: &User) {
    let most = i64::try_from(ulb_bundle_bi_platform::MAX_PIPELINES).expect("limit");
    let id = user.id;
    db::query!(
        "INSERT INTO bi_pipelines (key, title, created_by, created_at, updated_at)
         SELECT 'filler_' || n, 'Filler', {id}, now(), now()
         FROM generate_series((SELECT count(*) FROM bi_pipelines) + 1, {most}) AS n"
    )
    .statement()
    .await
    .expect("pipelines");
}

#[laravel::test(app = with_git)]
async fn in_a_full_warehouse_only_a_new_key_is_at_the_limit(app: Application) {
    let org = org().await;
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    fill_pipelines(&org.author).await;
    let count = db::query!("SELECT count(*) FROM bi_pipelines")
        .scalar::<i64>()
        .await
        .expect("count");
    let most = i64::try_from(ulb_bundle_bi_platform::MAX_PIPELINES).expect("limit");
    assert_eq!(count, Some(most), "the warehouse is full");
    let at_limit = app::bundles::bi_platform::git::at_limit;
    assert!(
        !at_limit("opac_tickets").await.expect("database"),
        "an existing key adds no pipeline: its 409 is a save at the same moment, which runs again"
    );
    assert!(at_limit("opac_new").await.expect("database"), "a new key would add one");
    fill_versions("opac_tickets").await;
    assert!(
        at_limit("opac_tickets").await.expect("database"),
        "its versions are full"
    );
}

// --- Review round 4 (#424 F1 to F5) -------------------------------------------

/// Push events GitLab lists that do not prove the push of `body`.
fn unproven_events(body: &Value) -> [(&'static str, Value); 5] {
    let changed = |pointer: &str, value: Value| {
        let mut event = event_of(body);
        *event.pointer_mut(pointer).expect("a field of the event") = value;
        json!([event])
    };
    [
        ("no event", json!([])),
        ("another author", changed("/author_id", json!(VREADER.id))),
        ("another commit", changed("/push_data/commit_to", json!(LATER))),
        ("another start", changed("/push_data/commit_from", json!(A2))),
        ("a tag", changed("/push_data/ref_type", json!("tag"))),
    ]
}

#[laravel::test(app = with_git)]
async fn a_forged_push_without_its_push_event_imports_nothing_and_posts_no_comment(app: Application) {
    org().await;
    // A valid token and jdoe's user id, but GitLab never saw jdoe push A1.
    let body = push(A1, &JDOE, &[TICKETS]);
    for (what, events) in unproven_events(&body) {
        gitlab().answer(&events_key(), 200, events);
        assert_eq!(sent(&app, &body).await, 204, "{what}");
        let seen = asked();
        assert!(seen.contains(&events_key()), "{what}: GitLab's push events are asked");
        assert!(
            !seen.iter().any(|key| key.contains("/repository/compare")),
            "{what}: the push is verified before its changes are asked: {seen:?}"
        );
        assert!(!read_any(TICKETS), "{what}: no file is read");
        nothing_happened(A1).await;
    }
}

#[laravel::test(app = with_git)]
async fn a_push_whose_events_gitlab_cannot_give_is_retried_or_ignored(app: Application) {
    org().await;
    let body = push(A1, &JDOE, &[TICKETS]);
    gitlab().answer(&events_key(), 503, json!({ "message": "503 Service Unavailable" }));
    let status = sent(&app, &body).await;
    assert!(
        (500..600).contains(&status),
        "GitLab is down: the job runs again, {status}"
    );
    nothing_happened(A1).await;
    for status in [404, 422] {
        gitlab().answer(&events_key(), status, json!({ "message": format!("{status}") }));
        assert_eq!(sent(&app, &body).await, 204, "{status}: ignored");
        nothing_happened(A1).await;
    }
    assert!(!read_any(TICKETS), "no file is read");
}

#[laravel::test(app = with_git)]
async fn a_payload_naming_more_files_than_the_comparison_imports_only_the_comparisons(app: Application) {
    let org = org().await;
    head_at(A2);
    // budget.py is at A2 and above jdoe's clearance: read, it would refuse the push.
    let body = push(A2, &JDOE, &[TICKETS, BUDGET]);
    verified(&body);
    let compare = format!("GET {API}/repository/compare?from={BEFORE}&to={A2}");
    let only_tickets = json!({
        "commits": [], "compare_timeout": false,
        "diffs": [{ "old_path": TICKETS, "new_path": TICKETS, "new_file": false, "deleted_file": false }],
    });
    gitlab().answer(&compare, 200, only_tickets);
    assert_eq!(sent(&app, &body).await, 204);
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);
    assert_eq!(git_link("opac_tickets").await, (TICKETS.to_owned(), A2.to_owned()));
    assert!(!read_any(BUDGET), "a path only the payload names is not read");
    assert_eq!(all_versions().await, 1);
    assert_eq!(deliver().await, 0, "no comment");
    assert!(comments_on(A2).is_empty());
}

#[laravel::test(app = with_git)]
async fn a_push_older_than_a_revert_already_seen_adds_no_version(app: Application) {
    let org = org().await;
    let id = org.author.id;
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    assert_eq!(git_seen("opac_tickets").await.as_deref(), Some(A1));
    head_at(REVERT);
    pushed(&app, &push(REVERT, &JDOE, &[TICKETS])).await;
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(1, id)],
        "the revert holds A1's text"
    );
    assert_eq!(
        git_seen("opac_tickets").await.as_deref(),
        Some(REVERT),
        "a file skipped as the latest version is seen all the same"
    );
    pushed(&app, &push(LATER, &JDOE, &[TICKETS])).await;
    assert!(
        asked().contains(&merge_base_of(LATER, REVERT)),
        "against the newest commit seen"
    );
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(1, id)],
        "LATER is an ancestor of the revert: its title change was undone"
    );
    assert_eq!(
        exported(&app, &org.reader, "opac_tickets").await,
        canonical(&recorded(TICKETS, A1))
    );
    assert_eq!(
        git_seen("opac_tickets").await.as_deref(),
        Some(REVERT),
        "a stale file is not seen"
    );
    assert_eq!(deliver().await, 0, "no comment");
}

/// Holds back GitLab's answer to one request while it lives.
struct Gate {
    fake: Arc<FakeGitLab>,
    key: String,
}

impl Gate {
    fn new(key: &str) -> Self {
        let fake = gitlab();
        fake.hold(key);
        Self {
            fake,
            key: key.to_owned(),
        }
    }

    /// Waits until the request came (at most ten seconds).
    async fn reached(&self) {
        for _ in 0..200 {
            if self.fake.seen().iter().any(|seen| seen.key == self.key) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        panic!("{} never came", self.key);
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        self.fake.release(&self.key);
    }
}

/// The push of `body` delivered by another job while `gate` holds this one; its answer.
async fn meanwhile(app: &Application, body: &Value) -> Option<u16> {
    let other = tokio::time::timeout(std::time::Duration::from_secs(10), delivered(app, body));
    other.await.ok()
}

/// The result of the import `waiting`.
async fn settled(waiting: tokio::task::JoinHandle<laravel::Result<()>>) -> laravel::Result<()> {
    tokio::time::timeout(std::time::Duration::from_secs(10), waiting)
        .await
        .expect("the import ends")
        .expect("task")
}

#[laravel::test(app = with_git)]
async fn a_newest_commit_seen_that_changed_before_the_lock_runs_the_job_again(app: Application) {
    let org = org().await;
    let id = org.author.id;
    head_at(LATER);
    pushed(&app, &push(LATER, &JDOE, &[TICKETS])).await;
    head_at(A2);
    let gate = Gate::new(&merge_base_of(A2, LATER));
    let waiting = laravel::task::spawn(import(push(A2, &JDOE, &[TICKETS])));
    gate.reached().await;
    // While A2's job waits for its stale check, another job imports REVERT.
    head_at(REVERT);
    let other = meanwhile(&app, &push(REVERT, &JDOE, &[TICKETS])).await;
    let before = asked().len();
    drop(gate);
    let result = settled(waiting).await;
    assert_eq!(other, Some(204), "the stale check is asked outside the transaction");
    assert_eq!(git_seen("opac_tickets").await.as_deref(), Some(REVERT));
    let error = result.expect_err("the newest commit seen changed: the job runs again");
    assert_eq!(error.status().as_u16(), 503, "{error}");
    assert_eq!(asked().len(), before, "no GitLab request inside the transaction");
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(2, id), (1, id)],
        "REVERT's version, not A2's"
    );
    assert_eq!(git_link("opac_tickets").await, (TICKETS.to_owned(), REVERT.to_owned()));
    assert_eq!(deliver().await, 0, "no comment");
}

/// `git_path` of pipeline `key`.
async fn linked_path(key: &str) -> Option<String> {
    let path: Option<Option<String>> = db::query!("SELECT git_path FROM bi_pipelines WHERE key = {key}")
        .scalar()
        .await
        .expect("git_path");
    path.flatten()
}

#[laravel::test(app = with_git)]
async fn a_link_made_by_another_job_before_the_lock_refuses_the_push(app: Application) {
    let org = org().await;
    let id = org.author.id;
    // The files are read in path order: opac_tickets.py is checked (not
    // linked yet) when the read of opac_loans.py waits.
    let gate = Gate::new(&format!(
        "GET {API}/repository/files/pipelines%2Fteam%2Fopac_loans.py?ref={A1}"
    ));
    let waiting = laravel::task::spawn(import(push(A1, &JDOE, &[TICKETS, LOANS])));
    gate.reached().await;
    head_at(A3);
    let other = meanwhile(&app, &push(A3, &JDOE, &[COPY])).await;
    // A1 and A3 diverged: A1 is not stale against A3, the newest commit seen.
    gitlab().answer(&merge_base_of(A1, A3), 200, json!({ "id": BEFORE }));
    drop(gate);
    let result = settled(waiting).await;
    assert_eq!(other, Some(204));
    assert_eq!(
        linked_path("opac_tickets").await.as_deref(),
        Some(COPY),
        "the other job linked opac_tickets to its copy"
    );
    result.expect("refused with a comment, not failed");
    assert_eq!(
        versions(&app, &org.reader, "opac_tickets").await,
        [(1, id)],
        "only the other job's version"
    );
    assert!(
        versions(&app, &org.reader, "opac_loans").await.is_empty(),
        "all or nothing"
    );
    deliver().await;
    let comments = comments_on(A1);
    assert_eq!(comments.len(), 1, "the comments");
    assert!(comments[0].contains(TICKETS), "the file is named: {}", comments[0]);
}

// --- Review round 5 (#424 B1) -------------------------------------------------

/// The instant `text` (RFC 3339, UTC).
fn utc(text: &str) -> laravel::time::Timestamp {
    text.parse().expect("an RFC 3339 instant")
}

/// GitLab lists the push of `body`, made at `made` (UTC), as it answers
/// `after=<day>` for each of `days`: `after` is exclusive by whole day, so
/// only a day before the push's own day lists it.
fn listed_from(body: &Value, made: &str, days: &[&str]) {
    let mut event = event_of(body);
    event["created_at"] = json!(made);
    for day in days {
        let listed = if *day < &made[..10] { json!([event]) } else { json!([]) };
        gitlab().answer(&events_after(day), 200, listed);
    }
}

/// The job runs at `clock` for jdoe's push of A1 made at `made`; it must find
/// its push event, asked from `since`, and import.
async fn verified_late(app: &Application, clock: &str, made: &str, since: &str) {
    let org = org().await;
    app.travel_to(utc(clock));
    let body = push(A1, &JDOE, &[TICKETS]);
    announce(&body);
    listed_from(
        &body,
        made,
        &["2026-12-17", "2026-12-18", "2026-12-19", "2026-12-20", "2026-12-21"],
    );
    assert_eq!(sent(app, &body).await, 204);
    let seen = asked();
    assert!(
        seen.contains(&events_after(since)),
        "the push events from three days before the job's clock {clock}: {seen:?}"
    );
    assert_eq!(
        versions(app, &org.reader, "opac_tickets").await,
        [(1, org.author.id)],
        "the push made at {made} is verified by the job at {clock}"
    );
    assert_eq!(deliver().await, 0, "no comment");
}

#[laravel::test(app = with_git)]
async fn a_push_just_before_midnight_is_verified_by_a_job_just_after_it(app: Application) {
    verified_late(&app, "2026-12-21T00:00:20Z", "2026-12-20T23:59:50.000Z", "2026-12-18").await;
}

#[laravel::test(app = with_git)]
async fn a_job_run_again_the_day_after_the_push_still_finds_its_push_event(app: Application) {
    verified_late(&app, "2026-12-22T09:30:00Z", "2026-12-20T23:59:50.000Z", "2026-12-19").await;
}

// --- Surviving mutants of the glue (#424 review 5) ----------------------------

#[laravel::test(app = with_git)]
async fn a_refused_check_names_the_file_and_that_the_account_may_not_save_it(app: Application) {
    let org = org().await;
    let viewer = person(&org.root, &[VIEW]).await;
    link(&VREADER, &viewer).await;
    let hidden = "das verknüpfte Konto darf diese Pipeline nicht speichern";
    let without_key = refused(&app, &org.reader, &VREADER, A1, &[TICKETS]).await;
    let wanted = format!("- `{TICKETS}: {hidden}`");
    assert!(
        without_key.contains(&wanted),
        "no author key: {wanted} in {without_key}"
    );
    let above = refused(&app, &org.reader, &JDOE, A2, &[BUDGET]).await;
    let wanted = format!("- `{BUDGET}: {hidden}`");
    assert!(above.contains(&wanted), "above the clearance: {wanted} in {above}");
}

/// Runs the SQL `$sql` on the test's connection (DDL rolls back with the test).
macro_rules! run_sql {
    ($sql:literal) => {
        db::query!($sql).statement().await.expect($sql)
    };
}

#[laravel::test(app = with_git)]
async fn a_database_error_while_checking_a_file_runs_the_job_again_without_a_comment(app: Application) {
    org().await;
    let body = push(A1, &JDOE, &[TICKETS]);
    announce(&body);
    // The check of the file looks the pipeline up; the import reads nothing
    // of bi_pipelines before.
    run_sql!("ALTER TABLE bi_pipelines RENAME TO bi_pipelines_away");
    let status = sent(&app, &body).await;
    run_sql!("ALTER TABLE bi_pipelines_away RENAME TO bi_pipelines");
    assert!(read_at(A1), "the file was read, its check failed");
    assert!(
        (500..600).contains(&status),
        "a database error is no refusal: the job runs again, {status}"
    );
    nothing_happened(A1).await;
}

#[laravel::test(app = with_git)]
async fn a_save_at_the_same_moment_runs_the_job_again_without_a_comment(_app: Application) {
    org().await;
    // Another save takes each version's number first: the insert's
    // `ON CONFLICT DO NOTHING` inserts nothing, far from the limits.
    run_sql!(
        "CREATE FUNCTION test_number_taken() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
           IF pg_trigger_depth() = 1 THEN
             INSERT INTO bi_pipeline_versions
               (pipeline_id, number, text, spec, sources, git_commit, created_by, saved_at)
             VALUES (NEW.pipeline_id, NEW.number, NEW.text, NEW.spec, NEW.sources, NULL, NEW.created_by, NEW.saved_at);
           END IF;
           RETURN NEW;
         END $$"
    );
    run_sql!(
        "CREATE TRIGGER test_number_taken BEFORE INSERT ON bi_pipeline_versions
         FOR EACH ROW EXECUTE FUNCTION test_number_taken()"
    );
    let result = import(push(A1, &JDOE, &[TICKETS])).await;
    run_sql!("DROP TRIGGER test_number_taken ON bi_pipeline_versions");
    let error = result.expect_err("a save at the same moment is a job error, not a refusal");
    assert_eq!(error.status().as_u16(), 503, "it runs again: {error}");
    assert!(error.to_string().contains("saved at the same moment"), "{error}");
    assert!(
        !app::bundles::bi_platform::git::at_limit("opac_tickets")
            .await
            .expect("database"),
        "far from the limits"
    );
    nothing_happened(A1).await;
}

#[laravel::test(app = with_git)]
async fn a_database_error_while_saving_stays_the_databases_error_without_a_comment(_app: Application) {
    org().await;
    run_sql!(
        "CREATE FUNCTION test_disk_full() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN RAISE EXCEPTION 'could not extend file' USING ERRCODE = 'disk_full'; END $$"
    );
    run_sql!(
        "CREATE TRIGGER test_disk_full BEFORE INSERT ON bi_pipeline_versions
         FOR EACH ROW EXECUTE FUNCTION test_disk_full()"
    );
    let result = import(push(A1, &JDOE, &[TICKETS])).await;
    run_sql!("DROP TRIGGER test_disk_full ON bi_pipeline_versions");
    let error = result.expect_err("a database error is a job error");
    assert_eq!(error.status().as_u16(), 500, "{error}");
    assert!(
        error.is::<laravel::db::sqlx::Error>(),
        "the database's own error, not one that names the file like a refusal: {error}"
    );
    nothing_happened(A1).await;
}

// --- #913: a payload is a claim, GitLab has the facts ----------------------------

/// A row of [`no_payload_field_decides_an_import`]: what is changed, and the change.
type Flip = (&'static str, fn(&mut Value));

/// Flips after which nothing may be imported: the push they claim is not
/// one GitLab knows on its default branch.
const NOT_IMPORTED: [Flip; 8] = [
    ("the payload's default branch and ref (an unmerged branch)", |body| {
        body["ref"] = json!("refs/heads/feature/neu");
        body["project"]["default_branch"] = json!("feature/neu");
    }),
    ("the ref", |body| body["ref"] = json!("refs/heads/feature/neu")),
    ("the default branch", |body| {
        body["project"]["default_branch"] = json!("feature/neu")
    }),
    ("the pushed commit", |body| body["after"] = json!(A2)),
    ("the commit before", |body| body["before"] = json!(A3)),
    ("the pusher's id (another linked author)", |body| {
        body["user_id"] = json!(VREADER.id)
    }),
    ("the project", |body| {
        body["project"]["path_with_namespace"] = json!("bi/other")
    }),
    ("the kind of event", |body| body["object_kind"] = json!("tag_push")),
];

/// Flips the import never reads: it imports exactly what GitLab says.
const IGNORED: [Flip; 5] = [
    ("the pusher's name", |body| body["user_username"] = json!(VREADER.name)),
    ("the pusher's full name", |body| {
        body["user_name"] = json!("Someone Else")
    }),
    ("the files of the commits", |body| {
        body["commits"][0]["added"] = json!([BUDGET])
    }),
    ("the project id", |body| body["project_id"] = json!(999)),
    ("the project's web address", |body| {
        body["project"]["web_url"] = json!("https://evil.example.test/bi/pipelines");
    }),
];

#[laravel::test(app = with_git)]
async fn no_payload_field_decides_an_import(app: Application) {
    let org = org().await;
    let other = person(&org.root, &[AUTHOR]).await;
    link(&VREADER, &other).await;
    let truth = push(A1, &JDOE, &[TICKETS]);
    announce(&truth);
    // GitLab also knows the unmerged branch of the first row, with its own
    // push event by jdoe: only its claim to be the default branch is false.
    let branch = json!({ "name": "feature/neu", "default": false, "commit": { "id": A1 } });
    gitlab().answer(&format!("GET {API}/repository/branches/feature%2Fneu"), 200, branch);
    for (what, flip) in NOT_IMPORTED {
        let mut body = truth.clone();
        flip(&mut body);
        if what.starts_with("the payload's default branch") {
            verified(&body);
        }
        assert_eq!(sent(&app, &body).await, 204, "{what}");
        assert_eq!(all_versions().await, 0, "{what}: nothing imported");
    }
    let asked = format!("GET {API}/repository/branches/feature%2Fneu");
    assert!(
        !gitlab().seen().iter().any(|seen| seen.key == asked),
        "a branch the payload names is never asked for"
    );
    nothing_happened(A1).await;
    for (what, flip) in IGNORED {
        let mut body = truth.clone();
        flip(&mut body);
        assert_eq!(sent(&app, &body).await, 204, "{what}");
        assert_eq!(
            versions(&app, &org.reader, "opac_tickets").await,
            [(1, org.author.id)],
            "{what}: jdoe's push as GitLab knows it"
        );
        assert_eq!(
            git_link("opac_tickets").await,
            (TICKETS.to_owned(), A1.to_owned()),
            "{what}"
        );
        assert_eq!(
            versions(&app, &org.reader, "budget").await,
            [],
            "{what}: GitLab's files only"
        );
    }
    assert_eq!(deliver().await, 0, "nothing to tell GitLab");
}

#[laravel::test(app = with_git)]
async fn the_refusal_mentions_gitlabs_author_not_the_payloads_name(app: Application) {
    let org = org().await;
    let viewer = person(&org.root, &[VIEW]).await;
    link(&VREADER, &viewer).await;
    let mut body = push(A1, &VREADER, &[TICKETS]);
    announce(&body);
    body["user_username"] = json!(JDOE.name);
    assert_eq!(sent(&app, &body).await, 204);
    assert_eq!(all_versions().await, 0, "a viewer imports nothing");
    deliver().await;
    let comments = comments_on(A1);
    assert_eq!(comments.len(), 1, "one comment");
    assert!(comments[0].starts_with("@vreader "), "GitLab's author: {}", comments[0]);
    assert!(!comments[0].contains("@jdoe"), "{}", comments[0]);
}

// --- #1003: a file name never moves a request -----------------------------------

#[laravel::test(app = with_git)]
async fn a_push_with_an_odd_file_name_is_refused_with_a_comment(app: Application) {
    org().await;
    let hostile = "pipelines/x?ref=unreviewed#.py";
    pushed(&app, &push(A1, &JDOE, &[TICKETS, hostile])).await;
    assert_eq!(all_versions().await, 0, "all or nothing");
    assert!(!read_any(TICKETS), "no file is read");
    assert!(
        !gitlab().seen().iter().any(|seen| seen.key.contains("unreviewed")),
        "the odd name never reaches GitLab"
    );
    deliver().await;
    let comments = comments_on(A1);
    assert_eq!(comments.len(), 1, "one comment");
    assert!(comments[0].contains(hostile), "the file is named: {}", comments[0]);
    assert!(comments[0].contains("A-Z a-z 0-9 . _ - /"), "{}", comments[0]);
}

#[laravel::test(app = with_git)]
async fn a_first_push_with_an_odd_file_name_is_refused_with_a_comment(app: Application) {
    org().await;
    let hostile = "pipelines/x#y.py";
    let mut body = push(A1, &JDOE, &[TICKETS, hostile]);
    body["before"] = json!(ZEROS);
    pushed(&app, &body).await;
    assert_eq!(all_versions().await, 0, "all or nothing");
    assert!(!read_any(TICKETS), "no file is read");
    assert!(
        gitlab().seen().iter().any(|seen| seen.key == tree_at(A1)),
        "the tree is listed"
    );
    deliver().await;
    let comments = comments_on(A1);
    assert_eq!(comments.len(), 1, "one comment");
    assert!(comments[0].contains(hostile), "the file is named: {}", comments[0]);
}

#[laravel::test(app = with_git)]
async fn a_push_is_ignored_when_gitlab_knows_no_default_branch_head(app: Application) {
    org().await;
    gitlab().answer(
        &format!("GET {API}/repository/branches/main"),
        404,
        json!({ "message": "404" }),
    );
    assert_eq!(delivered(&app, &push(A1, &JDOE, &[TICKETS])).await, 204);
    assert!(!read_any(TICKETS), "no file is read");
    nothing_happened(A1).await;
}

#[laravel::test(app = with_git)]
async fn a_project_gitlab_does_not_show_is_ignored_and_a_failing_one_retried(app: Application) {
    org().await;
    let body = push(A1, &JDOE, &[TICKETS]);
    gitlab().answer(&format!("GET {API}"), 503, json!({ "message": "busy" }));
    let status = delivered(&app, &body).await;
    assert!(
        (500..600).contains(&status),
        "GitLab answered 503: the job runs again, {status}"
    );
    nothing_happened(A1).await;
    gitlab().answer(
        &format!("GET {API}"),
        404,
        json!({ "message": "404 Project Not Found" }),
    );
    assert_eq!(delivered(&app, &body).await, 204, "an unknown project is ignored");
    assert!(
        !gitlab().seen().iter().any(|seen| seen.key.contains("/repository/")),
        "nothing else is asked"
    );
    nothing_happened(A1).await;
}

#[laravel::test(app = with_git)]
async fn the_transport_sends_no_request_whose_path_is_not_plain(_app: Application) {
    use app::bundles::gitlab_sync::transport::{Http, NOT_PLAIN};
    use ulb_bundle_gitlab_sync::api::{Request, Transport as _};
    let fake = gitlab();
    let token = std::fs::read_to_string(&fake.token_file).expect("token");
    let http = Http::new(&fake.url, token.trim());
    for odd in [
        "/projects/1/../2",
        "/projects/1/%2e%2E/2",
        "/projects/./1",
        "/projects//1",
        "/projects/1?ref=x",
        "/projects/1#x",
        "/projects/a b",
        "projects/1",
    ] {
        let request = Request::new(odd);
        let sent = http.send(&request).await.expect("answered here");
        assert_eq!((sent.status, &sent.body["message"]), (400, &json!(NOT_PLAIN)), "{odd}");
        let failure = ulb_bundle_gitlab_sync::api::fetch::<Value>(&http, &request)
            .await
            .expect_err("a failure");
        assert!(
            !ulb_bundle_gitlab_sync::items::worth_retrying(&failure),
            "{odd}: never retried as if GitLab were down: {failure}"
        );
    }
    assert!(fake.seen().is_empty(), "nothing reached GitLab");
    let plain = http
        .send(&Request::new(format!("/projects/{}", "bi%2Fpipelines")))
        .await;
    assert_eq!(plain.map(|answer| answer.status), Ok(200), "a plain path is sent");
}

/// Stores the clearance of the connection `gitlab`.
async fn clear_gitlab(class: &str) {
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) VALUES ('gitlab', {class}, {now}, {now})
         ON CONFLICT (kind) DO UPDATE SET cleared_up_to = EXCLUDED.cleared_up_to"
    )
    .statement()
    .await
    .unwrap();
}

/// Git sync goes through the connection `gitlab` (#369, #424): while it is
/// not cleared for the pipelines' class, a push imports nothing (the
/// webhook does not exist, a job queued before fails and runs again
/// instead of dropping the push) and a merge request waits in the outbox;
/// cleared again, both go through.
#[laravel::test(app = with_git)]
async fn git_sync_waits_while_the_gitlab_connection_is_held(app: Application) {
    let org = org().await;
    pushed(&app, &push(A1, &JDOE, &[TICKETS])).await;
    clear_gitlab("V1").await;
    let changed = recorded(TICKETS, A1).replace("title=\"OPAC tickets per day\"", "title='Gehalten'");
    let (status, body) = propose_both(&app, &org.author, "opac_tickets", &changed).await;
    assert_eq!(status, 202, "{body}");
    let branch = body["branch"].as_str().expect("branch").to_owned();
    let search = format!(
        "GET {API}/merge_requests?state=all&source_branch={}&per_page=100&page=1",
        branch.replace('/', "%2F")
    );
    gitlab().answer(&search, 200, json!([]));
    deliver().await;
    let ours = || {
        received(&format!("POST {API}/repository/commits"))
            .into_iter()
            .filter(|commit| commit["branch"] == branch.as_str())
            .count()
    };
    assert_eq!(ours(), 0, "the merge request waits");
    head_at(LATER);
    let second = push(LATER, &JDOE, &[TICKETS]);
    assert_eq!(
        delivered(&app, &second).await,
        404,
        "the webhook does not exist while held"
    );
    let queued = ulb_bundle_bi_platform::git::read_push("Push Hook", &second).expect("a push");
    let error = app::bundles::bi_platform::git::ImportPush { push: queued.clone() }
        .dispatch_sync()
        .await
        .expect_err("a queued job fails, to run again");
    assert_eq!(error.status().as_u16(), 503);
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await, [(1, org.author.id)]);
    clear_gitlab("V2").await;
    // The held entry's retry is due now (its backoff is the outbox's).
    db::query!(
        "UPDATE outbox_entries SET available_at = to_timestamp(0) WHERE kind = 'gitlab.bi-pipelines.merge-request'"
    )
    .statement()
    .await
    .unwrap();
    deliver().await;
    assert_eq!(ours(), 1, "the merge request goes out once cleared");
    app::bundles::bi_platform::git::ImportPush { push: queued }
        .dispatch_sync()
        .await
        .expect("the push imports once cleared");
    assert_eq!(versions(&app, &org.reader, "opac_tickets").await.len(), 2);
}

/// A proposal's file names its source services and what is read from them:
/// inside the platform only who is cleared for each source sees it. So it
/// goes to GitLab only while the data class of every source fits GitLab's
/// clearance (#914): refused at once on both doors, and an entry recorded
/// before a class was raised waits in the outbox without any contact.
#[laravel::test(app = with_git)]
async fn a_proposal_leaves_only_while_every_source_fits_the_gitlab_clearance(app: Application) {
    let org = org().await;
    let cleared = person(&org.root, &[AUTHOR, READ_V2]).await;
    const SECRET: &str = "component:default/personal";
    service(SECRET, "V2", &org.root).await;
    clear_gitlab("V1").await;
    let (status, body) = propose_both(&app, &cleared, "personal_new", &file("personal_new", SECRET)).await;
    assert_eq!(status, 409, "{body}");
    assert!(body.to_string().contains(SECRET), "the reason names the source: {body}");
    let waiting = async || {
        db::query!("SELECT * FROM outbox_entries WHERE kind = 'gitlab.bi-pipelines.merge-request' ORDER BY id")
            .select_as::<app::outbox::OutboxEntry>()
            .await
            .unwrap()
    };
    assert_eq!(waiting().await.len(), 0, "nothing recorded");

    // Proposed while the source fits; its class is raised before delivery.
    clear_gitlab("V2").await;
    let input = json!({ "key": "personal_new", "file": file("personal_new", SECRET) });
    let (status, body) = rest(&app, &cleared, PROPOSE, input).await;
    assert_eq!(status, 202, "{body}");
    let branch = body["branch"].as_str().expect("branch").to_owned();
    service(SECRET, "V3", &org.root).await;
    let contacts = || gitlab().seen().len();
    let before = contacts();
    deliver().await;
    assert_eq!(contacts(), before, "no contact with GitLab while held");
    let held = waiting().await;
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].status, "pending");
    let reason = held[0].last_error.clone().unwrap_or_default();
    assert!(reason.contains(SECRET), "the entry names the source: {reason}");

    // Back within the clearance, the same entry goes out.
    service(SECRET, "V2", &org.root).await;
    gitlab().answer(
        &format!(
            "GET {API}/merge_requests?state=all&source_branch={}&per_page=100&page=1",
            branch.replace('/', "%2F")
        ),
        200,
        json!([]),
    );
    db::query!(
        "UPDATE outbox_entries SET available_at = to_timestamp(0) WHERE kind = 'gitlab.bi-pipelines.merge-request'"
    )
    .statement()
    .await
    .unwrap();
    deliver().await;
    let commits = received(&format!("POST {API}/repository/commits"));
    assert_eq!(
        commits
            .iter()
            .filter(|commit| commit["branch"] == branch.as_str())
            .count(),
        1,
        "the merge request goes out once the class fits"
    );
}
