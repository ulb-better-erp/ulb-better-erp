//! Tests of the Git sync's pure rules (#424, PIPE-13): which pushes import,
//! which paths are pipelines, the requests to GitLab, the refusal note, and
//! the merge request of a proposal against the recorded answers of
//! `recorded/git_sync.json`.

use std::future::Future;
use std::pin::pin;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use ulb_bundle_gitlab_sync::api::{Failure, Method, Request, Response, Transport};

use super::*;

const PROJECT: &str = "bi/pipelines";
const BEFORE: &str = "0a14993621c79c41b0facc2961cb877d661615f3";
const AFTER: &str = "512ca493fb5531e888f566c7a91760e780b36b67";
const ZEROS: &str = "0000000000000000000000000000000000000000";
const API: &str = "/api/v4/projects/bi%2Fpipelines";

// --- A recorded GitLab -------------------------------------------------------

/// Recorded answers by `METHOD target`, the requests and write bodies seen.
struct Recorded {
    answers: Vec<(String, Response)>,
    seen: Mutex<Vec<String>>,
    bodies: Mutex<Vec<(String, Value)>>,
}

fn response(status: u16, body: Value) -> Response {
    Response {
        status,
        next_page: None,
        body,
    }
}

impl Recorded {
    /// The cassette `recorded/git_sync.json` of this crate.
    fn cassette() -> Self {
        let path = format!("{}/recorded/git_sync.json", env!("CARGO_MANIFEST_DIR"));
        let cassette: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let answers = cassette["interactions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|interaction| {
                let method = interaction["method"].as_str().unwrap_or("GET");
                let key = format!("{method} {}", interaction["target"].as_str().unwrap());
                let status = u16::try_from(interaction["status"].as_u64().unwrap()).unwrap();
                (key, response(status, interaction["body"].clone()))
            })
            .collect();
        Self {
            answers,
            seen: Mutex::new(Vec::new()),
            bodies: Mutex::new(Vec::new()),
        }
    }

    /// Answers `key` (such as `GET /api/v4/projects/1`) first.
    fn answer(mut self, key: &str, status: u16, body: Value) -> Self {
        self.answers.insert(0, (key.to_owned(), response(status, body)));
        self
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }

    fn body_of(&self, key: &str) -> Value {
        let bodies = self.bodies.lock().unwrap();
        let (_, body) = bodies
            .iter()
            .find(|(seen, _)| seen == key)
            .unwrap_or_else(|| panic!("no {key}"));
        body.clone()
    }

    /// The recorded body of `key`.
    fn recorded(&self, key: &str) -> Value {
        let (_, found) = self.answers.iter().find(|(recorded, _)| recorded == key).unwrap();
        found.body.clone()
    }
}

impl Transport for Recorded {
    fn send(&self, request: &Request) -> impl Future<Output = Result<Response, String>> + Send {
        let key = request.key();
        self.seen.lock().unwrap().push(key.clone());
        if let Some(body) = &request.body {
            self.bodies.lock().unwrap().push((key.clone(), body.clone()));
        }
        let answer = self.answers.iter().find(|(recorded, _)| *recorded == key).map_or_else(
            || response(404, json!({ "message": "404 Not Found" })),
            |(_, found)| found.clone(),
        );
        std::future::ready(Ok(answer))
    }
}

/// Polls a future that the recorded transport makes ready at once.
fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
    }
}

// --- Paths -------------------------------------------------------------------

const PIPELINE_PATHS: [&str; 4] = [
    "pipelines/opac_tickets.py",
    "pipelines/team/opac_loans.py",
    "pipelines/a/b/c.py",
    "pipelines/x.py",
];

const OTHER_PATHS: [&str; 13] = [
    "README.md",
    "pipelines/.py",
    "opac_tickets.py",
    "pipelines/opac_tickets.txt",
    "pipelines/opac_tickets.py.bak",
    "pipelines/",
    "other/pipelines/opac_tickets.py",
    "Pipelines/opac_tickets.py",
    "pipelines/../secrets.py",
    "pipelines/a/../../b.py",
    "pipelines/..",
    "/pipelines/x.py",
    "",
];

#[test]
fn only_python_files_below_the_directory_are_pipelines() {
    assert_eq!(DIRECTORY, "pipelines/");
    for path in PIPELINE_PATHS {
        assert!(is_pipeline_path(path), "{path}");
    }
    for path in OTHER_PATHS {
        assert!(!is_pipeline_path(path), "{path}");
    }
}

#[test]
fn a_pipeline_path_has_at_most_200_bytes() {
    let at_most = format!("pipelines/{}.py", "a".repeat(200 - "pipelines/.py".len()));
    assert_eq!(at_most.len(), 200);
    assert!(is_pipeline_path(&at_most));
    let longer = format!("pipelines/{}.py", "a".repeat(201 - "pipelines/.py".len()));
    assert!(!is_pipeline_path(&longer));
}

// --- Push hooks --------------------------------------------------------------

/// A push hook as GitLab sends it (fields the platform does not read included).
const PUSH_HOOK: &str = r#"{
  "object_kind": "push",
  "event_name": "push",
  "before": "0a14993621c79c41b0facc2961cb877d661615f3",
  "after": "512ca493fb5531e888f566c7a91760e780b36b67",
  "ref": "refs/heads/main",
  "ref_protected": true,
  "checkout_sha": "512ca493fb5531e888f566c7a91760e780b36b67",
  "message": null,
  "user_id": 41,
  "user_name": "Jane Doe",
  "user_username": "jdoe",
  "user_email": "",
  "user_avatar": "https://git.example.test/uploads/-/system/user/avatar/41/avatar.png",
  "project_id": 201,
  "project": {
    "id": 201,
    "name": "pipelines",
    "description": "BI-Pipelines der Plattform",
    "web_url": "https://git.example.test/bi/pipelines",
    "avatar_url": null,
    "git_ssh_url": "git@git.example.test:bi/pipelines.git",
    "git_http_url": "https://git.example.test/bi/pipelines.git",
    "namespace": "bi",
    "visibility_level": 10,
    "path_with_namespace": "bi/pipelines",
    "default_branch": "main",
    "ci_config_path": null,
    "homepage": "https://git.example.test/bi/pipelines",
    "url": "git@git.example.test:bi/pipelines.git",
    "ssh_url": "git@git.example.test:bi/pipelines.git",
    "http_url": "https://git.example.test/bi/pipelines.git"
  },
  "commits": [
    {
      "id": "e6698902db2df8964db82cc6646159b6e45e3ecc",
      "message": "Ausleihen und Entwurf\n",
      "title": "Ausleihen und Entwurf",
      "timestamp": "2026-12-20T08:55:00+01:00",
      "url": "https://git.example.test/bi/pipelines/-/commit/e6698902db2df8964db82cc6646159b6e45e3ecc",
      "author": { "name": "Jane Doe", "email": "jdoe@example.test" },
      "added": ["pipelines/draft.py", "pipelines/team/opac_loans.py", "README.md"],
      "modified": ["pipelines/opac_tickets.py"],
      "removed": ["pipelines/old_report.py"]
    },
    {
      "id": "512ca493fb5531e888f566c7a91760e780b36b67",
      "message": "Entwurf verworfen\n",
      "title": "Entwurf verworfen",
      "timestamp": "2026-12-20T09:00:00+01:00",
      "url": "https://git.example.test/bi/pipelines/-/commit/512ca493fb5531e888f566c7a91760e780b36b67",
      "author": { "name": "Jane Doe", "email": "jdoe@example.test" },
      "added": ["pipelines/old_report.py"],
      "modified": ["pipelines/opac_tickets.py", "docs/index.md"],
      "removed": ["pipelines/draft.py"]
    }
  ],
  "total_commits_count": 2,
  "push_options": {},
  "repository": {
    "name": "pipelines",
    "url": "git@git.example.test:bi/pipelines.git",
    "description": "BI-Pipelines der Plattform",
    "homepage": "https://git.example.test/bi/pipelines",
    "git_http_url": "https://git.example.test/bi/pipelines.git",
    "git_ssh_url": "git@git.example.test:bi/pipelines.git",
    "visibility_level": 10
  }
}"#;

