//! `outbox::check` finds invalid kinds, kinds with two handlers, invalid
//! connection kinds and handlers that would send V4 data (#369). A test
//! binary of its own: its broken fixture handlers would fail the check of
//! every other binary (tests/outbox.rs asserts that the real ones pass).

use app::outbox::{self, Connection, Delivery, HandlerFuture, OutboxHandler};
use ulb_core::InformationClass;
use ulb_core::outbox::Outcome;

fn deliver(_: Delivery) -> HandlerFuture {
    Box::pin(async { Outcome::Delivered })
}

inventory::submit! { OutboxHandler { kind: "Not A Kind", run: deliver, connection: Connection::Internal } }
inventory::submit! { OutboxHandler { kind: "test.twice", run: deliver, connection: Connection::Internal } }
inventory::submit! { OutboxHandler { kind: "test.twice", run: deliver, connection: Connection::Internal } }
inventory::submit! {
    OutboxHandler {
        kind: "test.bad-connection",
        run: deliver,
        connection: Connection::External { kind: "Git Lab", carries: InformationClass::V2 },
    }
}
inventory::submit! {
    OutboxHandler {
        kind: "test.v4",
        run: deliver,
        connection: Connection::External { kind: "gitlab", carries: InformationClass::V4 },
    }
}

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
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("`test.bad-connection` names the connection kind `Git Lab`")),
        "{problems:?}"
    );
    assert!(
        problems.contains(&"handler `test.v4` carries V4 data, which is never processed".to_owned()),
        "{problems:?}"
    );
    assert_eq!(problems.len(), 4, "the real handlers pass: {problems:?}");
}
