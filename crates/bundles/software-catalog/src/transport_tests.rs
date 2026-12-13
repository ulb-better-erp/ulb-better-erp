//! A recorded GitLab for the crate's tests: answers by `METHOD target`,
//! requests and write bodies kept, and a `block_on` for futures the
//! transport makes ready at once.

use std::future::Future;
use std::pin::pin;
use std::sync::Mutex;
use std::task::{Context, Poll, Waker};

use serde_json::Value;
use ulb_bundle_gitlab_sync::api::{Request, Response, Transport};

/// Recorded answers by `METHOD target`, and the targets asked so far.
pub struct Recorded {
    answers: Vec<(String, Response)>,
    seen: Mutex<Vec<String>>,
    bodies: Mutex<Vec<(String, Value)>>,
}

impl Recorded {
    pub fn new(answers: Vec<(String, Response)>) -> Self {
        Self {
            answers,
            seen: Mutex::new(Vec::new()),
            bodies: Mutex::new(Vec::new()),
        }
    }

    /// The cassette `recorded/catalog.json` of this crate.
    pub fn cassette() -> Self {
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

    pub fn with(mut self, target: &str, status: u16, body: Value) -> Self {
        let response = Response {
            status,
            next_page: None,
            body,
        };
        self.answers.insert(0, (format!("GET {target}"), response));
        self
    }

    /// Answers `METHOD target` (such as `POST /api/v4/projects/1/merge_requests`) first.
    pub fn answer(mut self, key: &str, status: u16, body: Value) -> Self {
        let response = Response {
            status,
            next_page: None,
            body,
        };
        self.answers.insert(0, (key.to_owned(), response));
        self
    }

    /// The bodies of the writes so far, by `METHOD target`.
    pub fn bodies(&self) -> Vec<(String, Value)> {
        self.bodies.lock().unwrap().clone()
    }

    pub fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl Transport for Recorded {
    fn send(&self, request: &Request) -> impl Future<Output = Result<Response, String>> + Send {
        let key = request.key();
        self.seen.lock().unwrap().push(key.clone());
        if let Some(body) = &request.body {
            self.bodies.lock().unwrap().push((key.clone(), body.clone()));
        }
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
pub fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
    }
}
