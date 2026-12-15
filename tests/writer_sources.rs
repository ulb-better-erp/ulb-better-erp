//! The start check of the bundle `approvals` (#44) on wrong registrations:
//! writer sources registered only in this test binary, so the problems the
//! real registry never has are each seen once.

use std::collections::BTreeSet;

use app::bundles::approvals::{self, WriterSource, WritersFuture};

fn nobody(_: u64) -> WritersFuture {
    Box::pin(async { Ok(BTreeSet::new()) })
}

// A second source of tickets, from the right bundle: registered twice.
inventory::submit! { WriterSource { prefix: "TK", bundle: "tickets", writers: nobody } }
// A type no resolver knows.
inventory::submit! { WriterSource { prefix: "ZZQ", bundle: "tickets", writers: nobody } }
// A known type, offered by a bundle that does not own it.
inventory::submit! { WriterSource { prefix: "TK", bundle: "wiki", writers: nobody } }

#[test]
fn every_wrong_writer_source_is_named() {
    let mut problems = approvals::writer_problems();
    problems.sort();
    assert_eq!(
        problems,
        [
            "writers of artifact type `TK` are registered twice",
            "writers of artifact type `TK` are registered twice",
            "writers of artifact type `TK` come from bundle `wiki`, the type from `tickets`",
            "writers of unknown artifact type `ZZQ`",
        ]
    );
}
