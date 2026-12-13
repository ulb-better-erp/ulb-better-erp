//! `ulb-load` end to end against a stand-in server (tests/fake): sign-in
//! with session and XSRF cookies, setup captures, weighted steps, writes,
//! timeouts, the report files and the verdict.

#![expect(clippy::expect_used, reason = "test helpers fail by panicking")]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Value, json};
use ulb_load::cli::{Args, run};

mod fake;

/// A checkout with one scenario file and a password file, removed when dropped.
struct Checkout(PathBuf);

impl Checkout {
    fn new(scenario: &Value, password: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "ulb-load-run-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let dir = root.join("crates/loadtest/scenarios");
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join("core.json"), scenario.to_string()).expect("scenario");
        std::fs::write(root.join("password"), format!("{password}\n")).expect("password");
        Self(root)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Checkout {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn args(base_url: &str, root: &Path) -> Args {
    Args {
        base_url: format!("{base_url}/"),
        users: 3,
        ramp_up: 0.2,
        duration: 0.8,
        think: 0.02,
        timeout: 5.0,
        seed: 7,
        run: Some("t1".to_owned()),
        accounts_prefix: "load".to_owned(),
        accounts: None,
        password_file: root.join("password"),
        root: root.to_path_buf(),
        max_error_rate: 0.0,
        max_p95_ms: 2000.0,
        json: None,
        markdown: None,
    }
}

fn spaces() -> Value {
    json!({
        "area": "core",
        "setup": [ { "name": "spaces.index", "path": "/api/spaces", "capture": { "space_id": "/0/id" } } ],
        "steps": [
            { "name": "home", "weight": 4, "path": "/" },
            { "name": "spaces.show", "weight": 4, "path": "/spaces/{space_id}" },
            { "name": "sections.store", "weight": 2, "method": "POST", "path": "/api/spaces/{space_id}/sections",
              "body": { "name": "Last {run}-{vu}-{iter}" }, "expect": [201] },
        ],
    })
}

#[tokio::test]
async fn users_sign_in_read_and_write_and_the_run_passes() {
    let server = fake::start().await;
    let checkout = Checkout::new(&spaces(), fake::password());
    let mut args = args(&server.url, &checkout.0);
    args.json = Some(checkout.path("report.json"));
    args.markdown = Some(checkout.path("report.md"));

    let report = run(args).await.expect("ran");

    assert!(report.passed(), "{}", report.markdown());
    assert_eq!(report.signed_in, 3);
    assert_eq!(server.counters.sign_ins.load(Ordering::Relaxed), 3);
    assert!(server.counters.writes.load(Ordering::Relaxed) > 0, "the write step ran");
    let names: Vec<&str> = report.steps.iter().map(|row| row.step.as_str()).collect();
    for step in ["home", "sections.store", "spaces.show"] {
        assert!(names.contains(&step), "{step} measured: {names:?}");
    }
    assert_eq!(report.total.errors, 0);
    assert_eq!(
        (report.login.requests, report.login.errors),
        (6, 0),
        "page and form per user"
    );
    assert!(report.total.throughput > 0.0);
    assert_eq!(report.setup.base_url, server.url, "the trailing slash is dropped");
    // `{iter}` counts each user's steps from 1: every write names a new one.
    let sections = server.counters.sections.lock().expect("lock").clone();
    for vu in 1..=3 {
        let prefix = format!("Last t1-{vu}-");
        let iters: Vec<u64> = sections
            .iter()
            .filter_map(|name| name.strip_prefix(&prefix))
            .map(|iter| iter.parse().expect("a number"))
            .collect();
        assert!(iters.first().is_some_and(|first| *first >= 1), "{sections:?}");
        assert!(iters.windows(2).all(|pair| pair[0] < pair[1]), "{sections:?}");
    }

    let json: Value = serde_json::from_str(&std::fs::read_to_string(checkout.path("report.json")).expect("json"))
        .expect("valid json");
    assert_eq!(json["signed_in"], 3);
    assert_eq!(json["setup"]["areas"], json!(["core"]));
    let markdown = std::fs::read_to_string(checkout.path("report.md")).expect("markdown");
    assert!(
        markdown.starts_with("# Load test t1") && markdown.contains("**Passed.**"),
        "{markdown}"
    );
}

#[tokio::test]
async fn a_wrong_password_signs_nobody_in_and_fails() {
    let server = fake::start().await;
    let checkout = Checkout::new(&spaces(), &fake::wrong_password());
    let mut args = args(&server.url, &checkout.0);
    args.users = 2;
    args.duration = 0.3;

    let report = run(args).await.expect("ran");

    assert!(!report.passed());
    assert_eq!(report.signed_in, 0);
    assert_eq!(report.violations[0], "only 0 of 2 virtual users signed in");
    assert!(report.violations.contains(&"no request was measured".to_owned()));
    assert_eq!(report.login.outcomes.get("422"), Some(&report.login.errors));
    assert!(report.login.errors >= 2, "every user tried: {:?}", report.login);
}

#[tokio::test]
async fn timeouts_and_missing_variables_count_as_errors() {
    let server = fake::start().await;
    let scenario = json!({
        "area": "core",
        "setup": [ { "name": "spaces.index", "path": "/api/spaces", "capture": { "space_id": "/9/id" } } ],
        "steps": [
            { "name": "slow", "path": "/slow" },
            { "name": "spaces.show", "path": "/spaces/{space_id}" },
        ],
    });
    let checkout = Checkout::new(&scenario, fake::password());
    let mut args = args(&server.url, &checkout.0);
    args.users = 1;
    args.timeout = 0.1;

    let report = run(args).await.expect("ran");

    let row = |name: &str| report.steps.iter().find(|row| row.step == name).expect("row");
    assert_eq!(row("slow").outcomes.keys().collect::<Vec<_>>(), ["timeout"]);
    assert_eq!(
        row("spaces.show").outcomes.keys().collect::<Vec<_>>(),
        ["missing-variable"]
    );
    // The setup ran first during the ramp-up (not measured) and again later.
    let setup = row("spaces.index");
    assert!(setup.requests >= 1, "a setup without its capture runs again: {setup:?}");
    let (slow, space) = (row("slow"), row("spaces.show"));
    assert_eq!(
        (slow.errors, space.errors),
        (slow.requests, space.requests),
        "every one failed"
    );
    assert_eq!(setup.errors, 0, "the setup itself answered");
    assert_eq!(report.total.errors, slow.requests + space.requests);
    assert!(!report.passed());
}

/// The row of `name`, or none.
fn row<'a>(report: &'a ulb_load::report::Report, name: &str) -> Option<&'a ulb_load::stats::Row> {
    report.steps.iter().find(|row| row.step == name)
}

