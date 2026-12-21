//! The confidentiality class of each ERP artefact (CLS-02, #707,
//! `okf/requirements/cls/CLS-02.md`).
//!
//! Every new artefact of a classed type (requirements, tickets) gets a row
//! in `artifact_classes`: its class, the default it was created with (the
//! docs class of the catalog service it names, else V2) and its space. An
//! artefact without a row is V2, the class its type had before.
//!
//! Reading follows the data access rule of #366: up to V2 the sight of the
//! artefact's space is the clearance, as it was for the team's work; a V3
//! artefact needs the zone to admit V3 and the reader's V3 clearance on the
//! space's team ([`ulb_core::zone::data_access::may_view`]). A hidden
//! artefact answers like a missing one: [`hidden`] is part of
//! `crate::v4_flags::hidden`, so every read, list, search hit and badge
//! that hides a flagged artefact hides it too.
//!
//! Anyone who may edit an artefact raises its class at once ([`set_class`]);
//! lowering below the default waits for four eyes (CLS-02.7, a later slice)
//! and is refused until then.

use std::collections::{BTreeMap, BTreeSet};
use std::pin::Pin;

use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;
use serde::Serialize;
use ulb_core::zone::data_access::{Source, may_view};
use ulb_core::{Classified, InformationClass};

use crate::bundles::software_catalog::data_class;
use crate::zones::ZONE;
use ulb_bundle_software_catalog::meta::Governs;

/// The class row of one artefact.
#[model(table = "artifact_classes")]
pub struct ArtifactClass {
    pub id: u64,
    pub artifact_prefix: String,
    pub artifact_number: u64,
    pub space_id: u64,
    pub class: String,
    pub default_class: String,
    pub service_ref: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A class row names an artefact, its class and a service, never content:
/// intranet data [D]. The row of a V3 artefact exists only in zone V3.
impl Classified for ArtifactClass {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The highest class a classed artefact can carry in this zone: the
/// `ArtifactType::class` of a classed type.
pub const CEILING: InformationClass = if cfg!(feature = "zone-v3") {
    InformationClass::V3
} else {
    InformationClass::V2
};

/// The class of an artefact without a row.
pub const UNCLASSED: InformationClass = InformationClass::V2;

/// A yes or no read from the database.
pub type BoolFuture = Pin<Box<dyn Future<Output = laravel::Result<bool>> + Send>>;

/// The space of an artefact, if it exists.
pub type SpaceFuture = Pin<Box<dyn Future<Output = laravel::Result<Option<u64>>> + Send>>;

/// Whether a type is classed per artefact, and who may edit one of its
/// artefacts (raise its class, CLS-02.6).
pub struct ClassedType {
    /// Prefix of the artefact IDs, such as `REQ`.
    pub prefix: &'static str,
    /// Whether `user_id` may edit artefact `number`; `404` when they do not
    /// see it.
    pub may_edit: fn(u64, u64) -> BoolFuture,
    /// The space of artefact `number`, if it exists.
    pub space_of: fn(u64) -> SpaceFuture,
    /// Whether `user_id` reads artefact `number` whatever its class: the
    /// requester of a ticket reads their own request [V].
    pub reads_anyway: fn(u64, u64) -> BoolFuture,
}

/// For [`ClassedType::reads_anyway`]: nobody reads past the class.
pub fn nobody(_user_id: u64, _number: u64) -> BoolFuture {
    Box::pin(async { Ok(false) })
}

inventory::collect!(ClassedType);

/// The classed type of `prefix`, if it is one.
#[must_use]
pub fn classed_type(prefix: &str) -> Option<&'static ClassedType> {
    inventory::iter::<ClassedType>
        .into_iter()
        .find(|kind| kind.prefix == prefix)
}

/// The class of a stored value; an unreadable one counts as V3, so a
/// broken row hides rather than shows.
#[must_use]
pub fn parse(class: &str) -> InformationClass {
    class.parse().unwrap_or(InformationClass::V3)
}

/// `422`: `class` is not one an artefact may carry here (V1 to V3, and
/// admitted by this zone).
fn refused_class(class: InformationClass) -> laravel::Error {
    laravel::abort_with(
        422,
        format!("class: {class} is not admitted for artefacts in this zone"),
    )
}

/// Whether an artefact may carry `class` in `zone`.
#[must_use]
pub fn admitted(class: InformationClass, zone: ulb_core::Zone) -> bool {
    class != InformationClass::V4 && zone.admits(class)
}

/// The catalog reference of `service`, lower case; `422` when the catalog
/// does not hold it.
async fn known_service(service: &str) -> laravel::Result<String> {
    let unknown = || laravel::abort_with(422, format!("service: `{service}` is not in the catalog"));
    let wanted = ulb_bundle_software_catalog::EntityRef::parse_full(service).ok_or_else(unknown)?;
    let held = crate::bundles::software_catalog::entities()
        .await?
        .into_iter()
        .any(|entity| entity.reference == wanted);
    if held { Ok(wanted.to_string()) } else { Err(unknown()) }
}

/// The input property of the class a new artefact asks for (CLS-02.1);
/// none: the default.
#[must_use]
pub fn class_property() -> serde_json::Value {
    serde_json::json!({ "type": "string", "enum": ["V1", "V2", "V3"] })
}

/// The input property of the catalog service a new artefact names
/// (`component:default/opac`).
#[must_use]
pub fn service_property() -> serde_json::Value {
    serde_json::json!({ "type": "string", "minLength": 1, "maxLength": 255 })
}

/// What a create stores: the class asked for (none: the default) and the
/// service named.
#[derive(Debug, Clone, Default)]
pub struct Asked<'a> {
    pub class: Option<&'a str>,
    pub service: Option<&'a str>,
}

