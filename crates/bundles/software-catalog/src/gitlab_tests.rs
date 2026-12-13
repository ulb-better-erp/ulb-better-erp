use std::future::Future;
use std::pin::pin;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use ulb_bundle_gitlab_sync::api::{Failure, Request, Response, Transport};

use super::*;
use crate::read_file;

/// Recorded answers by `METHOD target`, and the targets asked so far.
struct Recorded {
    answers: Vec<(String, Response)>,
    seen: Mutex<Vec<String>>,
}

impl Recorded {
    fn new(answers: Vec<(String, Response)>) -> Self {
        Self {
            answers,
            seen: Mutex::new(Vec::new()),
        }
    }

    /// The cassette `recorded/catalog.json` of this crate.
    fn cassette() -> Self {
        let path = format!("{}/recorded/catalog.json", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap();
        let cassette: Value = serde_json::from_str(&text).unwrap();
        let answers = cassette["interactions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|interaction| {
                let response = Response {
                    status: u16::try_from(interaction["status"].as_u64().unwrap()).unwrap(),
                    next_page: Response::next_page_of(interaction["next_page"].as_str()),
                    body: interaction["body"].clone(),
                };
                (format!("GET {}", interaction["target"].as_str().unwrap()), response)
            })
            .collect();
        Self::new(answers)
    }