#[tokio::test]
async fn the_think_time_paces_users_and_the_ramp_up_is_not_measured() {
    let server = fake::start().await;
    let checkout = Checkout::new(&spaces(), fake::password());
    let mut args = args(&server.url, &checkout.0);
    args.users = 1;
    args.ramp_up = 0.3;
    args.duration = 0.6;
    args.think = 0.2;

    let report = run(args).await.expect("ran");

    // 0.6 s at 0.1 to 0.3 s a pause leaves room for a handful of steps only.
    let steps: u64 = report.steps.iter().map(|row| row.requests).sum();
    assert!((1..=8).contains(&steps), "paced: {steps} steps");
    // The setup ran once, at the start of the ramp-up: not measured.
    assert!(row(&report, "spaces.index").is_none(), "{:?}", report.steps);
}

#[tokio::test]
async fn users_start_spread_over_the_ramp_up() {
    let server = fake::start().await;
    let checkout = Checkout::new(&spaces(), fake::password());
    let mut args = args(&server.url, &checkout.0);
    args.users = 2;
    args.ramp_up = 0.6;
    args.duration = 0.1;

    let report = run(args).await.expect("ran");

    assert_eq!(report.signed_in, 2);
    // Each user's first request: the second comes half the ramp-up (300 ms)
    // after the first, less whatever delayed the first one.
    let at = server.counters.login_pages_at.lock().expect("lock").clone();
    let gap = at[1].duration_since(at[0]);
    assert!(
        gap >= std::time::Duration::from_millis(200),
        "the second user starts later: {gap:?}"
    );
}

#[tokio::test]
async fn a_failed_sign_in_is_tried_again_until_the_run_ends() {
    let server = fake::start().await;
    let checkout = Checkout::new(&spaces(), &fake::wrong_password());

    let mut long = args(&server.url, &checkout.0);
    long.users = 1;
    long.ramp_up = 0.0;
    long.duration = 2.0;
    let report = run(long).await.expect("ran");
    let tries = u64::from(ulb_load::runner::SIGN_IN_TRIES);
    assert_eq!(report.login.errors, tries, "every try while the run lasts");

    let mut over = args(&server.url, &checkout.0);
    over.users = 1;
    over.ramp_up = 0.0;
    over.duration = 0.0;
    let report = run(over).await.expect("ran");
    assert_eq!(report.login.errors, 1, "no second try once the run is over");
}

