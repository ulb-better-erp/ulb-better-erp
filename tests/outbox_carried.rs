//! Every door to an external connection follows one rule (#914): an outbox
//! handler that sends to an external system either declares how its
//! entries name the catalog services whose data they carry, so the outbox
//! holds an entry whose services are above the connection's clearance, or
//! it is listed, with the reason, as naming none. A new handler that does
//! neither fails here. No fixture handler lives in this test program, so
//! the handlers seen are the application's.

use app::outbox::connections::carried::{self, CarriedServices, NAMES_NO_SERVICE};
use app::outbox::{Connection, OutboxHandler};

fn external() -> Vec<&'static str> {
    inventory::iter::<OutboxHandler>
        .into_iter()
        .filter(|handler| matches!(handler.connection, Connection::External { .. }))
        .map(|handler| handler.kind)
        .collect()
}

#[test]
fn every_external_handler_declares_its_services_or_is_listed_as_naming_none() {
    let external = external();
    assert!(external.len() >= 8, "{external:?}");
    for kind in &external {
        let declared = carried::of(kind).is_some();
        let listed = NAMES_NO_SERVICE.iter().any(|(listed, _)| listed == kind);
        assert!(
            declared != listed,
            "`{kind}`: declare `CarriedServices` for it or list it in `NAMES_NO_SERVICE`, not both and not neither"
        );
    }
}

#[test]
fn the_declarations_and_the_list_name_only_external_handlers() {
    let external = external();
    for carried in inventory::iter::<CarriedServices> {
        assert!(
            external.contains(&carried.kind),
            "`{}` is no external handler",
            carried.kind
        );
    }
    for (kind, reason) in NAMES_NO_SERVICE {
        assert!(external.contains(&kind), "`{kind}` is no external handler");
        assert!(reason.len() >= 10, "`{kind}` needs its reason");
    }
    // The two doors of the finding: the pipelines' merge request is held by
    // the outbox, the catalog's by its handler.
    let outbox = |kind: &str| carried::of(kind).map(|carried| !carried.asked_by_handler);
    assert_eq!(outbox("gitlab.bi-pipelines.merge-request"), Some(true));
    assert_eq!(outbox("gitlab.catalog.merge-request"), Some(false));
}