fn hook() -> Value {
    serde_json::from_str(PUSH_HOOK).unwrap()
}

fn hook_with(change: impl FnOnce(&mut Value)) -> Value {
    let mut body = hook();
    change(&mut body);
    body
}

fn push() -> Push {
    read_push("Push Hook", &hook()).expect("a push")
}

/// What the platform keeps of [`PUSH_HOOK`]: no list of paths, the
/// changes come from GitLab's comparison (#424 review 4, F2).
const PUSH_READ: &str = r#"{
  "project": "bi/pipelines",
  "branch": "main",
  "default_branch": "main",
  "before": "0a14993621c79c41b0facc2961cb877d661615f3",
  "after": "512ca493fb5531e888f566c7a91760e780b36b67",
  "user_id": 41,
  "username": "jdoe"
}"#;

#[test]
fn a_push_hook_is_read() {
    let read = serde_json::to_value(push()).unwrap();
    let wanted: Value = serde_json::from_str(PUSH_READ).unwrap();
    assert_eq!(
        read, wanted,
        "the payload's commits and their count are not kept: GitLab is asked for the changes"
    );
}

#[test]
fn a_push_is_read_without_its_commit_list() {
    let bare = hook_with(|body| {
        let body = body.as_object_mut().unwrap();
        body.remove("commits");
        body.remove("total_commits_count");
    });
    assert_eq!(read_push("Push Hook", &bare), Some(push()), "the list is not read");
    let odd = hook_with(|body| {
        body["commits"] = json!("no list");
        body["total_commits_count"] = json!(-1);
    });
    assert_eq!(read_push("Push Hook", &odd), Some(push()));
}

#[test]
fn only_branch_pushes_are_read() {
    assert_eq!(read_push("Tag Push Hook", &hook()), None);
    assert_eq!(read_push("Merge Request Hook", &hook()), None);
    assert_eq!(read_push("push hook", &hook()), None, "the event header is exact");
    let tag = hook_with(|body| {
        body["object_kind"] = json!("tag_push");
        body["ref"] = json!("refs/tags/v1.0");
    });
    assert_eq!(read_push("Tag Push Hook", &tag), None);
    assert_eq!(read_push("Push Hook", &tag), None);
    let tag_ref = hook_with(|body| body["ref"] = json!("refs/tags/v1.0"));
    assert_eq!(read_push("Push Hook", &tag_ref), None, "a tag ref is no branch");
    let other_kind = hook_with(|body| body["object_kind"] = json!("merge_request"));
    assert_eq!(read_push("Push Hook", &other_kind), None);
    let no_project = hook_with(|body| body["project"] = Value::Null);
    assert_eq!(read_push("Push Hook", &no_project), None);
    assert_eq!(read_push("Push Hook", &json!({})), None);
}

#[test]
fn a_push_needs_the_pushers_user_id() {
    assert_eq!(LINK_SOURCE, "gitlab-user");
    assert!(ulb_core::events::check_link(LINK_SOURCE, "41").is_ok());
    let without = hook_with(|body| {
        body.as_object_mut().unwrap().remove("user_id");
    });
    assert_eq!(read_push("Push Hook", &without), None, "the name alone names no one");
    for id in [json!("41"), json!(-41), json!(4.5), Value::Null] {
        let odd = hook_with(|body| body["user_id"] = id.clone());
        assert_eq!(read_push("Push Hook", &odd), None, "{id}");
    }
    let big = hook_with(|body| body["user_id"] = json!(u64::MAX));
    assert_eq!(read_push("Push Hook", &big).unwrap().user_id, u64::MAX);
}

/// Values of `before` or `after` that are no commit SHA (#424 fix 2).
const NO_SHAS: [&str; 9] = [
    "",
    "main",
    "refs/heads/main",
    "../../../projects/1",
    "512ca493fb5531e888f566c7a91760e780b36b67/../x",
    "512CA493FB5531E888F566C7A91760E780B36B67",
    "512ca493fb5531e888f566c7a91760e780b36b6",
    "512ca493fb5531e888f566c7a91760e780b36b677",
    "512ca493fb5531e888f566c7a91760e780b36b6z",
];

#[test]
fn a_push_names_its_commits_by_hex_shas_only() {
    for odd in NO_SHAS {
        let after = hook_with(|body| body["after"] = json!(odd));
        assert_eq!(read_push("Push Hook", &after), None, "after {odd:?}");
        let before = hook_with(|body| body["before"] = json!(odd));
        assert_eq!(read_push("Push Hook", &before), None, "before {odd:?}");
    }
    let sha256 = "a".repeat(64);
    let long = hook_with(|body| body["after"] = json!(sha256));
    assert_eq!(
        read_push("Push Hook", &long).unwrap().after,
        sha256,
        "SHA-256 repositories"
    );
    let new_branch = hook_with(|body| body["before"] = json!(ZEROS));
    assert_eq!(read_push("Push Hook", &new_branch).unwrap().before, ZEROS);
    assert!(read_push("Push Hook", &hook_with(|body| body["before"] = json!(65))).is_none());
}

#[test]
fn a_branch_name_keeps_its_slashes() {
    let feature = hook_with(|body| body["ref"] = json!("refs/heads/feature/neu"));
    assert_eq!(read_push("Push Hook", &feature).unwrap().branch, "feature/neu");
}

#[test]
fn only_the_default_branch_of_the_configured_project_imports() {
    let push = push();
    assert!(imports(&push, PROJECT));
    assert!(imports(&push, "BI/Pipelines"), "GitLab paths compare without case");
    assert!(!imports(&push, "bi/other"));
    assert!(!imports(&push, "bi/pipelines-old"));
    assert!(!imports(&push, ""));
    let other_branch = Push {
        branch: "feature/neu".to_owned(),
        ..push.clone()
    };
    assert!(!imports(&other_branch, PROJECT));
    let deleted = Push {
        after: ZEROS.to_owned(),
        ..push.clone()
    };
    assert!(!imports(&deleted, PROJECT), "a deleted branch imports nothing");
    let renamed_default = Push {
        default_branch: "develop".to_owned(),
        ..push
    };
    assert!(!imports(&renamed_default, PROJECT));
}