/// The checked class row of a new artefact before it is stored: its class
/// and default; `422` for a class below the default, not admitted here, or
/// an unknown service.
///
/// # Errors
///
/// `422`; a database error.
pub async fn check(asked: &Asked<'_>) -> laravel::Result<Checked> {
    let service = match asked.service {
        Some(service) => Some(known_service(service).await?),
        None => None,
    };
    let default = match &service {
        Some(reference) => data_class::class_of_group(reference, Governs::Docs).await?,
        None => UNCLASSED,
    };
    if !admitted(default, ZONE) {
        return Err(laravel::abort_with(
            422,
            format!("service: its docs class {default} is not admitted for artefacts in this zone",),
        ));
    }
    let class = match asked.class {
        Some(text) => text
            .parse::<InformationClass>()
            .map_err(|_| laravel::abort_with(422, format!("class: `{text}` is not V1, V2 or V3")))?,
        None => default,
    };
    if !admitted(class, ZONE) {
        return Err(refused_class(class));
    }
    if class < default {
        return Err(below_default(default));
    }
    Ok(Checked {
        class,
        default,
        service,
    })
}

/// `403` when `user_id` would store artefact class `class` in a space of
/// team `team` they could not read themselves.
///
/// # Errors
///
/// `403`; a database error.
pub async fn require_readable(user_id: u64, team: u64, class: InformationClass) -> laravel::Result<()> {
    if needs_clearance(class) && !cleared_for_v3(user_id, team).await? {
        return Err(laravel::abort_with(403, "class: above your own clearance"));
    }
    Ok(())
}

/// Whether `user_id` is cleared for V3 on team `team` in this zone.
///
/// # Errors
///
/// A database error.
pub async fn cleared_for_v3(user_id: u64, team: u64) -> laravel::Result<bool> {
    let tree = crate::org::load_tree().await?;
    let actor = crate::roles::actor(user_id).await?;
    Ok(may_view(
        &actor,
        &tree,
        ZONE,
        &[Source {
            class: InformationClass::V3,
            owner: team,
        }],
    ))
}

/// `422`: lowering below the default needs four eyes (CLS-02.7).
fn below_default(default: InformationClass) -> laravel::Error {
    laravel::abort_with(
        422,
        format!("class: below the default {default} only with a second person's approval"),
    )
}