    fn with(mut self, target: &str, status: u16, body: Value) -> Self {
        let response = Response {
            status,
            next_page: None,
            body,
        };
        self.answers.insert(0, (format!("GET {target}"), response));
        self
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl Transport for Recorded {
    fn send(&self, request: &Request) -> impl Future<Output = Result<Response, String>> + Send {
        let key = request.key();
        self.seen.lock().unwrap().push(key.clone());
        let answer = self
            .answers
            .iter()
            .find(|(recorded, _)| *recorded == key)
            .map(|(_, response)| response.clone())
            .ok_or_else(|| format!("no recorded answer for {key}"));
        std::future::ready(answer)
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

const VALID: &str = "5f1c3a0b9d7e2468ac13579bdf02468ace13579b";
const BROKEN: &str = "0a1b2c3d4e5f60718293a4b5c6d7e8f901234567";

fn tree_of(project: u64) -> String {
    format!("GET /api/v4/projects/{project}/repository/tree?per_page=100&page=1")
}

fn refs(read: &FileRead) -> Vec<String> {
    read.entities
        .iter()
        .map(|entity| entity.reference.to_string())
        .collect()
}

#[test]
fn three_projects_give_entities_a_problem_and_nothing() {
    let recorded = Recorded::cassette();
    let Outcome::Read { blob, read } = block_on(read_project(&recorded, 101, None)).unwrap() else {
        panic!("project 101 holds a valid file");
    };
    assert_eq!(blob, VALID);
    assert_eq!(
        refs(&read),
        [
            "component:default/portal",
            "system:default/auftritt",
            "resource:default/portal-db"
        ]
    );
    assert_eq!(read.problems.len(), 1, "{:?}", read.problems);
    assert_eq!(read.problems[0].0, 4, "the fourth document is refused");

    let broken = block_on(read_project(&recorded, 102, None)).unwrap();
    let Outcome::Broken { blob, problem } = broken else {
        panic!("project 102 holds no YAML: {broken:?}");
    };
    assert_eq!(blob, BROKEN);
    assert!(problem.contains("line"), "{problem}");

    assert_eq!(
        block_on(read_project(&recorded, 103, None)).unwrap(),
        Outcome::Missing,
        "a directory and another file of a similar name are no catalog file"
    );
    assert_eq!(
        block_on(read_project(&recorded, 104, None)).unwrap(),
        Outcome::Missing,
        "an empty repository"
    );
    assert_eq!(
        recorded.seen(),
        [
            tree_of(101),
            format!("GET /api/v4/projects/101/repository/blobs/{VALID}"),
            tree_of(102),
            format!("GET /api/v4/projects/102/repository/blobs/{BROKEN}"),
            tree_of(103),
            tree_of(104),
        ]
    );
}

#[test]
fn an_unchanged_file_costs_one_request_and_is_not_parsed() {
    let recorded = Recorded::cassette();
    assert_eq!(
        block_on(read_project(&recorded, 101, Some(VALID))).unwrap(),
        Outcome::Unchanged
    );
    assert_eq!(
        block_on(read_project(&recorded, 102, Some(BROKEN))).unwrap(),
        Outcome::Unchanged
    );
    assert_eq!(recorded.seen(), [tree_of(101), tree_of(102)]);
    // Another known blob: read again.
    assert!(matches!(
        block_on(read_project(&recorded, 101, Some(BROKEN))).unwrap(),
        Outcome::Read { .. }
    ));
}

#[test]
fn failures_of_gitlab_are_no_outcome() {
    let recorded = Recorded::cassette()
        .with("/api/v4/projects/7/repository/tree?per_page=100&page=1", 403, json!({}))
        .with("/api/v4/projects/8/repository/tree?per_page=100&page=1", 500, json!({}))
        .with(
            "/api/v4/projects/9/repository/tree?per_page=100&page=1",
            200,
            json!({ "not": "a list" }),
        );
    assert_eq!(block_on(read_project(&recorded, 7, None)), Err(Failure::Refused(403)));
    assert_eq!(block_on(read_project(&recorded, 8, None)), Err(Failure::Status(500)));
    assert!(matches!(
        block_on(read_project(&recorded, 9, None)),
        Err(Failure::Invalid(_))
    ));
    assert!(matches!(
        block_on(read_project(&recorded, 6, None)),
        Err(Failure::Unreachable(_))
    ));
}

fn tree_with(id: &str) -> Value {
    json!([{ "id": id, "name": FILE_NAME, "type": "blob", "path": FILE_NAME, "mode": "100644" }])
}

#[test]
fn only_a_git_object_id_goes_into_the_blob_request() {
    for id in [
        "../../../users",
        "5f1c3a0b9d7e2468ac13579bdf02468ace13579",
        "",
        "g".repeat(40).as_str(),
    ] {
        let recorded = Recorded::new(Vec::new()).with(
            "/api/v4/projects/5/repository/tree?per_page=100&page=1",
            200,
            tree_with(id),
        );
        let result = block_on(read_project(&recorded, 5, None));
        assert!(
            matches!(&result, Err(Failure::Invalid(problem)) if problem.contains("no blob id")),
            "{id}: {result:?}"
        );
        assert_eq!(recorded.seen().len(), 1, "{id}: no second request");
    }
}

#[test]
fn object_ids_are_sha1_or_sha256_in_hex() {
    assert!(is_object_id(VALID));
    assert!(is_object_id(&"ab".repeat(32)), "SHA-256");
    assert!(is_object_id(&VALID.to_uppercase()));
    assert!(!is_object_id(&"a".repeat(41)));
    assert!(!is_object_id(&"a".repeat(39)));
}

/// The outcome of project 5 whose file is the blob `body`.
fn outcome_of(body: Value) -> Outcome {
    let recorded = Recorded::new(Vec::new())
        .with(
            "/api/v4/projects/5/repository/tree?per_page=100&page=1",
            200,
            tree_with(VALID),
        )
        .with(&format!("/api/v4/projects/5/repository/blobs/{VALID}"), 200, body);
    block_on(read_project(&recorded, 5, None)).unwrap()
}

fn blob_of(text: &[u8]) -> Value {
    json!({ "size": text.len(), "encoding": "base64", "content": STANDARD.encode(text), "sha": VALID })
}

fn problem_of(outcome: Outcome) -> String {
    match outcome {
        Outcome::Broken { blob, problem } => {
            assert_eq!(blob, VALID);
            problem
        }
        other => panic!("not broken: {other:?}"),
    }
}

#[test]
fn a_blob_is_checked_before_it_is_read() {
    let large = MAX_BYTES + 1;
    let said_large = json!({ "size": large, "encoding": "base64", "content": "", "sha": VALID });
    assert_eq!(problem_of(outcome_of(said_large)), YamlError::TooLarge.to_string());
    let mut lying = blob_of(&vec![b'#'; large]);
    lying["size"] = json!(10);
    assert_eq!(
        problem_of(outcome_of(lying)),
        YamlError::TooLarge.to_string(),
        "size checked after decoding too"
    );
    let exactly = blob_of(&vec![b'#'; MAX_BYTES]);
    assert!(
        matches!(outcome_of(exactly), Outcome::Read { .. }),
        "the limit itself is allowed"
    );
    let text = json!({ "size": 4, "encoding": "text", "content": "a: b", "sha": VALID });
    assert!(problem_of(outcome_of(text)).contains("not base64"));
    let garbage = json!({ "size": 4, "encoding": "base64", "content": "!!!!", "sha": VALID });
    assert_eq!(problem_of(outcome_of(garbage)), "GitLab sent no base64");
    assert_eq!(
        problem_of(outcome_of(blob_of(&[0xff, 0xfe, 0x00]))),
        "the file is not UTF-8 text"
    );
}

#[test]
fn a_blob_of_another_shape_is_a_failure() {
    let recorded = Recorded::new(Vec::new())
        .with(
            "/api/v4/projects/5/repository/tree?per_page=100&page=1",
            200,
            tree_with(VALID),
        )
        .with(
            &format!("/api/v4/projects/5/repository/blobs/{VALID}"),
            200,
            json!({ "size": 1 }),
        );
    assert!(matches!(
        block_on(read_project(&recorded, 5, None)),
        Err(Failure::Invalid(_))
    ));
}

#[test]
fn base64_with_line_breaks_is_read() {
    let text =
        "apiVersion: backstage.io/v1alpha1\nkind: Group\nmetadata:\n  name: web\nspec:\n  type: team\n  children: []\n";
    let encoded = STANDARD.encode(text);
    let (head, tail) = encoded.split_at(20);
    let body =
        json!({ "size": text.len(), "encoding": "base64", "content": format!("{head}\n{tail}\n"), "sha": VALID });
    let Outcome::Read { read, .. } = outcome_of(body) else {
        panic!("line breaks are allowed in base64");
    };
    assert_eq!(refs(&read), ["group:default/web"]);
}

#[test]
fn a_file_without_one_accepted_document_is_broken() {
    let refused = "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: a\n";
    let problem = problem_of(outcome_of(blob_of(refused.as_bytes())));
    assert!(
        problem.starts_with("no document accepted; document 1: spec"),
        "{problem}"
    );
    let Outcome::Read { read, .. } = outcome_of(blob_of(b"# nothing yet\n")) else {
        panic!("an empty file is read: it holds nothing");
    };
    assert_eq!(read, read_file("").unwrap());
}

fn entity(text: &str) -> Entity {
    read_file(text).unwrap().entities.remove(0)
}

fn annotations(entity: &Entity) -> Value {
    entity.document["metadata"]["annotations"].clone()
}

#[test]
fn locations_are_annotated_as_backstage_does() {
    let mut plain = entity(
        "kind: Group\napiVersion: backstage.io/v1alpha1\nmetadata: {name: web}\nspec: {type: team, children: []}\n",
    );
    annotate(&mut plain, "https://git.example.test/ulb/it/web/portal/");
    assert_eq!(
        annotations(&plain),
        json!({
            "backstage.io/managed-by-location": "url:https://git.example.test/ulb/it/web/portal/-/blob/HEAD/catalog-info.yaml",
            "backstage.io/managed-by-origin-location": "url:https://git.example.test/ulb/it/web/portal/-/blob/HEAD/catalog-info.yaml",
            "backstage.io/view-url": "https://git.example.test/ulb/it/web/portal/-/blob/HEAD/catalog-info.yaml",
            "backstage.io/edit-url": "https://git.example.test/ulb/it/web/portal/-/edit/HEAD/catalog-info.yaml",
            "backstage.io/source-location": "url:https://git.example.test/ulb/it/web/portal/-/tree/HEAD/",
        })
    );
    let mut own = entity(
        "kind: Group\napiVersion: backstage.io/v1alpha1\nmetadata:\n  name: web\n  annotations:\n    \
         backstage.io/source-location: url:https://elsewhere.example.test/x\n    \
         backstage.io/managed-by-location: url:https://forged.example.test/\n    team: web\nspec: {type: team, children: []}\n",
    );
    annotate(&mut own, "https://git.example.test/p");
    let own = annotations(&own);
    assert_eq!(
        own["backstage.io/source-location"], "url:https://elsewhere.example.test/x",
        "the file's own wins"
    );
    assert_eq!(
        own["backstage.io/managed-by-location"], "url:https://git.example.test/p/-/blob/HEAD/catalog-info.yaml",
        "where it was read is never the file's say"
    );
    assert_eq!(own["team"], "web");
    let mut untouched = plain.clone();
    let before = untouched.clone();
    annotate(&mut untouched, "javascript:alert(1)");
    assert_eq!(untouched, before, "no annotation from a URL that is no web URL");
}

#[test]
fn sources_and_requests_are_named_alike() {
    assert_eq!(source_of(101), "gitlab:101");
    assert!(source_of(7).starts_with(SOURCE_PREFIX));
    assert_eq!(tree(3).key(), "GET /api/v4/projects/3/repository/tree");
    assert_eq!(
        blob(3, VALID).key(),
        format!("GET /api/v4/projects/3/repository/blobs/{VALID}")
    );
}