#[test]
fn a_push_serialises_for_the_queued_job() {
    let push = push();
    let json = serde_json::to_value(&push).unwrap();
    assert_eq!(serde_json::from_value::<Push>(json).unwrap(), push);
}

// --- Requests ----------------------------------------------------------------

#[test]
fn the_requests_address_the_project_by_its_path() {
    let compared = compare(PROJECT, BEFORE, AFTER);
    assert_eq!(compared.method, Method::Get);
    assert_eq!(
        compared.key(),
        format!("GET {API}/repository/compare?from={BEFORE}&to={AFTER}")
    );
    let read = file(PROJECT, "pipelines/team/opac_loans.py", AFTER);
    assert_eq!(
        read.key(),
        format!("GET {API}/repository/files/pipelines%2Fteam%2Fopac_loans.py?ref={AFTER}")
    );
    assert_eq!(
        file(PROJECT, "pipelines/opac_tickets.py", "main").key(),
        format!("GET {API}/repository/files/pipelines%2Fopac_tickets.py?ref=main")
    );
    let note = comment(PROJECT, AFTER, "Nichts importiert.");
    assert_eq!(note.key(), format!("POST {API}/repository/commits/{AFTER}/comments"));
    assert_eq!(note.body, Some(json!({ "note": "Nichts importiert." })));
}

const HEAD: &str = "9c2e4f6a8b0d1c3e5f7a9b1d3f5e7c9a1b3d5f70";

#[test]
fn the_merge_base_asks_whether_a_commit_is_on_the_branch() {
    let base = merge_base(PROJECT, AFTER, HEAD);
    assert_eq!(base.method, Method::Get);
    assert_eq!(base.body, None);
    assert_eq!(
        base.key(),
        format!("GET {API}/repository/merge_base?refs[]={AFTER}&refs[]={HEAD}")
    );
    let recorded = Recorded::cassette();
    let found = recorded.recorded(&merge_base(PROJECT, BEFORE, AFTER).key());
    assert_eq!(found["id"], BEFORE, "an ancestor is its own merge base with the head");
}

#[test]
fn a_sha_or_ref_in_a_request_path_is_encoded() {
    let note = comment(PROJECT, "../../../projects/1/x", "n");
    assert_eq!(
        note.key(),
        format!("POST {API}/repository/commits/..%2F..%2F..%2Fprojects%2F1%2Fx/comments")
    );
    let base = merge_base(PROJECT, "a&refs[]=b", "c d");
    assert!(
        base.key()
            .ends_with("merge_base?refs[]=a%26refs%5B%5D%3Db&refs[]=c%20d"),
        "{}",
        base.key()
    );
    assert!(
        file(PROJECT, "pipelines/x.py", "main&ref=x")
            .key()
            .ends_with("?ref=main%26ref%3Dx"),
        "the reference is a query value"
    );
}

#[test]
fn a_comparison_lists_the_pipeline_files_it_keeps() {
    let recorded = Recorded::cassette();
    let body = recorded.recorded(&compare(PROJECT, BEFORE, AFTER).key());
    assert_eq!(
        changed_in_compare(&body),
        ["pipelines/opac_tickets.py", "pipelines/team/opac_loans.py"],
        "README.md is no pipeline, old_report.py was deleted"
    );
    let renamed = json!({ "diffs": [
        { "old_path": "pipelines/b.py", "new_path": "pipelines/a.py", "renamed_file": true, "deleted_file": false },
        { "old_path": "pipelines/a.py", "new_path": "pipelines/a.py", "deleted_file": false },
        { "old_path": "x", "new_path": "pipelines/../x.py", "deleted_file": false },
    ] });
    assert_eq!(changed_in_compare(&renamed), ["pipelines/a.py"]);
    assert_eq!(changed_in_compare(&json!({})), Vec::<String>::new());
}

fn blob(content: &str) -> Value {
    json!({ "file_path": "pipelines/x.py", "encoding": "base64", "content": content })
}

#[test]
fn a_file_answer_gives_its_text() {
    let recorded = Recorded::cassette();
    let body = recorded.recorded(&file(PROJECT, "pipelines/opac_tickets.py", AFTER).key());
    let text = content_of(&body).unwrap();
    assert!(text.starts_with("\"\"\"Tickets of the OPAC"), "{text}");
    assert_eq!(content_of(&blob(&STANDARD.encode("ä\n"))).unwrap(), "ä\n");
}

#[test]
fn a_file_answer_that_is_no_text_is_refused() {
    assert!(content_of(&blob("not base64!")).is_err());
    assert!(
        content_of(&blob(&STANDARD.encode([0xff_u8, 0xfe, 0x00]))).is_err(),
        "no UTF-8"
    );
    let plain = json!({ "encoding": "text", "content": "pipeline()" });
    assert!(content_of(&plain).is_err(), "only base64");
    assert!(content_of(&json!({ "encoding": "base64" })).is_err(), "no content");
    assert!(content_of(&json!([])).is_err());
}

#[test]
fn a_file_answer_is_at_most_the_pipeline_limit() {
    let most = "#".repeat(crate::pipeline::MAX_BYTES);
    assert_eq!(content_of(&blob(&STANDARD.encode(&most))).unwrap().len(), most.len());
    let over = "#".repeat(crate::pipeline::MAX_BYTES + 1);
    assert!(content_of(&blob(&STANDARD.encode(over))).is_err());
}

// --- The refusal note --------------------------------------------------------

fn problems(count: usize) -> Vec<String> {
    (1..=count).map(|n| format!("pipelines/p{n}.py: Fehler {n}")).collect()
}

fn bullets(note: &str) -> Vec<&str> {
    note.lines().filter(|line| line.starts_with("- ")).collect()
}

#[test]
fn a_refusal_mentions_the_pusher_and_lists_each_problem() {
    let listed = vec![
        "pipelines/budget.py: keine Freigabe für V2".to_owned(),
        "kein verknüpftes Konto".to_owned(),
    ];
    let note = refusal_note("jdoe", &listed);
    assert!(note.starts_with("@jdoe "), "the note");
    assert!(
        note.to_lowercase().contains("importiert"),
        "German: nothing imported: the note"
    );
    assert_eq!(bullets(&note).len(), 2, "the note");
    for problem in &listed {
        assert!(note.contains(problem.as_str()), "the note");
    }
    for name in ["j.doe-2_x", "a".repeat(255).as_str()] {
        assert!(refusal_note(name, &listed).starts_with(&format!("@{name} ")), "{name}");
    }
}

#[test]
fn a_user_name_that_could_mention_others_is_not_written() {
    let long = "a".repeat(256);
    for name in ["", "jdoe @all", "@all", "jdoe\n@all", "j doe", "jdö", long.as_str()] {
        let note = refusal_note(name, &problems(1));
        assert!(!note.contains('@'), "the name: the note");
    }
}