/// A checked class row, ready to store with the artefact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub class: InformationClass,
    pub default: InformationClass,
    pub service: Option<String>,
}

/// Stores the class row of the new artefact `prefix`-`number` of space
/// `space_id`, in the caller's transaction.
///
/// # Errors
///
/// A database error.
pub async fn store(prefix: &str, number: u64, space_id: u64, checked: &Checked) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let class = checked.class.to_string();
    let default = checked.default.to_string();
    let service = checked.service.clone();
    db::query!(
        "INSERT INTO artifact_classes \
            (artifact_prefix, artifact_number, space_id, class, default_class, service_ref, created_at, updated_at) \
         VALUES ({prefix}, {number}, {space_id}, {class}, {default}, {service}, {now}, {now})"
    )
    .statement()
    .await?;
    Ok(())
}

/// The class of each of `numbers` of type `prefix`; a number without a row
/// is [`UNCLASSED`].
///
/// # Errors
///
/// A database error.
pub async fn classes_of(prefix: &str, numbers: &[u64]) -> laravel::Result<BTreeMap<u64, InformationClass>> {
    let mut classes: BTreeMap<u64, InformationClass> = numbers.iter().map(|&number| (number, UNCLASSED)).collect();
    if numbers.is_empty() {
        return Ok(classes);
    }
    for row in rows(prefix, numbers).await? {
        classes.insert(row.artifact_number, parse(&row.class));
    }
    Ok(classes)
}

async fn rows(prefix: &str, numbers: &[u64]) -> laravel::Result<Vec<ArtifactClass>> {
    ArtifactClass::query()
        .filter(ArtifactClass::artifact_prefix.eq(prefix) & ArtifactClass::artifact_number.is_in(numbers))
        .get()
        .await
}

/// Whether a class needs a clearance beyond the sight of the space: up to
/// V2 the space's sight is the clearance (the team's intranet work).
#[must_use]
pub fn needs_clearance(class: InformationClass) -> bool {
    class > InformationClass::V2
}

/// The numbers among `numbers` of type `prefix` that `user_id` may not
/// read because of their class. Without a row above V2 it reads no rights.
///
/// # Errors
///
/// A database error.
pub async fn hidden(user_id: u64, prefix: &str, numbers: &[u64]) -> laravel::Result<BTreeSet<u64>> {
    // Shortcuts only: without numbers, or for a type without classes, no
    // row exists to hide anything.
    let Some(kind) = classed_type(prefix) else {
        return Ok(BTreeSet::new());
    };
    if numbers.is_empty() {
        return Ok(BTreeSet::new());
    }
    let above: Vec<ArtifactClass> = rows(prefix, numbers)
        .await?
        .into_iter()
        .filter(|row| needs_clearance(parse(&row.class)))
        .collect();
    if above.is_empty() {
        return Ok(BTreeSet::new());
    }
    let tree = crate::org::load_tree().await?;
    let actor = crate::roles::actor(user_id).await?;
    let mut hidden = BTreeSet::new();
    for row in above {
        let team = crate::spaces::Space::find(row.space_id)
            .await?
            .map(|space| space.team_id);
        let readable = team.is_some_and(|owner| {
            may_view(
                &actor,
                &tree,
                ZONE,
                &[Source {
                    class: parse(&row.class),
                    owner,
                }],
            )
        });
        let exempt = !readable && (kind.reads_anyway)(user_id, row.artifact_number).await?;
        if !readable && !exempt {
            hidden.insert(row.artifact_number);
        }
    }
    Ok(hidden)
}

/// What a class change answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClassView {
    pub reference: String,
    pub class: &'static str,
    pub default_class: &'static str,
    pub service: Option<String>,
}

