//! The virtual users: each signs in with its own load account, runs the
//! setup steps once, then picks steps by weight with a pause between them
//! until the run ends. Only requests that start after the ramp-up count,
//! except signing in, which has its own row.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use reqwest::header::{ACCEPT, CONTENT_TYPE, COOKIE, LOCATION, SET_COOKIE};
use reqwest::{Client, Method};
use serde_json::{Value, json};
use tokio::time::{Instant, sleep, sleep_until};

use crate::cookies::Jar;
use crate::rng::Rng;
use crate::scenario::{Plan, Step, capture, fill, fill_json};
use crate::stats::{LOGIN, Outcome, Stats};

/// How often a virtual user tries to sign in before it gives up.
pub const SIGN_IN_TRIES: u32 = 3;

/// The settings of a run.
#[derive(Debug, Clone)]
pub struct Config {
    /// Without a trailing `/`.
    pub base_url: String,
    pub users: u64,
    pub ramp_up: Duration,
    pub duration: Duration,
    /// Mean pause between two steps of a user (±50 %).
    pub think: Duration,
    pub timeout: Duration,
    pub seed: u64,
    pub run: String,
    pub accounts_prefix: String,
    /// User `n` signs in as account `(n - 1) % accounts + 1`.
    pub accounts: u64,
    pub password: String,
}

impl Config {
    /// The address user `vu` (from 1) signs in with; the same addresses as
    /// the console command `load:accounts`.
    #[must_use]
    pub fn email(&self, vu: u64) -> String {
        let n = (vu - 1) % self.accounts.max(1) + 1;
        format!("{}-{n}@example.test", self.accounts_prefix)
    }
}

/// What a run measured.
#[derive(Debug)]
pub struct Measured {
    pub stats: Stats,
    pub signed_in: u64,
    /// The measured window: from the end of the ramp-up to the end.
    pub window: Duration,
}