#[test]
fn a_refusal_lists_at_most_20_problems_of_300_characters() {
    let note = refusal_note("jdoe", &problems(25));
    assert_eq!(bullets(&note).len(), 20, "the note");
    let long = vec![format!("pipelines/x.py: {}", "x".repeat(1000))];
    let note = refusal_note("jdoe", &long);
    let bullet = bullets(&note)[0];
    let inner = bullet
        .strip_prefix("- `")
        .and_then(|rest| rest.strip_suffix('`'))
        .unwrap_or_else(|| panic!("a cut problem is still code: {bullet}"));
    assert!(inner.chars().count() <= 300, "{bullet}");
    assert!(note.chars().count() < 1000 + 300, "the problem is cut");
}

/// Problems and their bullets: inline code, backticks replaced, so no
/// mention, reference, image or markdown of a problem's text renders
/// (#424 fix 5).
const AS_CODE: [(&str, &str); 8] = [
    ("pipelines/a.py: siehe #12", "- `pipelines/a.py: siehe #12`"),
    ("pipelines/a.py: wie !4 und ~x", "- `pipelines/a.py: wie !4 und ~x`"),
    ("pipelines/a.py: ![x](http://e)", "- `pipelines/a.py: ![x](http://e)`"),
    ("pipelines/a.py: grp/p#3", "- `pipelines/a.py: grp/p#3`"),
    (
        "pipelines/a.py: **fett** <img src=x>",
        "- `pipelines/a.py: **fett** <img src=x>`",
    ),
    ("pipelines/a.py: a `b` c", "- `pipelines/a.py: a 'b' c`"),
    ("pipelines/a.py: ``` raus ```", "- `pipelines/a.py: ''' raus '''`"),
    ("pipelines/a.py: zwei\nZeilen", "- `pipelines/a.py: zwei Zeilen`"),
];

#[test]
fn each_problem_is_written_as_inline_code() {
    for (problem, bullet) in AS_CODE {
        let note = refusal_note("jdoe", &[problem.to_owned()]);
        assert!(
            note.starts_with("@jdoe "),
            "the pusher's mention stays outside: the note"
        );
        assert_eq!(bullets(&note), [bullet], "{problem:?}");
    }
}

#[test]
fn a_mention_in_a_problem_stays_inside_code() {
    let note = refusal_note("jdoe", &["pipelines/a.py: @all `@root`".to_owned()]);
    let bullet = bullets(&note)[0];
    let inner = bullet.strip_prefix("- `").and_then(|rest| rest.strip_suffix('`'));
    assert!(inner.is_some_and(|inner| !inner.contains('`')), "{bullet}");
    assert_eq!(note.matches("@jdoe").count(), 1, "the note");
    assert!(!note.lines().any(|line| line.starts_with("@all")), "the note");
}

// --- Proposals ---------------------------------------------------------------

const ID: &str = "0123456789abcdef";
const BRANCH_KEY: &str =
    "GET /api/v4/projects/bi%2Fpipelines/repository/branches/ulb%2Fpipeline-opac_tickets-0123456789abcdef";
const SEARCH: &str = "GET /api/v4/projects/bi%2Fpipelines/merge_requests?state=all&source_branch=ulb%2Fpipeline-opac_tickets-0123456789abcdef&per_page=100&page=1";
const COMMIT: &str = "POST /api/v4/projects/bi%2Fpipelines/repository/commits";
const OPEN: &str = "POST /api/v4/projects/bi%2Fpipelines/merge_requests";
const PROJECT_KEY: &str = "GET /api/v4/projects/bi%2Fpipelines";

fn proposal() -> Proposal {
    Proposal {
        id: ID.to_owned(),
        project: PROJECT.to_owned(),
        path: "pipelines/opac_tickets.py".to_owned(),
        key: "opac_tickets".to_owned(),
        file: "\"\"\"Changed.\"\"\"\n".to_owned(),
        author: "Jane Doe <jdoe@example.test>".to_owned(),
    }
}

#[test]
fn a_proposal_has_its_branch_and_marker() {
    assert_eq!(branch_name(&proposal()), "ulb/pipeline-opac_tickets-0123456789abcdef");
    assert_eq!(marker(ID), "<!-- ulb:PIPE-0123456789abcdef -->");
}

fn check_commit(recorded: &Recorded, action: &str) {
    let commit = recorded.body_of(COMMIT);
    assert_eq!(commit["branch"], "ulb/pipeline-opac_tickets-0123456789abcdef");
    assert_eq!(commit["start_branch"], "main", "from the default branch");
    let actions = commit["actions"].as_array().unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0]["action"], action);
    assert_eq!(actions[0]["file_path"], "pipelines/opac_tickets.py");
    assert_eq!(actions[0]["content"], proposal().file);
    assert!(commit["commit_message"].as_str().is_some_and(|text| !text.is_empty()));
}

fn check_open(recorded: &Recorded) {
    let open = recorded.body_of(OPEN);
    assert_eq!(open["source_branch"], "ulb/pipeline-opac_tickets-0123456789abcdef");
    assert_eq!(open["target_branch"], "main");
    assert_eq!(open["title"], "Pipeline opac_tickets ändern");
    assert_eq!(open["remove_source_branch"], true);
    let text = open["description"].as_str().unwrap();
    assert!(text.contains("Jane Doe <jdoe@example.test>"), "{text}");
    assert!(text.contains("Review"), "review decides: {text}");
    assert!(text.trim_end().ends_with(&marker(ID)), "{text}");
}

#[test]
fn a_proposal_becomes_branch_commit_and_merge_request() {
    let recorded = Recorded::cassette();
    let request = block_on(ensure(&recorded, &proposal())).unwrap();
    assert_eq!((request.iid, request.state.as_str()), (7, "opened"));
    assert_eq!(
        request.web_url,
        "https://git.example.test/bi/pipelines/-/merge_requests/7"
    );
    check_commit(&recorded, "update");
    check_open(&recorded);
    assert!(
        !recorded
            .seen()
            .iter()
            .any(|key| key.starts_with("PUT") || key.ends_with("/merge")),
        "the platform never merges"
    );
}

#[test]
fn a_new_pipeline_file_is_created() {
    let main_file = format!("GET {API}/repository/files/pipelines%2Fopac_tickets.py?ref=main");
    let recorded = Recorded::cassette().answer(&main_file, 404, json!({ "message": "404 File Not Found" }));
    block_on(ensure(&recorded, &proposal())).unwrap();
    check_commit(&recorded, "create");
}

#[test]
fn a_repeated_delivery_makes_nothing_twice() {
    let merged = json!([
        { "iid": 1, "web_url": "u", "state": "opened", "description": "anderer" },
        { "iid": 5, "web_url": "w", "state": "merged", "description": format!("Text\n\n{}", marker(ID)) },
    ]);
    let found = Recorded::cassette().answer(SEARCH, 200, merged);
    let request = block_on(ensure(&found, &proposal())).unwrap();
    assert_eq!((request.iid, request.state.as_str()), (5, "merged"), "any state");
    assert_eq!(found.seen(), [SEARCH]);

    let branch_made = Recorded::cassette().answer(BRANCH_KEY, 200, json!({ "name": branch_name(&proposal()) }));
    block_on(ensure(&branch_made, &proposal())).unwrap();
    let seen = branch_made.seen();
    assert!(!seen.iter().any(|key| key == COMMIT), "{seen:?}");
    assert_eq!(seen.last().map(String::as_str), Some(OPEN));
}