/// The class of artefact `prefix`-`number` as shown.
///
/// # Errors
///
/// A database error.
pub async fn view(prefix: &str, number: u64) -> laravel::Result<ClassView> {
    let row = rows(prefix, &[number]).await?.into_iter().next();
    Ok(ClassView {
        reference: format!("{prefix}-{number}"),
        class: row.as_ref().map_or(UNCLASSED, |row| parse(&row.class)).label(),
        default_class: row.as_ref().map_or(UNCLASSED, |row| parse(&row.default_class)).label(),
        service: row.and_then(|row| row.service_ref),
    })
}

/// Sets the class of artefact `reference` (`REQ-12`) to `class` for
/// `user_id`, who must be allowed to edit it (CLS-02.6). Raising applies
/// at once; lowering to the default or above it too; below the default it
/// is refused until four eyes exist (CLS-02.7).
///
/// # Errors
///
/// `404` for an artefact the user does not see; `403` without the right to
/// edit; `422` for a class below the default or not admitted here; a
/// database error.
pub async fn set_class(user_id: u64, reference: &str, class: &str) -> laravel::Result<ClassView> {
    let not_found = || laravel::abort_with(404, "no visible artefact");
    let (prefix, number) = reference
        .rsplit_once('-')
        .and_then(|(prefix, number)| Some((prefix, number.parse::<u64>().ok()?)))
        .ok_or_else(not_found)?;
    let kind = classed_type(prefix).ok_or_else(not_found)?;
    crate::v4_flags::ensure_visible(user_id, kind.prefix, number).await?;
    if !(kind.may_edit)(user_id, number).await? {
        return Err(laravel::abort(403));
    }
    let wanted: InformationClass = class
        .parse()
        .map_err(|_| laravel::abort_with(422, format!("class: `{class}` is not V1, V2 or V3")))?;
    if !admitted(wanted, ZONE) {
        return Err(refused_class(wanted));
    }
    let row = rows(kind.prefix, &[number]).await?.into_iter().next();
    let default = row.as_ref().map_or(UNCLASSED, |row| parse(&row.default_class));
    if wanted < default {
        return Err(below_default(default));
    }
    let now = laravel::now().timestamp();
    let text = wanted.to_string();
    let space_id = match &row {
        Some(row) => row.space_id,
        None => (kind.space_of)(number).await?.ok_or_else(not_found)?,
    };
    let team = crate::spaces::Space::find(space_id)
        .await?
        .ok_or_else(not_found)?
        .team_id;
    require_readable(user_id, team, wanted).await?;
    let prefix = kind.prefix;
    let default_text = default.to_string();
    db::query!(
        "INSERT INTO artifact_classes \
            (artifact_prefix, artifact_number, space_id, class, default_class, created_at, updated_at) \
         VALUES ({prefix}, {number}, {space_id}, {text}, {default_text}, {now}, {now}) \
         ON CONFLICT (artifact_prefix, artifact_number) DO UPDATE SET class = EXCLUDED.class, updated_at = EXCLUDED.updated_at"
    )
    .statement()
    .await?;
    view(kind.prefix, number).await
}

#[cfg(test)]
mod tests {
    use ulb_core::{Definition, InformationClass, Zone};

    use super::{ArtifactClass, admitted, needs_clearance, parse};

    #[test]
    fn class_rows_are_intranet_rows_of_zone_n() {
        assert_eq!(
            Definition::of::<ArtifactClass>("artifact_classes").check(Zone::N),
            Ok(InformationClass::V2)
        );
    }

    #[test]
    fn only_v3_needs_a_clearance_beyond_the_space() {
        assert!(!needs_clearance(InformationClass::V1));
        assert!(!needs_clearance(InformationClass::V2));
        assert!(needs_clearance(InformationClass::V3));
    }

    #[test]
    fn a_broken_class_counts_as_v3_and_v4_is_never_admitted() {
        assert_eq!(parse("V1"), InformationClass::V1);
        assert_eq!(parse("x"), InformationClass::V3);
        assert!(!admitted(InformationClass::V4, Zone::V3));
        assert!(admitted(InformationClass::V3, Zone::V3));
        assert!(!admitted(InformationClass::V3, Zone::N));
        assert!(admitted(InformationClass::V2, Zone::N));
    }
}