/// The HTTP client of a run: no redirects followed, no cookies kept (every
/// user has its own [`Jar`]).
///
/// # Errors
///
/// The client cannot be built.
pub fn client(config: &Config) -> Result<Client, String> {
    // reqwest is built without a TLS provider, like the application's
    // client; ring is the provider already in Cargo.lock (aws-lc-rs would add
    // a C build). Post-quantum key exchange does not matter for a load test.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(config.timeout)
        .user_agent(concat!("ulb-load/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| error.to_string())
}

/// Runs `config.users` virtual users through `plan`.
///
/// # Errors
///
/// The HTTP client cannot be built.
pub async fn run(config: Config, plan: Plan) -> Result<Measured, String> {
    let client = client(&config)?;
    let (config, plan) = (Arc::new(config), Arc::new(plan));
    let start = Instant::now();
    let steady = start + config.ramp_up;
    let end = steady + config.duration;
    let mut users = Vec::new();
    for vu in 1..=config.users {
        let (config, plan, client) = (Arc::clone(&config), Arc::clone(&plan), client.clone());
        let begin = start + ramp_offset(config.ramp_up, vu, config.users);
        users.push(tokio::spawn(async move {
            let user = User {
                vu,
                config: &config,
                plan: &plan,
                client: &client,
                steady,
                end,
            };
            user.live(begin).await
        }));
    }
    let mut stats = Stats::default();
    let mut signed_in = 0;
    for user in users {
        let (theirs, signed) = user.await.map_err(|error| error.to_string())?;
        stats.merge(theirs);
        signed_in += u64::from(signed);
    }
    Ok(Measured {
        stats,
        signed_in,
        window: config.duration,
    })
}

/// When user `vu` of `users` starts: evenly spread over the ramp-up.
#[must_use]
pub fn ramp_offset(ramp_up: Duration, vu: u64, users: u64) -> Duration {
    let users = u32::try_from(users.max(1)).unwrap_or(u32::MAX);
    let before = u32::try_from(vu.saturating_sub(1)).unwrap_or(u32::MAX);
    ramp_up / users * before
}

struct User<'a> {
    vu: u64,
    config: &'a Config,
    plan: &'a Plan,
    client: &'a Client,
    steady: Instant,
    end: Instant,
}

/// One answer: its outcome, latency and body.
struct Answer {
    outcome: Outcome,
    latency: Duration,
    location: Option<String>,
    body: Vec<u8>,
}

impl User<'_> {
    async fn live(&self, begin: Instant) -> (Stats, bool) {
        sleep_until(begin).await;
        let mut rng = Rng::for_user(self.config.seed, self.vu);
        let mut jar = Jar::default();
        let mut stats = Stats::default();
        if !self.sign_in(&mut jar, &mut stats, &mut rng).await {
            return (stats, false);
        }
        let mut vars = BTreeMap::from([
            ("vu".to_owned(), self.vu.to_string()),
            ("run".to_owned(), self.config.run.clone()),
            ("iter".to_owned(), "0".to_owned()),
        ]);
        let mut ready = self.setup(&mut jar, &mut vars, &mut stats).await;
        let mut iter: u64 = 0;
        while Instant::now() < self.end {
            // A setup that captured nothing (an overloaded server during the
            // ramp-up) is tried again, instead of failing every later step.
            if !ready {
                ready = self.setup(&mut jar, &mut vars, &mut stats).await;
            }
            iter += 1;
            vars.insert("iter".to_owned(), iter.to_string());
            let step = self.plan.pick(&mut rng);
            self.step(step, &mut jar, &mut vars, &mut stats).await;
            self.pause(&mut rng).await;
        }
        (stats, true)
    }

    /// Runs the setup steps; true when every variable they capture has a value.
    async fn setup(&self, jar: &mut Jar, vars: &mut BTreeMap<String, String>, stats: &mut Stats) -> bool {
        for step in &self.plan.setup {
            self.step(step, jar, vars, stats).await;
        }
        self.plan
            .setup
            .iter()
            .flat_map(|step| step.capture.keys())
            .all(|name| vars.contains_key(name))
    }

    async fn pause(&self, rng: &mut Rng) {
        let wake = Instant::now() + self.config.think.mul_f64(rng.jitter());
        sleep_until(wake.min(self.end)).await;
    }

    /// `GET /login` for the session and XSRF cookies, then `POST /login`.
    /// Both count on the sign-in row.
    async fn sign_in(&self, jar: &mut Jar, stats: &mut Stats, rng: &mut Rng) -> bool {
        for _ in 0..SIGN_IN_TRIES {
            let page = self.send(Method::GET, "/login", None, &BTreeMap::new(), jar).await;
            let page_ok = page.outcome == (Outcome::Status { status: 200, ok: true });
            stats.record(LOGIN, page.outcome, page.latency);
            if page_ok {
                let body = json!({ "email": self.config.email(self.vu), "password": self.config.password });
                let answer = self
                    .send(Method::POST, "/login", Some(&body), &BTreeMap::new(), jar)
                    .await;
                let outcome = login_outcome(answer.outcome, answer.location.as_deref());
                stats.record(LOGIN, outcome, answer.latency);
                if outcome.is_ok() {
                    return true;
                }
            }
            if Instant::now() >= self.end {
                break;
            }
            sleep(self.config.think.mul_f64(rng.jitter())).await;
        }
        false
    }

    async fn step(&self, step: &Step, jar: &mut Jar, vars: &mut BTreeMap<String, String>, stats: &mut Stats) {
        let started = Instant::now();
        let request = fill(&step.path, vars).and_then(|path| {
            let body = step.body.as_ref().map(|body| fill_json(body, vars)).transpose()?;
            Ok((path, body))
        });
        let (outcome, latency) = match request {
            Err(_) => (Outcome::Unfilled, Duration::ZERO),
            Ok((path, body)) => {
                let method = Method::from_bytes(step.method.as_bytes()).unwrap_or(Method::GET);
                let mut answer = self.send(method, &path, body.as_ref(), &step.headers, jar).await;
                if let Outcome::Status { status, .. } = answer.outcome {
                    answer.outcome = Outcome::Status {
                        status,
                        ok: step.expect.contains(&status),
                    };
                }
                if answer.outcome.is_ok() && !step.capture.is_empty() {
                    let parsed: Value = serde_json::from_slice(&answer.body).unwrap_or(Value::Null);
                    for (name, pointer) in &step.capture {
                        match capture(&parsed, pointer) {
                            Some(value) => vars.insert(name.clone(), value),
                            None => vars.remove(name),
                        };
                    }
                }
                (answer.outcome, answer.latency)
            }
        };
        if started >= self.steady {
            stats.record(&step.name, outcome, latency);
        }
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        headers: &BTreeMap<String, String>,
        jar: &mut Jar,
    ) -> Answer {
        let writes = method != Method::GET;
        let mut request = self.client.request(method, format!("{}{path}", self.config.base_url));
        // A step's own `accept` replaces the default instead of adding a second one.
        if !headers.keys().any(|name| name.eq_ignore_ascii_case("accept")) {
            request = request.header(ACCEPT, accept_for(path));
        }
        if let Some(cookies) = jar.header() {
            request = request.header(COOKIE, cookies);
        }
        if writes && let Some(token) = jar.xsrf_token() {
            request = request.header("x-xsrf-token", token);
        }
        if let Some(body) = body {
            request = request.header(CONTENT_TYPE, "application/json").body(body.to_string());
        }
        for (name, value) in headers {
            request = request.header(name.as_str(), value.as_str());
        }
        receive(request, jar).await
    }
}

