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
async fn a_refused_request_gives_back_the_limits_it_passed(_app: Application) {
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
async fn a_late_give_back_never_counts_below_zero(_app: Application) {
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
async fn a_count_given_back_frees_the_whole_limit(_app: Application) {
    let key = limit("returned", 2);
    reserve(std::slice::from_ref(&key))
        .await
        .expect("first")
        .give_back()
        .await
        .expect("give back");
    assert_eq!(passing(&[key]).await, 2);
}