#[test]
fn what_gitlab_refuses_is_a_failure() {
    let no_default = Recorded::cassette().answer(PROJECT_KEY, 200, json!({ "id": 201, "default_branch": null }));
    assert!(matches!(
        block_on(ensure(&no_default, &proposal())),
        Err(Failure::Invalid(_))
    ));
    let busy = Recorded::cassette().answer(COMMIT, 500, json!({ "message": "500" }));
    assert_eq!(block_on(ensure(&busy, &proposal())).unwrap_err(), Failure::Status(500));
    let refused = Recorded::cassette().answer(OPEN, 403, json!({ "message": "403 Forbidden" }));
    assert_eq!(
        block_on(ensure(&refused, &proposal())).unwrap_err(),
        Failure::Refused(403)
    );
}

// --- The cassette's files ----------------------------------------------------

fn recorded_text(path: &str, reference: &str) -> String {
    let recorded = Recorded::cassette();
    let target = format!(
        "GET {API}/repository/files/{}?ref={reference}",
        path.replace('/', "%2F")
    );
    let body = recorded.recorded(&target);
    assert_eq!(body["encoding"], "base64");
    let bytes = STANDARD.decode(body["content"].as_str().unwrap()).unwrap();
    String::from_utf8(bytes).unwrap()
}

/// The cassette's files are what the feature tests need: two canonical
/// pipelines and one that parses but is written differently (PIPE-13.3).
#[test]
fn the_cassette_holds_canonical_and_non_canonical_files() {
    let canonical = [
        ("pipelines/opac_tickets.py", AFTER, "opac_tickets"),
        (
            "pipelines/budget.py",
            "68a01230473f74b29ba544714815b993e11dd197",
            "budget_report",
        ),
    ];
    for (path, reference, key) in canonical {
        let text = recorded_text(path, reference);
        let spec = crate::pipeline::parse(&text).unwrap_or_else(|problems| panic!("{path}: {problems:?}"));
        assert_eq!(spec.key, key);
        assert_eq!(crate::pipeline::write(&spec), text, "{path} is canonical");
    }
    let text = recorded_text("pipelines/team/opac_loans.py", AFTER);
    let spec = crate::pipeline::parse(&text).unwrap_or_else(|problems| panic!("{problems:?}"));
    assert_eq!(crate::pipeline::validate(&spec), Ok(()));
    assert_eq!(spec.key, "opac_loans");
    assert_ne!(crate::pipeline::write(&spec), text, "written by hand, not canonical");
    assert_eq!(crate::pipeline_sources(&spec), ["component:default/opac"]);
}

/// The files of the review's fixes: a V1 file of a key the tests hide from
/// its author, and a linked path whose key changed (#424 fixes 4 and 7).
#[test]
fn the_cassette_holds_a_hidden_key_and_a_changed_key() {
    let cases = [
        ("pipelines/probe.py", HEAD, "hidden"),
        (
            "pipelines/opac_tickets.py",
            "d4e6f8a0b2c4d6e8f0a2b4c6d8e0f2a4b6c8d0e2",
            "opac_renamed",
        ),
    ];
    for (path, reference, key) in cases {
        let text = recorded_text(path, reference);
        let spec = crate::pipeline::parse(&text).unwrap_or_else(|problems| panic!("{path}: {problems:?}"));
        assert_eq!(spec.key, key);
        assert_eq!(crate::pipeline::write(&spec), text, "{path} is canonical");
        assert_eq!(
            crate::pipeline_sources(&spec),
            ["component:default/opac"],
            "V1 in the tests"
        );
    }
}

// --- Review round 2 of #424 --------------------------------------------------

/// A later head of `main` whose parent is [`AFTER`] (cassette).
const LATER: &str = "c3a5e7f9b1d3f5a7c9e1b3d5f7a9c1e3b5d7f9a1";

#[test]
fn the_shortest_pipeline_path_has_a_name() {
    assert!(!is_pipeline_path("pipelines/.py"), "no name before the extension");
    assert!(is_pipeline_path("pipelines/a.py"));
    assert!(!is_pipeline_path("pipelines/py"));
}

#[test]
fn the_head_of_a_branch_is_its_commit() {
    let recorded = Recorded::cassette();
    let main = recorded.recorded(&branch(PROJECT, "main").key());
    assert_eq!(head_of(&main), Some(AFTER));
    assert_eq!(head_of(&json!({ "commit": { "id": LATER } })), Some(LATER));
    assert_eq!(head_of(&json!({ "name": "main" })), None, "no commit");
    assert_eq!(head_of(&json!({ "commit": { "id": 7 } })), None, "no text");
}

#[test]
fn a_commit_is_an_ancestor_only_when_it_is_the_merge_base() {
    let recorded = Recorded::cassette();
    let base = recorded.recorded(&merge_base(PROJECT, AFTER, LATER).key());
    assert!(is_ancestor(&base, AFTER), "the head's parent");
    assert!(!is_ancestor(&base, LATER), "the head is no ancestor of its parent");
    assert!(!is_ancestor(&json!({}), AFTER));
}

#[test]
fn the_tree_lists_the_directory_at_a_commit() {
    let request = tree(PROJECT, AFTER);
    assert_eq!(request.method, Method::Get);
    assert_eq!(request.body, None);
    assert_eq!(
        request.key(),
        format!("GET {API}/repository/tree?path=pipelines&recursive=true&ref={AFTER}")
    );
    assert!(
        tree(PROJECT, "main&ref=x").key().ends_with("&ref=main%26ref%3Dx"),
        "the reference is a query value"
    );
}

#[test]
fn a_tree_gives_its_pipeline_files() {
    let recorded = Recorded::cassette();
    let listed = recorded.recorded(&tree(PROJECT, AFTER).page(1).key());
    let items = listed.as_array().unwrap();
    assert_eq!(
        paths_in_tree(items),
        ["pipelines/opac_tickets.py", "pipelines/team/opac_loans.py"],
        "README.md and the directory team are no pipelines"
    );
    let odd = [
        json!({ "type": "tree", "path": "pipelines/dir.py" }),
        json!({ "type": "blob", "path": "pipelines/b.py" }),
        json!({ "type": "blob", "path": "pipelines/a.py" }),
        json!({ "type": "blob", "path": "pipelines/a.py" }),
        json!({ "type": "blob", "path": "pipelines/../c.py" }),
        json!({ "type": "commit", "path": "pipelines/sub.py" }),
        json!({ "path": "pipelines/untyped.py" }),
    ];
    assert_eq!(paths_in_tree(&odd), ["pipelines/a.py", "pipelines/b.py"]);
    assert_eq!(paths_in_tree(&[]), Vec::<String>::new());
}

/// The base64 of the largest pipeline file: its length is the bound the
/// encoded content is checked against before decoding, less four.
fn largest_encoded() -> String {
    let encoded = STANDARD.encode("#".repeat(crate::pipeline::MAX_BYTES));
    assert_eq!(encoded.len(), crate::pipeline::MAX_BYTES.div_ceil(3) * 4);
    encoded
}