/// Sends `request` and reads the whole answer; the latency ends with the
/// last byte of the body.
async fn receive(request: reqwest::RequestBuilder, jar: &mut Jar) -> Answer {
    let started = Instant::now();
    let result = async {
        let response = request.send().await?;
        let status = response.status().as_u16();
        for cookie in response.headers().get_all(SET_COOKIE) {
            if let Ok(cookie) = cookie.to_str() {
                jar.store(cookie);
            }
        }
        let location = response
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let body = response.bytes().await?.to_vec();
        Ok::<_, reqwest::Error>((status, location, body))
    }
    .await;
    let latency = started.elapsed();
    match result {
        Ok((status, location, body)) => Answer {
            outcome: Outcome::Status {
                status,
                ok: status < 400,
            },
            latency,
            location,
            body,
        },
        Err(error) => Answer {
            outcome: if error.is_timeout() {
                Outcome::Timeout
            } else {
                Outcome::Transport
            },
            latency,
            location: None,
            body: Vec::new(),
        },
    }
}

/// JSON for the API and MCP, HTML for pages.
#[must_use]
pub fn accept_for(path: &str) -> &'static str {
    if path.starts_with("/api/") || path == "/api" || path.starts_with("/mcp") {
        "application/json"
    } else {
        "text/html,application/xhtml+xml"
    }
}

