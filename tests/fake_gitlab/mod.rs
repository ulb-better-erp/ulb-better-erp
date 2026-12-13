//! A fake GitLab for the feature tests of bundle gitlab-sync (#18, #19): an
//! HTTP server that replays the recorded answers of
//! `crates/bundles/gitlab-sync/recorded/<name>.json`, the same the crate's
//! contract tests use, so CI needs no live GitLab. It answers `401` to a
//! request without the token of its token file and records every request
//! (method and target, token, body). A test can add answers while it runs
//! ([`FakeGitLab::answer`]): ids such as a work item's number are known
//! only then, since the database's sequences keep counting between tests.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

/// One request as the fake saw it.
#[derive(Debug, Clone)]
pub struct Seen {
    /// Method and target, such as `GET /api/v4/metadata`.
    pub key: String,
    /// The `PRIVATE-TOKEN` header.
    pub token: Option<String>,
    /// The JSON body, `Null` for none.
    pub body: Value,
}

/// A running fake GitLab.
#[derive(Debug)]
pub struct FakeGitLab {
    pub url: String,
    pub token_file: String,
    pub token: String,
    /// The secret token GitLab's webhooks send to the platform (#20).
    pub webhook_token: String,
    pub webhook_token_file: String,
    seen: Arc<Mutex<Vec<Seen>>>,
    answers: Arc<Mutex<Answers>>,
}

type Answers = BTreeMap<String, (u16, Option<String>, Value)>;

/// The cassette `name` of gitlab-sync, or the file `name` when it names a
/// path (such as another bundle's cassette).
fn cassette(name: &str) -> Answers {
    let path = if name.ends_with(".json") {
        name.to_owned()
    } else {
        format!("crates/bundles/gitlab-sync/recorded/{name}.json")
    };
    let text = std::fs::read_to_string(&path).expect("cassette");
    let cassette: Value = serde_json::from_str(&text).expect("cassette json");
    cassette["interactions"]
        .as_array()
        .expect("interactions")
        .iter()
        .map(|interaction| {
            let next = interaction["next_page"].as_str().map(str::to_owned);
            let key = format!(
                "{} {}",
                interaction["method"].as_str().unwrap_or("GET"),
                interaction["target"].as_str().expect("target")
            );
            let status = u16::try_from(interaction["status"].as_u64().expect("status")).expect("status");
            (key, (status, next, interaction["body"].clone()))
        })
        .collect()
}

/// The token of a test run, made at run time (no token literal in the repository).
pub fn test_token() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos())
        .unwrap_or_default();
    format!("test-{}-{nanos:09}-gitlab-sync", std::process::id())
}

fn read_request(stream: &TcpStream) -> Option<Seen> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let key = format!("{} {}", parts.next()?, parts.next()?);
    let (mut token, mut length) = (None, 0_usize);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("private-token") {
                token = Some(value.trim().to_owned());
            } else if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0_u8; length];
    reader.read_exact(&mut body).ok()?;
    let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
    Some(Seen { key, token, body })
}

fn answer(stream: &mut TcpStream, answers: &Mutex<Answers>, token: &str, seen: &Mutex<Vec<Seen>>) {
    let Some(request) = read_request(stream) else {
        return;
    };
    let unauthorized = (401, None, json!({ "message": "401 Unauthorized" }));
    let missing = (404, None, json!({ "message": "404 Not Found" }));
    let (status, next, body) = if request.token.as_deref() == Some(token) {
        answers
            .lock()
            .ok()
            .and_then(|answers| answers.get(&request.key).cloned())
            .unwrap_or(missing)
    } else {
        unauthorized
    };
    if let Ok(mut seen) = seen.lock() {
        seen.push(request);
    }
    let body = body.to_string();
    let next = next.map(|page| format!("x-next-page: {page}\r\n")).unwrap_or_default();
    let head = format!(
        "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n{next}content-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

impl FakeGitLab {
    /// Serves the cassette `name` on a free port of the loopback.
    pub fn start(name: &str) -> Self {
        Self::start_with(&[name])
    }

    /// Serves the cassettes `names`; a later one wins for the same request.
    pub fn start_with(names: &[&str]) -> Self {
        static STARTED: AtomicU32 = AtomicU32::new(0);
        let short: Vec<&str> = names
            .iter()
            .map(|name| name.rsplit('/').next().unwrap_or(name).trim_end_matches(".json"))
            .collect();
        let name = format!("{}-{}", short.join("-"), STARTED.fetch_add(1, Ordering::Relaxed));
        let answers = Arc::new(Mutex::new(
            names.iter().flat_map(|name| cassette(name)).collect::<Answers>(),
        ));
        let token = test_token();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("addr"));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (thread_seen, thread_token, thread_answers) = (Arc::clone(&seen), token.clone(), Arc::clone(&answers));
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                answer(&mut stream, &thread_answers, &thread_token, &thread_seen);
            }
        });
        let token_file = std::env::temp_dir()
            .join(format!("ulb-gitlab-{}-{name}", std::process::id()))
            .to_string_lossy()
            .into_owned();
        std::fs::write(&token_file, format!("{token}\n")).expect("token file");
        let webhook_token = format!("{}-webhook", test_token());
        let webhook_token_file = format!("{token_file}-webhook");
        std::fs::write(&webhook_token_file, format!("{webhook_token}\n")).expect("webhook token file");
        Self {
            url,
            token_file,
            token,
            webhook_token,
            webhook_token_file,
            seen,
            answers,
        }
    }

    /// Answers `key` (such as `POST /api/v4/projects/101/issues`) with
    /// `status` and `body` from now on.
    pub fn answer(&self, key: &str, status: u16, body: Value) {
        if let Ok(mut answers) = self.answers.lock() {
            answers.insert(key.to_owned(), (status, None, body));
        }
    }

    /// Every request so far.
    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().map(|seen| seen.clone()).unwrap_or_default()
    }

    /// The application configured for this GitLab with the root group `ulb/it`.
    pub fn app(&self) -> laravel::Application {
        app::testing::configure()
            .with_env("GITLAB_URL", &self.url)
            .with_env("GITLAB_TOKEN_FILE", &self.token_file)
            .with_env("GITLAB_ROOT_GROUP", "ulb/it")
            .with_env("GITLAB_WEBHOOK_TOKEN_FILE", &self.webhook_token_file)
            .create()
    }
}

/// The fakes started by [`fresh`], so a test finds its own.
static RUNNING: Mutex<Vec<Arc<FakeGitLab>>> = Mutex::new(Vec::new());

/// An application configured for a new fake of its own that serves the
/// cassettes `names`; the test finds the fake with [`current`]. For tests
/// that add answers or count requests, which a shared fake would mix up.
pub fn fresh(names: &[&str]) -> laravel::Application {
    let fake = Arc::new(FakeGitLab::start_with(names));
    let app = fake.app();
    if let Ok(mut running) = RUNNING.lock() {
        running.push(fake);
    }
    app
}

/// The fake that the running test's application is configured for.
pub fn current() -> Arc<FakeGitLab> {
    let url = laravel::config()
        .section::<app::bundles::gitlab_sync::settings::GitLab>()
        .url
        .clone()
        .expect("GITLAB_URL");
    RUNNING
        .lock()
        .ok()
        .and_then(|running| running.iter().find(|fake| fake.url == url).cloned())
        .expect("a fake started by fresh()")
}
