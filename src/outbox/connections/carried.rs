//! The catalog services whose data an outbox entry carries (#914).
//!
//! A handler declares the class it sends once, for every entry
//! ([`Connection::External`]). An entry that names catalog services, such
//! as a pipeline's file with its sources and what is read from them,
//! carries the classes of those services too: inside the platform it is
//! shown only to who is cleared for each of them. So it leaves only while
//! the data class of every service it names fits the clearance of the
//! connection's kind. An entry that is a service's own data, such as a
//! change of its catalog file, needs the service's link to the kind as
//! well ([`super::links::held_for`]); its handler asks that itself.
//!
//! So that every door to one connection follows one rule, the outbox asks
//! before it runs a handler, and each external handler either declares
//! here how its entries name services ([`CarriedServices`]) or is listed
//! as naming none ([`NAMES_NO_SERVICE`]); `tests/outbox_carried.rs` holds
//! every handler against the two.

use serde_json::Value;

use super::held as held_connection;
use crate::bundles::software_catalog::data_class::data_class;
use crate::outbox::{Connection, OutboxHandler};

/// The future of [`CarriedServices::services`].
pub type ServicesFuture = std::pin::Pin<Box<dyn Future<Output = laravel::Result<Vec<String>>> + Send>>;

/// How the entries of one outbox kind name the catalog services whose
/// data they carry; registered with `inventory::submit!` next to the
/// handler.
pub struct CarriedServices {
    /// The handler's kind.
    pub kind: &'static str,
    /// The references of the services an entry's payload names, such as
    /// `component:default/opac`. An error holds the entry.
    pub services: fn(Value) -> ServicesFuture,
    /// The handler asks [`super::links::held_for`] itself before any contact
    /// (link and class), and shows the reason on a row of its own; the
    /// outbox then does not ask first.
    pub asked_by_handler: bool,
}

inventory::collect!(CarriedServices);

/// The external handlers whose entries name no catalog service, each with
/// the reason. A new external handler joins here or declares
/// [`CarriedServices`].
pub const NAMES_NO_SERVICE: [(&str, &str); 7] = [
    (
        "gitlab.bi-pipelines.comment",
        "a note on a refused push, written from the platform's rules",
    ),
    ("gitlab.issue.create", "an issue of a work item, bound to a space"),
    ("gitlab.issue.update", "an issue of a work item, bound to a space"),
    ("gitlab.wiki.create", "a wiki page of a space"),
    ("gitlab.wiki.update", "a wiki page of a space"),
    ("mail.send", "a mail to a person"),
    ("mail.calendar", "an invitation to a person"),
];

/// The declaration for `kind`, if its entries name services.
#[must_use]
pub fn of(kind: &str) -> Option<&'static CarriedServices> {
    inventory::iter::<CarriedServices>
        .into_iter()
        .find(|carried| carried.kind == kind)
}

/// Why an entry of `handler` with `payload` may not leave now because of
/// a service it names, or `None` when it may. Asked before the handler
/// runs, so before any contact with the other side.
pub async fn held(handler: &OutboxHandler, payload: &Value) -> Option<String> {
    let carried = of(handler.kind).filter(|carried| !carried.asked_by_handler)?;
    let services = match (carried.services)(payload.clone()).await {
        Ok(services) => services,
        Err(error) => return Some(format!("held: the services of the entry are unknown: {error}")),
    };
    held_by_class(handler.connection, &services).await
}

/// The first reason the data class of one of `services` does not fit the
/// clearance of `connection`'s kind; a class that cannot be read holds
/// too (a service without an entry has the platform's default class).
pub async fn held_by_class(connection: Connection, services: &[String]) -> Option<String> {
    let Connection::External { kind, .. } = connection else {
        return None;
    };
    for service in services {
        let carries = match data_class(service).await {
            Ok(class) => class,
            Err(error) => return Some(format!("held: data class of `{service}` unknown: {error}")),
        };
        if let Some(reason) = held_connection(Connection::External { kind, carries }).await {
            return Some(format!("{reason}: source `{service}`"));
        }
    }
    None
}
