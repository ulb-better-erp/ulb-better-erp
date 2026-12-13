//! `outbox::check` finds invalid kinds and kinds with two handlers. A test
//! binary of its own: its broken fixture handlers would fail the check of
//! every other binary (tests/outbox.rs asserts that the real ones pass).

use app::outbox::{self, Delivery, HandlerFuture, OutboxHandler};
use ulb_core::outbox::Outcome;

fn deliver(_: Delivery) -> HandlerFuture {
    Box::pin(async { Outcome::Delivered })
}

inventory::submit! { OutboxHandler { kind: "Not A Kind", run: deliver } }
inventory::submit! { OutboxHandler { kind: "test.twice", run: deliver } }
inventory::submit! { OutboxHandler { kind: "test.twice", run: deliver } }

#[test]
fn invalid_kinds_and_kinds_with_two_handlers_are_problems() {
    let problems = outbox::check();
    assert!(
        problems.iter().any(|problem| problem.contains("Not A Kind")),
        "{problems:?}"
    );
    assert!(
        problems.contains(&"kind `test.twice` has more than one outbox handler".to_owned()),
        "{problems:?}"
    );
    assert_eq!(problems.len(), 2, "the real handlers pass: {problems:?}");
}
