//! The atomic failure limits (`app::http::limits`, #599): what a request
//! refused at one limit and a late give-back do to the other counters.

use app::http::limits::{clear, reserve};
use laravel::rate_limit::Limit;
use laravel::testing::prelude::*;

fn limit(key: &str, max: u32) -> (String, Limit) {
    (key.to_owned(), Limit::per_minute(max))
}

/// How many reservations of `limits` pass in a row before the first `429`.
async fn passing(limits: &[(String, Limit)]) -> usize {
    let mut passed = 0;
    while reserve(limits).await.is_ok() {
        passed += 1;
        assert!(passed <= 100, "no limit refused");
    }
    passed
}

/// A request refused at a later limit counts against none of the earlier
/// ones: otherwise a full counter for one key uses up the limits it shares.
#[laravel::test]
async fn a_refused_request_gives_back_the_limits_it_passed(app: Application) {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let (shared, full) = (limit("shared", 5), limit("full", 1));
    let _first = reserve(&[shared.clone(), full.clone()])
        .await
        .expect("within both limits");
    for _ in 0..10 {
        assert!(
            reserve(&[shared.clone(), full.clone()]).await.is_err(),
            "over the limit `full`"
        );
    }
    assert_eq!(
        passing(&[shared]).await,
        4,
        "only the first request counts against `shared`"
    );
}

/// Giving back after the counter was cleared never leaves it below zero,
/// which would allow more than the limit afterwards.
#[laravel::test]
async fn a_late_give_back_never_counts_below_zero(app: Application) {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let key = limit("late", 2);
    let first = reserve(std::slice::from_ref(&key)).await.expect("first");
    let second = reserve(std::slice::from_ref(&key)).await.expect("second");
    clear(&key.0, key.1).await.expect("clear");
    let third = reserve(std::slice::from_ref(&key)).await.expect("after the clear");
    first.give_back().await.expect("give back");
    second.give_back().await.expect("give back");
    drop(third);
    assert_eq!(
        passing(&[key]).await,
        2,
        "the limit allows two, however often a count was given back"
    );
}

/// A count given back to zero stays at zero: the full limit is free again.
#[laravel::test]
async fn a_count_given_back_frees_the_whole_limit(app: Application) {
    // One clock for the whole test: the limits count in fixed windows.
    app.freeze_time();
    let key = limit("returned", 2);
    reserve(std::slice::from_ref(&key))
        .await
        .expect("first")
        .give_back()
        .await
        .expect("give back");
    assert_eq!(passing(&[key]).await, 2);
}

/// The windows are fixed (`app::http::limits`): five failures that run
/// across the turn of a minute fall into two windows, and the sixth is not
/// refused. This is the documented trade-off, and the reason every test of
/// these limits freezes the clock (see the check below).
#[laravel::test]
async fn failures_across_a_window_boundary_count_in_two_windows(app: Application) {
    // Stopped one second before the turn of the minute.
    app.travel_to(laravel::time::Timestamp::from_second(1_700_000_039).expect("a valid time"));
    let key = limit("boundary", 5);
    for _ in 0..3 {
        let _ = reserve(std::slice::from_ref(&key)).await.expect("within the limit");
    }
    app.travel(2.seconds());
    assert_eq!(passing(&[key]).await, 5, "a new minute starts a new count");
}

/// Test functions of `tests/` as (file, name, body without comment
/// lines); a body ends at the first line that is a lone `}`.
fn test_functions() -> Vec<(String, String, String)> {
    let mut pending = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests"))];
    let mut found = Vec::new();
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).expect("readable tests directory").flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let code = std::fs::read_to_string(&path).expect("readable test file");
                for part in code.split("#[laravel::test").skip(1) {
                    let name = part
                        .split("fn ")
                        .nth(1)
                        .and_then(|rest| rest.split('(').next())
                        .unwrap_or_default();
                    let body: String = part
                        .lines()
                        .take_while(|line| *line != "}")
                        .filter(|line| !line.trim_start().starts_with("//"))
                        .map(|line| format!("{}\n", line.to_lowercase()))
                        .collect();
                    found.push((path.display().to_string(), name.to_owned(), body));
                }
            }
        }
    }
    found
}

/// Where the first of `needles` stands in `body`.
fn first(body: &str, needles: &[&str]) -> Option<usize> {
    needles.iter().filter_map(|needle| body.find(needle)).min()
}

/// Every test that drives a fixed-window limit (sign-in, second factor,
/// `limits::reserve`, the AI agent's daily budget) and expects a refusal or
/// counts what passes stops the clock before the first try. Otherwise its
/// tries can fall into two windows when the run crosses the turn of a
/// window, and it fails now and then (tests/auth.rs
/// `five_failures_a_minute_lock_the_address_on_this_client` threw a pull
/// request out of the merge queue). A helper that drives a limit for a test
/// must carry one of the names in `drives`.
#[test]
fn every_test_of_a_fixed_window_limit_freezes_the_clock() {
    let drives = [
        concat!("\"/lo", "gin\""),
        "second-factor",
        "reserve(",
        "sign_in(",
        "usage::charge(",
    ];
    let expects = ["429", "too_many", "retry-after", "passing(", "at_once("];
    let freezes = ["freeze_time()", "freeze_second()", "travel_to("];
    let unfrozen: Vec<String> = test_functions()
        .into_iter()
        .filter(|(_, _, body)| expects.iter().any(|e| body.contains(e)))
        .filter_map(|(file, name, body)| {
            let tried = first(&body, &drives)?;
            let frozen = first(&body, &freezes).is_some_and(|at| at < tried);
            (!frozen).then(|| format!("{file}: {name}"))
        })
        .collect();
    assert!(
        unfrozen.is_empty(),
        "stop the clock (app.freeze_time() or travel_to) before the first try in:\n{}",
        unfrozen.join("\n")
    );
}