#[test]
fn the_encoded_content_is_bounded_before_decoding() {
    let at_bound = format!("{}\n\n\n\n", largest_encoded());
    assert_eq!(
        content_of(&blob(&at_bound)).unwrap().len(),
        crate::pipeline::MAX_BYTES,
        "four line breaks more are still read"
    );
    let over = format!("{}\n\n\n\n\n", largest_encoded());
    assert!(
        content_of(&blob(&over)).is_err(),
        "one more byte is refused before decoding"
    );
}

/// The inner text of the only bullet of a note.
fn only_bullet(note: &str) -> String {
    let listed = bullets(note);
    assert_eq!(listed.len(), 1, "the note");
    listed[0]
        .strip_prefix("- `")
        .and_then(|rest| rest.strip_suffix('`'))
        .unwrap_or_else(|| panic!("no code: the note"))
        .to_owned()
}

#[test]
fn a_problem_of_exactly_300_characters_is_kept_whole() {
    let exact = "ä".repeat(300);
    assert_eq!(only_bullet(&refusal_note("jdoe", std::slice::from_ref(&exact))), exact);
    let longer = format!("{exact}b");
    let cut = only_bullet(&refusal_note("jdoe", &[longer]));
    assert_eq!(cut, format!("{}…", "ä".repeat(299)), "299 characters and the ellipsis");
    assert_eq!(cut.chars().count(), 300);
}

#[test]
fn twenty_problems_are_listed_whole_and_a_21st_is_counted() {
    let twenty = refusal_note("jdoe", &problems(20));
    assert_eq!(bullets(&twenty).len(), 20, "the twenty");
    assert!(!twenty.contains("weitere"), "the twenty");
    let more = refusal_note("jdoe", &problems(21));
    assert_eq!(bullets(&more).len(), 20, "the more");
    assert!(more.contains("\n\n… und 1 weitere Probleme."), "the more");
    assert!(!more.contains("p21.py"), "the more");
    let many = refusal_note("jdoe", &problems(25));
    assert!(many.contains("… und 5 weitere Probleme."), "the many");
}

#[test]
fn the_lock_of_a_pipeline_is_named_by_its_key() {
    assert_eq!(LOCK_CLASS, 424);
    assert_eq!(
        lock_key("opac_tickets"),
        lock_key("opac_tickets"),
        "the same every time"
    );
    let keys = ["opac_tickets", "opac_loans", "budget_report", "hidden", "a", "b", ""];
    let locks: std::collections::BTreeSet<i32> = keys.iter().map(|key| lock_key(key)).collect();
    assert_eq!(locks.len(), keys.len(), "different keys, different locks: {locks:?}");
}

// --- Review round 3 of #424 --------------------------------------------------