#[tokio::test]
async fn a_failed_step_keeps_the_variables_captured_before() {
    let server = fake::start().await;
    let scenario = json!({
        "area": "core",
        "setup": [ { "name": "spaces.index", "path": "/api/spaces", "capture": { "space_id": "/0/id" } } ],
        "steps": [
            { "name": "broken", "path": "/api/nope", "capture": { "space_id": "/0/id" } },
            { "name": "spaces.show", "path": "/spaces/{space_id}" },
        ],
    });
    let checkout = Checkout::new(&scenario, fake::password());
    let mut args = args(&server.url, &checkout.0);
    args.users = 1;

    let report = run(args).await.expect("ran");

    let broken = row(&report, "broken").expect("broken measured");
    assert_eq!(broken.errors, broken.requests, "404 every time");
    let show = row(&report, "spaces.show").expect("show measured");
    assert_eq!(show.outcomes.keys().collect::<Vec<_>>(), ["200"], "{show:?}");
}

#[tokio::test]
async fn bad_input_stops_before_any_request() {
    let checkout = Checkout::new(&spaces(), fake::password());
    let base = "http://127.0.0.1:1";

    let mut no_users = args(base, &checkout.0);
    no_users.users = 0;
    assert_eq!(run(no_users).await.expect_err("refused"), "--users: at least 1");

    let mut negative = args(base, &checkout.0);
    negative.think = -1.0;
    assert!(run(negative).await.expect_err("refused").starts_with("--think: -1"));

    let mut no_password = args(base, &checkout.0);
    no_password.password_file = checkout.path("missing");
    assert!(
        run(no_password)
            .await
            .expect_err("refused")
            .starts_with("--password-file")
    );

    let mut no_scenarios = args(base, &checkout.0);
    no_scenarios.root = checkout.path("nowhere");
    assert_eq!(run(no_scenarios).await.expect_err("refused"), "no steps to run");

    let mut unwritable = args(base, &checkout.0);
    unwritable.users = 1;
    unwritable.duration = 0.0;
    unwritable.ramp_up = 0.0;
    unwritable.json = Some(checkout.path("no/such/dir/report.json"));
    assert!(run(unwritable).await.expect_err("refused").contains("report.json"));
}

/// Runs the built binary with `args`; returns its exit code and output.
async fn binary(args: Vec<String>) -> (i32, String, String) {
    tokio::task::spawn_blocking(move || {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_ulb-load"))
            .args(args)
            .output()
            .expect("the binary runs");
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&output.stdout).into_owned(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    })
    .await
    .expect("joined")
}

fn command_line(base_url: &str, checkout: &Checkout, max_error_rate: &str) -> Vec<String> {
    let password = checkout.path("password").display().to_string();
    let root = checkout.0.display().to_string();
    [
        "--base-url",
        base_url,
        "--users",
        "2",
        "--ramp-up",
        "0",
        "--duration",
        "0.4",
        "--think",
        "0.02",
        "--password-file",
        &password,
        "--root",
        &root,
        "--max-error-rate",
        max_error_rate,
    ]
    .map(str::to_owned)
    .to_vec()
}

#[tokio::test]
async fn the_binary_prints_the_report_and_exits_with_the_verdict() {
    let server = fake::start().await;
    let good = Checkout::new(&spaces(), fake::password());
    let (code, stdout, _) = binary(command_line(&server.url, &good, "0")).await;
    assert_eq!(code, 0, "{stdout}");
    assert!(
        stdout.contains("Signed in: 2 of 2.") && stdout.contains("**Passed.**"),
        "{stdout}"
    );

    let wrong = Checkout::new(&spaces(), &fake::wrong_password());
    let (code, stdout, _) = binary(command_line(&server.url, &wrong, "0")).await;
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("**Failed:**"), "{stdout}");

    let mut refused = command_line(&server.url, &good, "0");
    refused[3] = "0".to_owned();
    let (code, stdout, stderr) = binary(refused).await;
    assert_eq!((code, stdout.as_str()), (2, ""));
    assert_eq!(stderr, "ulb-load: --users: at least 1\n");
}