/// A sign-in succeeded when it redirects anywhere but back to `/login`.
#[must_use]
pub fn login_outcome(outcome: Outcome, location: Option<&str>) -> Outcome {
    match outcome {
        Outcome::Status { status, .. } => {
            let redirect = matches!(status, 302 | 303);
            let back = location.is_none_or(|to| to.trim_end_matches('/').ends_with("/login"));
            Outcome::Status {
                status,
                ok: redirect && !back,
            }
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(accounts: u64) -> Config {
        Config {
            base_url: "http://127.0.0.1:1".to_owned(),
            users: 4,
            ramp_up: Duration::from_secs(4),
            duration: Duration::from_secs(1),
            think: Duration::from_millis(10),
            timeout: Duration::from_secs(1),
            seed: 1,
            run: "r".to_owned(),
            accounts_prefix: "load".to_owned(),
            accounts,
            password: "x".to_owned(),
        }
    }

    #[test]
    fn users_reuse_accounts_round_robin() {
        let config = config(2);
        let emails: Vec<String> = (1..=4).map(|vu| config.email(vu)).collect();
        assert_eq!(
            emails,
            [
                "load-1@example.test",
                "load-2@example.test",
                "load-1@example.test",
                "load-2@example.test"
            ]
        );
    }

    #[test]
    fn every_account_is_used_once_before_any_twice() {
        for accounts in 1..=5 {
            let config = config(accounts);
            let numbers: Vec<String> = (1..=accounts * 2).map(|vu| config.email(vu)).collect();
            let expected: Vec<String> = (0..accounts * 2)
                .map(|index| format!("load-{}@example.test", index % accounts + 1))
                .collect();
            assert_eq!(numbers, expected, "{accounts} accounts");
        }
    }

    /// A server that answers one request with `status` and closes.
    async fn answering(status: u16) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.expect("accept");
            let mut buffer = [0; 4096];
            let _ = stream.read(&mut buffer).await;
            let head = format!("HTTP/1.1 {status} X\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok");
            let _ = stream.write_all(head.as_bytes()).await;
        });
        url
    }

    #[tokio::test]
    async fn a_status_from_400_on_is_an_error_below_it_is_not() {
        let client = client(&config(1)).expect("client");
        for (status, ok) in [
            (200, true),
            (302, true),
            (399, true),
            (400, false),
            (401, false),
            (500, false),
        ] {
            let url = answering(status).await;
            let answer = receive(client.get(url), &mut Jar::default()).await;
            assert_eq!(answer.outcome, Outcome::Status { status, ok }, "{status}");
            assert_eq!(answer.body, b"ok");
        }
    }

    #[test]
    fn starts_are_spread_over_the_ramp_up() {
        let ramp = Duration::from_secs(4);
        let offsets: Vec<u64> = (1..=4).map(|vu| ramp_offset(ramp, vu, 4).as_secs()).collect();
        assert_eq!(offsets, [0, 1, 2, 3]);
        assert_eq!(ramp_offset(Duration::ZERO, 3, 4), Duration::ZERO);
        assert_eq!(ramp_offset(ramp, 1, 0), Duration::ZERO);
    }

    #[test]
    fn the_api_gets_json_and_pages_html() {
        assert_eq!(accept_for("/api/spaces"), "application/json");
        assert_eq!(accept_for("/mcp"), "application/json");
        assert_eq!(accept_for("/apiary"), "text/html,application/xhtml+xml");
        assert_eq!(accept_for("/spaces/1"), "text/html,application/xhtml+xml");
    }

    #[test]
    fn only_a_redirect_away_from_the_login_signs_in() {
        let found = Outcome::Status { status: 302, ok: true };
        assert!(login_outcome(found, Some("http://h/")).is_ok());
        assert!(login_outcome(Outcome::Status { status: 303, ok: true }, Some("/assigned")).is_ok());
        assert!(!login_outcome(found, Some("http://h/login")).is_ok());
        assert!(!login_outcome(found, Some("/login/")).is_ok());
        assert!(!login_outcome(found, None).is_ok());
        assert!(!login_outcome(Outcome::Status { status: 422, ok: false }, None).is_ok());
        assert!(!login_outcome(Outcome::Status { status: 200, ok: true }, Some("/")).is_ok());
        assert_eq!(login_outcome(Outcome::Timeout, None), Outcome::Timeout);
    }

    #[tokio::test]
    async fn without_a_server_nobody_signs_in_and_errors_are_counted() {
        let plan = Plan::new(vec![(
            "core.json".into(),
            serde_json::from_value(json!({ "area": "core", "steps": [ { "name": "a", "path": "/" } ] }))
                .expect("scenario"),
        )])
        .expect("plan");
        let mut config = config(4);
        config.users = 2;
        config.ramp_up = Duration::ZERO;
        config.duration = Duration::from_millis(50);
        let measured = run(config, plan).await.expect("ran");
        assert_eq!(measured.signed_in, 0);
        let login = &measured.stats.steps[LOGIN];
        assert!(login.errors >= 2, "every try failed: {login:?}");
        assert_eq!(login.outcomes.keys().collect::<Vec<_>>(), ["transport"]);
        assert!(!measured.stats.steps.contains_key("a"), "no step without a session");
    }
}