/// Comparisons GitLab cut or sent without a list (D4), each with a pipeline
/// file in what it did list.
const CUT_COMPARISONS: [(&str, &str); 6] = [
    (
        "timed out",
        r#"{ "compare_timeout": true, "diffs": [ { "new_path": "pipelines/a.py", "deleted_file": false } ] }"#,
    ),
    (
        "overflow",
        r#"{ "overflow": true, "diffs": [ { "new_path": "pipelines/a.py", "deleted_file": false } ] }"#,
    ),
    ("both", r#"{ "compare_timeout": true, "overflow": true, "diffs": [] }"#),
    ("no diffs", r#"{ "commits": [], "compare_timeout": false }"#),
    ("diffs not a list", r#"{ "diffs": { "new_path": "pipelines/a.py" } }"#),
    ("diffs null", r#"{ "diffs": null, "overflow": false }"#),
];

/// Comparisons that list every change.
const WHOLE_COMPARISONS: [(&str, &str); 2] = [
    (
        "flags false",
        r#"{ "compare_timeout": false, "overflow": false, "diffs": [ { "new_path": "pipelines/a.py" } ] }"#,
    ),
    ("no flags", r#"{ "diffs": [] }"#),
];

#[test]
fn a_cut_or_missing_diff_list_is_no_complete_comparison() {
    for (what, body) in CUT_COMPARISONS {
        let body: Value = serde_json::from_str(body).unwrap();
        assert!(!compare_is_complete(&body), "{what}");
    }
    for (what, body) in WHOLE_COMPARISONS {
        let body: Value = serde_json::from_str(body).unwrap();
        assert!(compare_is_complete(&body), "{what}");
    }
}

#[test]
fn the_recorded_comparison_is_complete() {
    let recorded = Recorded::cassette();
    let body = recorded.recorded(&compare(PROJECT, BEFORE, AFTER).key());
    assert!(compare_is_complete(&body), "the body");
    assert!(!compare_is_complete(&json!({})), "an empty answer");
    assert!(!compare_is_complete(&json!([])), "no object");
}

/// Two keys whose [`lock_key`] is the same (FNV-1a folds into 32 bits).
const SHARED_LOCK: [&str; 2] = ["mqgnyuot", "gpiwzhpy"];

#[test]
fn the_locks_of_a_push_are_taken_in_the_order_of_their_ids_once_each() {
    assert_eq!(
        lock_key(SHARED_LOCK[0]),
        lock_key(SHARED_LOCK[1]),
        "the fixture shares a lock"
    );
    let keys = [
        "opac_tickets",
        "hidden",
        "opac_loans",
        "opac_tickets",
        SHARED_LOCK[0],
        SHARED_LOCK[1],
    ];
    assert_eq!(
        lock_ids(keys),
        [-632_246_800, -166_137_543, 4_163_934, 108_116_891],
        "sorted by the lock id, not by the key; each id once"
    );
    let ids = lock_ids(keys);
    assert!(ids.windows(2).all(|pair| pair[0] < pair[1]), "{ids:?}");
    let in_key_order: Vec<i32> = std::collections::BTreeSet::from(keys)
        .into_iter()
        .map(lock_key)
        .collect();
    assert_ne!(in_key_order, ids, "the order of the keys is not the order of the locks");
    assert_eq!(lock_ids(["opac_loans"]), [lock_key("opac_loans")]);
    assert_eq!(lock_ids([]), Vec::<i32>::new());
}

// --- Review round 4 of #424 --------------------------------------------------

/// The push event of [`PUSH_HOOK`] as GitLab's events API lists it.
const EVENT: &str = r#"{
  "id": 5101,
  "project_id": 201,
  "action_name": "pushed to",
  "target_id": null,
  "target_iid": null,
  "target_type": null,
  "author_id": 41,
  "target_title": null,
  "created_at": "2026-12-20T08:00:05.000Z",
  "author": { "id": 41, "username": "jdoe", "name": "Jane Doe", "state": "active" },
  "author_username": "jdoe",
  "push_data": {
    "commit_count": 2,
    "action": "pushed",
    "ref_type": "branch",
    "commit_from": "0a14993621c79c41b0facc2961cb877d661615f3",
    "commit_to": "512ca493fb5531e888f566c7a91760e780b36b67",
    "ref": "main",
    "commit_title": "Entwurf verworfen",
    "ref_count": null
  }
}"#;

fn event() -> Value {
    serde_json::from_str(EVENT).unwrap()
}

/// [`EVENT`] with the JSON `value` at `pointer`.
fn event_with(pointer: &str, value: &str) -> Value {
    let mut event = event();
    *event.pointer_mut(pointer).unwrap() = serde_json::from_str(value).unwrap();
    event
}

/// Events that do not prove the push of [`PUSH_HOOK`]: `(what, pointer, JSON value)`.
const NOT_THE_PUSH: [(&str, &str, &str); 12] = [
    ("another author", "/author_id", "42"),
    ("the author id as text", "/author_id", r#""41""#),
    ("no author id", "/author_id", "null"),
    ("the full ref", "/push_data/ref", r#""refs/heads/main""#),
    ("another branch", "/push_data/ref", r#""develop""#),
    ("a tag", "/push_data/ref_type", r#""tag""#),
    (
        "another commit",
        "/push_data/commit_to",
        r#""c3a5e7f9b1d3f5a7c9e1b3d5f7a9c1e3b5d7f9a1""#,
    ),
    ("no commit", "/push_data/commit_to", "null"),
    (
        "another start",
        "/push_data/commit_from",
        r#""c3a5e7f9b1d3f5a7c9e1b3d5f7a9c1e3b5d7f9a1""#,
    ),
    (
        "a new branch, but the push has a before",
        "/push_data/commit_from",
        "null",
    ),
    (
        "the start in upper case",
        "/push_data/commit_from",
        r#""0A14993621C79C41B0FACC2961CB877D661615F3""#,
    ),
    ("no push data", "/push_data", "null"),
];

#[test]
fn a_push_is_verified_only_by_its_own_event() {
    assert!(is_verified_push(&[event()], &push()), "the matching event");
    for (what, pointer, value) in NOT_THE_PUSH {
        let other = event_with(pointer, value);
        assert!(!is_verified_push(&[other], &push()), "{what}");
    }
    assert!(!is_verified_push(&[], &push()), "no event");
    assert!(!is_verified_push(&[json!({})], &push()), "no shape");
    let others = [
        event_with("/author_id", "42"),
        event_with("/push_data/ref_type", r#""tag""#),
    ];
    assert!(!is_verified_push(&others, &push()));
    let among = [others[0].clone(), others[1].clone(), event()];
    assert!(is_verified_push(&among, &push()), "any event of the list");
}

#[test]
fn a_new_branch_is_verified_by_an_event_without_a_start() {
    let first = Push {
        before: ZEROS.to_owned(),
        ..push()
    };
    let new_branch = event_with("/push_data/commit_from", "null");
    assert!(
        is_verified_push(&[new_branch], &first),
        "GitLab sends null for commit_from"
    );
    assert!(
        !is_verified_push(&[event()], &first),
        "an event with a start is no push of a new branch"
    );
}

#[test]
fn the_event_names_the_default_branch_of_the_push() {
    let develop = Push {
        branch: "develop".to_owned(),
        default_branch: "develop".to_owned(),
        ..push()
    };
    let on_develop = event_with("/push_data/ref", r#""develop""#);
    assert!(is_verified_push(std::slice::from_ref(&on_develop), &develop));
    assert!(
        !is_verified_push(&[event()], &develop),
        "main is not the default branch"
    );
    assert!(!is_verified_push(&[on_develop], &push()));
}

#[test]
fn the_push_events_are_asked_after_a_day() {
    let request = push_events(PROJECT, "2026-12-19");
    assert_eq!(request.method, Method::Get);
    assert_eq!(request.body, None);
    assert_eq!(
        request.key(),
        format!("GET {API}/events?action=pushed&after=2026-12-19")
    );
    assert_eq!(
        request.page(1).key(),
        format!("GET {API}/events?action=pushed&after=2026-12-19&per_page=100&page=1")
    );
    assert!(
        push_events(PROJECT, "2026-12-19&action=x")
            .key()
            .ends_with("after=2026-12-19%26action%3Dx"),
        "the day is a query value"
    );
    assert_eq!(
        push_events("Bi/Pipelines", "2026-12-19").key(),
        "GET /api/v4/projects/Bi%2FPipelines/events?action=pushed&after=2026-12-19"
    );
}

/// The recorded push events after `day`.
fn recorded_events(day: &str) -> Vec<Value> {
    let recorded = Recorded::cassette();
    let body = recorded.recorded(&push_events(PROJECT, day).page(1).key());
    body.as_array().unwrap().clone()
}

#[test]
fn the_recorded_events_verify_only_the_pushes_they_hold() {
    let day = recorded_events("2026-12-19");
    assert!(is_verified_push(&day, &push()), "jdoe's push to main");
    let by_vreader = Push {
        user_id: 42,
        username: "vreader".to_owned(),
        ..push()
    };
    assert!(!is_verified_push(&day, &by_vreader), "vreader pushed another commit");
    let later = Push {
        before: AFTER.to_owned(),
        after: LATER.to_owned(),
        ..by_vreader
    };
    assert!(is_verified_push(&day, &later), "vreader's own push");
    let without: Vec<Value> = day.into_iter().filter(|event| event["id"] != 5101).collect();
    assert!(
        !is_verified_push(&without, &push()),
        "jdoe's tag and feature branch at the same commit prove nothing"
    );
    let none = recorded_events("2026-12-20");
    assert_eq!(none, Vec::<Value>::new());
    assert!(!is_verified_push(&none, &push()));
}

/// A commit of `main` after [`LATER`] that sets `pipelines/opac_tickets.py`
/// back to its text at [`AFTER`] (cassette, #424 review 4, F1).
const REVERT: &str = "b2d4f6a8c0e2b4d6f8a0c2e4b6d8f0a2c4e6b8d0";

#[test]
fn the_cassette_holds_a_revert_of_the_first_push() {
    assert_eq!(
        recorded_text("pipelines/opac_tickets.py", REVERT),
        recorded_text("pipelines/opac_tickets.py", AFTER)
    );
    assert_ne!(
        recorded_text("pipelines/opac_tickets.py", LATER),
        recorded_text("pipelines/opac_tickets.py", AFTER)
    );
    let recorded = Recorded::cassette();
    let base = recorded.recorded(&merge_base(PROJECT, LATER, REVERT).key());
    assert!(is_ancestor(&base, LATER), "LATER is an ancestor of the revert");
    let base = recorded.recorded(&merge_base(PROJECT, REVERT, AFTER).key());
    assert!(is_ancestor(&base, AFTER), "the first push is an ancestor of the revert");
    let base = recorded.recorded(&merge_base(PROJECT, REVERT, REVERT).key());
    assert!(is_ancestor(&base, REVERT), "the revert is a head of main");
}

// --- #913: every fact of the import comes from GitLab --------------------------

#[test]
fn gitlabs_default_branch_replaces_the_payloads() {
    let gitlab = json!({ "id": 201, "default_branch": "main" });
    let claimed = |branch: &str| Push {
        branch: branch.to_owned(),
        default_branch: branch.to_owned(),
        ..push()
    };
    let taken = on_default_branch(&claimed("main"), PROJECT, &gitlab).expect("a push to main");
    assert_eq!(taken.default_branch, "main");
    assert_eq!(
        on_default_branch(&claimed("feature/neu"), PROJECT, &gitlab),
        None,
        "the payload calls its branch the default one"
    );
    let wrong_claim = Push {
        default_branch: "develop".to_owned(),
        ..push()
    };
    assert_eq!(
        on_default_branch(&wrong_claim, PROJECT, &gitlab).map(|push| push.default_branch),
        Some("main".to_owned()),
        "GitLab's name wins over the claim"
    );
    for project in [
        json!({}),
        json!({ "default_branch": null }),
        json!({ "default_branch": 7 }),
    ] {
        assert_eq!(on_default_branch(&push(), PROJECT, &project), None, "{project}");
    }
    assert_eq!(
        on_default_branch(&push(), "bi/other", &gitlab),
        None,
        "another project still imports nothing"
    );
    assert_eq!(project(PROJECT).key(), format!("GET {API}"));
}

#[test]
fn confirmed_facts_come_from_the_event() {
    let mut claimed = push();
    claimed.username = "someone_else".to_owned();
    let confirmed = confirm(&[event()], &claimed).expect("the matching event");
    let facts = confirmed.push();
    assert_eq!(facts.username, "jdoe", "the name is the event's, not the payload's");
    assert_eq!(facts.user_id, 41);
    assert_eq!((facts.branch.as_str(), facts.default_branch.as_str()), ("main", "main"));
    assert_eq!((facts.before.as_str(), facts.after.as_str()), (BEFORE, AFTER));
    assert_eq!(facts.project, PROJECT);
}

#[test]
fn a_confirmed_name_and_start_fall_back_to_the_events_other_fields() {
    let claimed = push();
    let mut only_author = event();
    only_author.as_object_mut().unwrap().remove("author_username");
    let confirmed = confirm(&[only_author.clone()], &claimed).expect("still the push");
    assert_eq!(confirmed.push().username, "jdoe", "the nested author's name");
    only_author.as_object_mut().unwrap().remove("author");
    let confirmed = confirm(&[only_author], &claimed).expect("still the push");
    assert_eq!(confirmed.push().username, "", "no name: no mention");

    let first = Push {
        before: ZEROS.to_owned(),
        ..push()
    };
    let new_branch = event_with("/push_data/commit_from", "null");
    let confirmed = confirm(&[new_branch], &first).expect("a new branch");
    assert_eq!(confirmed.push().before, ZEROS, "no start: all zeros");
}

#[test]
fn no_other_event_confirms_a_push() {
    for (what, pointer, value) in NOT_THE_PUSH {
        assert_eq!(confirm(&[event_with(pointer, value)], &push()), None, "{what}");
    }
}

// --- #1003: a name never moves a request ---------------------------------------

/// Names that would move a request elsewhere if a byte of them passed
/// unencoded: query, fragment, escapes, dot segments, controls, non-ASCII.
const HOSTILE: [&str; 16] = [
    "x?ref=unreviewed",
    "x#.py",
    "x%2Fy",
    "a b",
    "..%2F..%2Fx",
    "..",
    ".",
    "a\\b",
    "a\0b",
    "a\r\nb",
    "a;b",
    "a@b",
    "&ref=x",
    "ä",
    "a+b",
    "%",
];

/// Whether `target` asks exactly for `path` (a request's path) with the
/// query names `names`: one `?` at most, no `#`, nothing else in between.
fn declares(target: &str, path: &str, names: &[&str]) -> bool {
    let (head, query) = target.split_once('?').unwrap_or((target, ""));
    let sent: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| pair.split_once('=').map_or(pair, |(name, _)| name))
        .collect();
    !target.contains('#') && head == format!("/api/v4{path}") && sent == names
}

#[test]
fn every_request_builder_yields_the_url_it_declares() {
    for name in HOSTILE {
        let builders = [
            (project(name), vec![]),
            (branch(PROJECT, name), vec![]),
            (file(PROJECT, name, AFTER), vec!["ref"]),
            (file(PROJECT, "pipelines/x.py", name), vec!["ref"]),
            (comment(PROJECT, name, "n"), vec![]),
            (compare(PROJECT, name, name), vec!["from", "to"]),
            (tree(PROJECT, name), vec!["path", "recursive", "ref"]),
            (merge_base(PROJECT, name, name), vec!["refs[]", "refs[]"]),
            (push_events(PROJECT, name), vec!["action", "after"]),
            (api::group(name), vec![]),
        ];
        for (request, names) in builders {
            let target = request.target();
            assert!(declares(&target, &request.path, &names), "{name:?}: {target}");
            let dots = name.trim_matches('/').split('/').any(|part| matches!(part, "." | ".."));
            assert!(
                api::path_is_plain(&request.path) || dots,
                "{name:?}: only a dot segment is left for the transport to refuse: {}",
                request.path
            );
        }
    }
}

#[test]
fn a_pipeline_path_uses_a_plain_character_set() {
    for byte in 0..=u8::MAX {
        let path = format!("pipelines/a{}b.py", String::from_utf8_lossy(&[byte]));
        let plain = byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'/');
        assert_eq!(is_pipeline_path(&path), plain, "byte {byte:#04x}: {path:?}");
    }
    for path in [
        "pipelines//a.py",
        "pipelines/./a.py",
        "pipelines/../a.py",
        "pipelines/a/./b.py",
    ] {
        assert!(!is_pipeline_path(path), "{path}");
    }
    assert!(is_pipeline_path("pipelines/team-1/opac_loans.v2.py"));
}

#[test]
fn a_pipeline_file_name_cannot_move_the_read_to_another_ref() {
    let hostile = "pipelines/x?ref=unreviewed-branch#.py";
    let compared = json!({ "diffs": [
        { "new_path": hostile, "deleted_file": false },
        { "new_path": "pipelines/ok.py", "deleted_file": false },
        { "new_path": "pipelines/gone?.py", "deleted_file": true },
        { "new_path": "pipelines/README.md", "deleted_file": false },
    ] });
    assert_eq!(changed_in_compare(&compared), ["pipelines/ok.py"]);
    assert_eq!(
        odd_in_compare(&compared),
        [hostile],
        "named, so the push is refused aloud"
    );
    let tree = [
        json!({ "type": "blob", "path": hostile }),
        json!({ "type": "tree", "path": "pipelines/odd dir.py" }),
        json!({ "type": "blob", "path": "pipelines/ok.py" }),
    ];
    assert_eq!(odd_in_tree(&tree), [hostile]);
    let long = format!("pipelines/{}.py", "a".repeat(200));
    let skipped = json!({ "diffs": [
        { "new_path": "pipelines/x.PY", "deleted_file": false },
        { "new_path": "pipelines/.py", "deleted_file": false },
        { "new_path": long, "deleted_file": false },
        { "new_path": "other/x?.py", "deleted_file": false },
    ] });
    assert_eq!(
        (odd_in_compare(&skipped), changed_in_compare(&skipped)),
        (Vec::new(), Vec::new()),
        "no pipeline, but no odd name either: skipped as before"
    );
    assert_eq!(odd_in_compare(&json!({})), Vec::<String>::new());
    let read = file(PROJECT, hostile, AFTER);
    assert!(
        read.target().ends_with(&format!(
            "/files/pipelines%2Fx%3Fref%3Dunreviewed-branch%23.py?ref={AFTER}"
        )),
        "{}",
        read.target()
    );
}
