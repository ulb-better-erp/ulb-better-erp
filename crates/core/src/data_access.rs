//! Data access by confidentiality class (DAC-01 to DAC-03,
//! `okf/architecture/data-access.md`, #367), free of the web framework.
//!
//! The data confidentiality class of a service decides
//!
//! * which external systems (connections) its data may move to or from:
//!   [`may_transfer`], [`link_state`];
//! * who sees BI data computed from it: [`dataset_class`], [`clearance_of`],
//!   [`may_view`].
//!
//! Every rule is a pure function of its arguments; bundles only call them.
//! Raising a class or lowering a clearance never widens what moves or shows
//! (property tests in `data_access_tests.rs`).

use crate::class::{InformationClass, Zone};
use crate::org::roles::Actor;
use crate::org::{OrgTree, UnitId};

/// Permission key: read V2 data of the services of a unit and the units
/// below it.
pub const READ_V2: &str = "data_access.read.v2";

/// Permission key: read V3 data of the services of a unit and the units
/// below it. Meaningful only in zone V3, which alone admits V3.
pub const READ_V3: &str = "data_access.read.v3";

/// Permission key, root only: lower the class a connection is cleared for
/// alone; raising it also needs a second person ([`check_clearance_change`]).
pub const CONNECTIONS_CLEAR: &str = "data_access.connections.clear";

/// The key that grants reading `class`: none for V1 (every signed-in
/// person reads open data) and none for V4 (nobody reads it, ever).
#[must_use]
pub const fn read_key(class: InformationClass) -> Option<&'static str> {
    match class {
        InformationClass::V2 => Some(READ_V2),
        InformationClass::V3 => Some(READ_V3),
        InformationClass::V1 | InformationClass::V4 => None,
    }
}

/// One service a dataset is computed from: its data class and its owning
/// unit (the unit whose clearance decides).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    /// The data confidentiality class of the service.
    pub class: InformationClass,
    /// The unit that owns the service.
    pub owner: UnitId,
}

/// Why a rule refuses.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DataAccessError {
    /// A dataset names no source service, so no class would decide it.
    #[error("a dataset needs at least one source service")]
    NoSource,
    /// The class is never processed (V4) or not admitted in this zone.
    #[error("class {0} is not admitted in this zone")]
    NotAdmitted(InformationClass),
    /// Raising a connection's clearance needs a second person.
    #[error("raising the clearance of a connection needs the approval of a second person")]
    SecondPersonNeeded,
}

/// The class of a dataset: the highest data class of its sources.
///
/// # Errors
///
/// [`DataAccessError::NoSource`] for an empty list: a dataset that names no
/// source cannot escape the rule.
pub fn dataset_class(sources: &[Source]) -> Result<InformationClass, DataAccessError> {
    sources
        .iter()
        .map(|source| source.class)
        .max()
        .ok_or(DataAccessError::NoSource)
}

/// Whether data of class `data` may move between the platform and a
/// connection cleared up to `cleared`, in `zone`: the zone admits the data
/// (so never V4, never V3 in zone N) and the data is not above the
/// clearance. Checked when a service is linked and again at every transfer.
#[must_use]
pub fn may_transfer(zone: Zone, data: InformationClass, cleared: InformationClass) -> bool {
    zone.admits(data) && data <= cleared
}

/// The state of a link between a service and a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// Data moves.
    Linked,
    /// Nothing moves; the link is kept and resumes when the classes fit.
    Suspended,
}

/// The state of a link from the current classes: [`LinkState::Linked`]
/// exactly when [`may_transfer`] holds. A raised data class or a lowered
/// clearance suspends a link without deleting it.
#[must_use]
pub fn link_state(zone: Zone, data: InformationClass, cleared: InformationClass) -> LinkState {
    if may_transfer(zone, data, cleared) {
        LinkState::Linked
    } else {
        LinkState::Suspended
    }
}

/// Checks a change of a connection's clearance from `from` to `to` in
/// `zone`. Lowering (or keeping) needs nothing more than the key the caller
/// already checked; raising needs `approved_by_second_person`, and the new
/// class must be admitted by the zone.
///
/// # Errors
///
/// [`DataAccessError::NotAdmitted`] for a class the zone does not admit,
/// [`DataAccessError::SecondPersonNeeded`] for a raise without approval.
pub fn check_clearance_change(
    zone: Zone,
    from: InformationClass,
    to: InformationClass,
    approved_by_second_person: bool,
) -> Result<(), DataAccessError> {
    if !zone.admits(to) {
        return Err(DataAccessError::NotAdmitted(to));
    }
    if to > from && !approved_by_second_person {
        return Err(DataAccessError::SecondPersonNeeded);
    }
    Ok(())
}

/// The highest class `actor` may read of the services of `unit` in `zone`:
/// V1 for everyone; a higher class when the actor holds its key (or the key
/// of a class above it) on the unit by the role rules ([`Actor::holds`],
/// which also needs sight of the unit) and the zone admits it.
#[must_use]
pub fn clearance_of(actor: &Actor, tree: &OrgTree, zone: Zone, unit: UnitId) -> InformationClass {
    let held = [InformationClass::V3, InformationClass::V2]
        .into_iter()
        .find(|&class| read_key(class).is_some_and(|key| actor.holds(tree, key, unit)))
        .unwrap_or(InformationClass::V1);
    let zone_ceiling = if zone.admits(InformationClass::V3) {
        InformationClass::V3
    } else {
        InformationClass::V2
    };
    held.min(zone_ceiling)
}

/// Whether `actor` may see a dataset computed from `sources` in `zone`: the
/// zone admits the dataset's class, and for every source the actor's
/// clearance on its owning unit is at least the source's class. A dataset
/// without sources is never shown. The release rules of reports (KPI-04,
/// KPI-05) come on top, in the metrics bundle.
#[must_use]
pub fn may_view(actor: &Actor, tree: &OrgTree, zone: Zone, sources: &[Source]) -> bool {
    dataset_class(sources).is_ok_and(|class| zone.admits(class))
        && sources
            .iter()
            .all(|source| clearance_of(actor, tree, zone, source.owner) >= source.class)
}

#[cfg(test)]
#[path = "data_access_tests.rs"]
mod tests;
