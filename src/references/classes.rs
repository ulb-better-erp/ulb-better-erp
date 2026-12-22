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
    pub proposal: Option<String>,
    pub proposal_dismissed: Option<String>,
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

tokio::task_local! {
    /// The class a door (the MCP door) is cleared for while it runs a
    /// command: an artefact above it is hidden like a missing one (CLS-02.11).
    static DOOR: InformationClass;
}

/// Runs `work` behind a door cleared up to `ceiling`: every artefact above
/// it is hidden, whatever the person's clearance.
pub async fn behind_door<F: Future>(ceiling: InformationClass, work: F) -> F::Output {
    DOOR.scope(ceiling, work).await
}

/// Whether `class` is above the door the current command runs behind (none
/// outside a door).
#[must_use]
pub fn beyond_door(class: InformationClass) -> bool {
    DOOR.try_with(|ceiling| class > *ceiling).unwrap_or(false)
}

/// The model of an MCP client the current command answers (CLS-03.8): what
/// the person reads but the model is not cleared for is hidden from them in
/// this call and noted, so a single answer can name it.
pub struct ModelGate {
    user_id: u64,
    ceiling: InformationClass,
    refused: std::sync::Mutex<Vec<(String, u64)>>,
}

tokio::task_local! {
    static MODEL: Option<ModelGate>;
}

/// Runs `work` for `user_id` through a model cleared up to `ceiling`;
/// answers its output and the artefacts hidden only for the model, in the
/// order they were met.
pub async fn for_model<F: Future>(user_id: u64, ceiling: InformationClass, work: F) -> (F::Output, Vec<(String, u64)>) {
    let gate = ModelGate {
        user_id,
        ceiling,
        refused: std::sync::Mutex::new(Vec::new()),
    };
    MODEL
        .scope(Some(gate), async {
            let output = work.await;
            let refused = MODEL.with(|gate| {
                gate.as_ref()
                    .map(|gate| {
                        std::mem::take(&mut *gate.refused.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
                    })
                    .unwrap_or_default()
            });
            (output, refused)
        })
        .await
}

/// Whether the model the current command answers is not cleared for
/// `class`, read by `user_id`; notes artefact `prefix`-`number` when so.
fn refused_by_model(user_id: u64, class: InformationClass, prefix: &str, number: u64) -> bool {
    MODEL
        .try_with(|gate| match gate {
            Some(gate) if gate.user_id == user_id && class > gate.ceiling => {
                gate.refused
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push((prefix.to_owned(), number));
                true
            }
            _ => false,
        })
        .unwrap_or(false)
}

/// The class mail is cleared for: nothing above it leaves by mail.
pub const MAIL: InformationClass = InformationClass::V2;

/// Whether a mail to `user_id` about artefact `prefix`-`number` must not
/// go out: they cannot read it (its class, a flag), or it is above what
/// mail is cleared for ([`MAIL`]), even when they read it in the platform.
///
/// # Errors
///
/// A database error.
pub async fn mail_hides(user_id: u64, prefix: &str, number: u64) -> laravel::Result<bool> {
    // A mail does not go to the model of the call that sends it.
    Ok(!MODEL
        .scope(
            None,
            behind_door(MAIL, crate::v4_flags::hidden(user_id, prefix, &[number])),
        )
        .await?
        .is_empty())
}

/// The class of an artefact without a row.
pub const UNCLASSED: InformationClass = InformationClass::V2;

/// A yes or no read from the database.
pub type BoolFuture = Pin<Box<dyn Future<Output = laravel::Result<bool>> + Send>>;

/// The space of an artefact, if it exists.
pub type SpaceFuture = Pin<Box<dyn Future<Output = laravel::Result<Option<u64>>> + Send>>;

/// The numbers of the artefacts of one type in a space.
pub type NumbersFuture = Pin<Box<dyn Future<Output = laravel::Result<Vec<u64>>> + Send>>;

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
    /// The artefacts of the type in space `space_id`.
    pub in_space: fn(u64) -> NumbersFuture,
    /// Whether `user_id` reads artefact `number` whatever its class: the
    /// requester of a ticket reads their own request [V].
    pub reads_anyway: fn(u64, u64) -> BoolFuture,
    /// The highest class an artefact of the type may carry.
    pub ceiling: InformationClass,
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
pub async fn check(asked: &Asked<'_>, space: InformationClass, ceiling: InformationClass) -> laravel::Result<Checked> {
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
    // Everything in a V3 space is V3 [V]; below that the space's class is
    // the intranet and the artefact's own class stands.
    let default = if needs_clearance(space) {
        default.max(space)
    } else {
        default
    };
    if default > ceiling {
        return Err(laravel::abort_with(
            422,
            format!("space: a {space} space holds no artefact of this kind, which holds nothing above {ceiling}"),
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
    if class > ceiling {
        return Err(above_ceiling(ceiling));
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

/// `422`: the type keeps nothing above `ceiling` (a wiki page lives in
/// GitLab, which is cleared up to V2).
fn above_ceiling(ceiling: InformationClass) -> laravel::Error {
    laravel::abort_with(
        422,
        format!("class: this kind of artefact holds nothing above {ceiling}"),
    )
}

/// `422`: lowering below the default needs four eyes (CLS-02.7).
fn below_default(default: InformationClass) -> laravel::Error {
    laravel::abort_with(
        422,
        format!("class: below the default {default} only with a reason and a second person's approval"),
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

/// Space `space_id` was raised to `class`: every artefact in it is raised
/// to at least `class`, its default too, so the class shown, the class
/// enforced and the class that travels with a routed artefact agree
/// (CLS-02.5). Runs in the caller's transaction.
///
/// # Errors
///
/// A database error.
pub async fn raise_space(space_id: u64, class: InformationClass) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let class = class.to_string();
    for kind in inventory::iter::<ClassedType> {
        let prefix = kind.prefix;
        for number in (kind.in_space)(space_id).await? {
            db::query!(
                "INSERT INTO artifact_classes \
                    (artifact_prefix, artifact_number, space_id, class, default_class, service_ref, created_at, updated_at) \
                 VALUES ({prefix}, {number}, {space_id}, {class}, {class}, NULL, {now}, {now}) \
                 ON CONFLICT (artifact_prefix, artifact_number) DO UPDATE SET \
                    class = GREATEST(artifact_classes.class, EXCLUDED.class), \
                    default_class = GREATEST(artifact_classes.default_class, EXCLUDED.default_class), \
                    updated_at = EXCLUDED.updated_at"
            )
            .statement()
            .await?;
        }
    }
    Ok(())
}

/// The class of each of `numbers` of type `prefix`; a number without a row
/// is [`UNCLASSED`].
///
/// # Errors
///
/// A database error.
pub async fn classes_of(prefix: &str, numbers: &[u64]) -> laravel::Result<BTreeMap<u64, InformationClass>> {
    Ok(effective(prefix, numbers)
        .await?
        .into_iter()
        .map(|(number, found)| (number, found.class))
        .collect())
}

/// The class of one artefact as it counts: its row (none is
/// [`UNCLASSED`]), at least V3 in a V3 space (CLS-02.5).
struct Effective {
    class: InformationClass,
    default: InformationClass,
    space_id: Option<u64>,
    /// The team of the space, when the space is V3.
    secret_team: Option<u64>,
    service: Option<String>,
    /// The kinds of personal data the check found, while it proposes V3.
    proposal: Option<String>,
}

/// The class of each of `numbers` of type `prefix` as it counts. The one
/// rule that reads, shows, mails and changes classes, so the class shown
/// is the class enforced.
async fn effective(prefix: &str, numbers: &[u64]) -> laravel::Result<BTreeMap<u64, Effective>> {
    let mut found = BTreeMap::new();
    if numbers.is_empty() {
        return Ok(found);
    }
    let secret_spaces: BTreeMap<u64, u64> = crate::spaces::Space::query()
        .filter(crate::spaces::Space::class.eq(InformationClass::V3.label()))
        .get()
        .await?
        .into_iter()
        .map(|space| (space.id, space.team_id))
        .collect();
    let mut stored: BTreeMap<u64, ArtifactClass> = rows(prefix, numbers)
        .await?
        .into_iter()
        .map(|row| (row.artifact_number, row))
        .collect();
    // Row-less artefacts in a V3 space: one query per V3 space, not one
    // per artefact.
    let mut in_secret: BTreeMap<u64, u64> = BTreeMap::new();
    if let Some(kind) = classed_type(prefix)
        && numbers.iter().any(|number| !stored.contains_key(number))
    {
        for &space in secret_spaces.keys() {
            for number in (kind.in_space)(space).await? {
                in_secret.insert(number, space);
            }
        }
    }
    // Each number once: a repeated one never overwrites what was found.
    let numbers: BTreeSet<u64> = numbers.iter().copied().collect();
    for number in numbers {
        let (class, default, space_id, service, proposal) = match stored.remove(&number) {
            Some(row) => (
                parse(&row.class),
                parse(&row.default_class),
                Some(row.space_id),
                row.service_ref,
                row.proposal,
            ),
            None => (UNCLASSED, UNCLASSED, in_secret.get(&number).copied(), None, None),
        };
        let secret_team = space_id.and_then(|space| secret_spaces.get(&space).copied());
        let floor = if secret_team.is_some() {
            InformationClass::V3
        } else {
            InformationClass::V1
        };
        found.insert(
            number,
            Effective {
                class: class.max(floor),
                default: default.max(floor),
                space_id,
                secret_team,
                service,
                proposal,
            },
        );
    }
    Ok(found)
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
    let Some(kind) = classed_type(prefix) else {
        return Ok(BTreeSet::new());
    };
    let mut hidden = BTreeSet::new();
    let mut who = None;
    for (number, found) in effective(prefix, numbers).await? {
        let class = found.class;
        if beyond_door(class) {
            hidden.insert(number);
            continue;
        }
        // What the person may not read is hidden and never noted: the
        // model's refusal names only what the person reads (CLS-03.7).
        if (needs_clearance(class) && !Box::pin(readable(user_id, kind, class, &found, number, &mut who)).await?)
            || refused_by_model(user_id, class, prefix, number)
        {
            hidden.insert(number);
        }
    }
    Ok(hidden)
}

type Who = Option<(ulb_core::org::OrgTree, ulb_core::org::roles::Actor)>;

/// Whether `user_id` may read artefact `number` of class `class` (above V2)
/// by the rights in its space's team, or anyway.
async fn readable(
    user_id: u64,
    kind: &ClassedType,
    class: InformationClass,
    found: &Effective,
    number: u64,
    who: &mut Who,
) -> laravel::Result<bool> {
    {
        if who.is_none() {
            *who = Some((crate::org::load_tree().await?, crate::roles::actor(user_id).await?));
        }
        let team = match (found.secret_team, found.space_id) {
            (Some(team), _) => Some(team),
            (None, Some(space)) => crate::spaces::Space::find(space).await?.map(|space| space.team_id),
            (None, None) => None,
        };
        let readable = match (&*who, team) {
            (Some((tree, actor)), Some(owner)) => may_view(actor, tree, ZONE, &[Source { class, owner }]),
            _ => false,
        };
        Ok(readable || (kind.reads_anyway)(user_id, number).await?)
    }
}

/// What a class change answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClassView {
    pub reference: String,
    pub class: &'static str,
    pub default_class: &'static str,
    pub service: Option<String>,
    /// The personal data check's proposal (CLS-02.8), while the class is
    /// below it.
    pub proposal: Option<Proposal>,
    /// Which models may help with it (CLS-03.9).
    pub ai: crate::outbox::connections::ai_calls::AiHelp,
}

/// What the personal data check proposes: a class and the kinds of
/// personal data it found, never the values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Proposal {
    pub class: &'static str,
    pub kinds: Vec<String>,
    /// Whether the class can be accepted here: this zone admits it and the
    /// type carries it (a wiki page lives in GitLab, cleared up to V2); if
    /// not, the personal data has to leave the text.
    pub acceptable: bool,
}

/// The class of artefact `prefix`-`number` as shown.
///
/// # Errors
///
/// A database error.
pub async fn view(prefix: &str, number: u64) -> laravel::Result<ClassView> {
    let found = effective(prefix, &[number]).await?.remove(&number);
    let class = found.as_ref().map_or(UNCLASSED, |found| found.class);
    let proposal = found
        .as_ref()
        .and_then(|found| found.proposal.as_deref())
        .filter(|_| class < super::personal_data::PROPOSED)
        .map(|kinds| Proposal {
            class: super::personal_data::PROPOSED.label(),
            kinds: kinds.split(',').map(str::to_owned).collect(),
            acceptable: admitted(super::personal_data::PROPOSED, ZONE)
                && classed_type(prefix).is_some_and(|kind| kind.ceiling >= super::personal_data::PROPOSED),
        });
    Ok(ClassView {
        reference: format!("{prefix}-{number}"),
        class: class.label(),
        default_class: found.as_ref().map_or(UNCLASSED, |found| found.default).label(),
        service: found.and_then(|found| found.service),
        proposal,
        ai: crate::outbox::connections::ai_calls::help_for(class).await?,
    })
}

/// One artefact whose class someone changes, checked up to the class asked
/// for: visible, editable by them, the class admitted here and under the
/// type's ceiling.
pub(crate) struct Target {
    pub(crate) kind: &'static ClassedType,
    pub(crate) number: u64,
    pub(crate) wanted: InformationClass,
    pub(crate) default: InformationClass,
    pub(crate) space_id: u64,
    pub(crate) team: u64,
    /// Whether its space is V3, which keeps everything in it V3.
    pub(crate) secret_space: bool,
}

/// `(prefix, number)` of an artefact ID such as `REQ-12`, if a classed type.
pub(crate) fn classed_reference(reference: &str) -> laravel::Result<(&'static ClassedType, u64)> {
    let not_found = || laravel::abort_with(404, "no visible artefact");
    let (prefix, number) = reference
        .rsplit_once('-')
        .and_then(|(prefix, number)| Some((prefix, number.parse::<u64>().ok()?)))
        .ok_or_else(not_found)?;
    Ok((classed_type(prefix).ok_or_else(not_found)?, number))
}

/// The artefact `reference` as `user_id` changes it to `class`.
///
/// # Errors
///
/// `404` for an artefact the user does not see; `403` without the right to
/// edit; `422` for a class not admitted here or above the type's ceiling; a
/// database error.
pub(crate) async fn target(user_id: u64, reference: &str, class: &str) -> laravel::Result<Target> {
    let not_found = || laravel::abort_with(404, "no visible artefact");
    let (kind, number) = classed_reference(reference)?;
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
    if wanted > kind.ceiling {
        return Err(above_ceiling(kind.ceiling));
    }
    let found = effective(kind.prefix, &[number])
        .await?
        .remove(&number)
        .ok_or_else(not_found)?;
    let space_id = match found.space_id {
        Some(space) => space,
        None => (kind.space_of)(number).await?.ok_or_else(not_found)?,
    };
    let team = crate::spaces::Space::find(space_id)
        .await?
        .ok_or_else(not_found)?
        .team_id;
    Ok(Target {
        kind,
        number,
        wanted,
        default: found.default,
        space_id,
        team,
        secret_space: found.secret_team.is_some(),
    })
}

/// Stores `class` as the class of `target`, keeping its default, in the
/// caller's transaction.
///
/// # Errors
///
/// A database error.
pub(crate) async fn write_class(target: &Target, class: InformationClass) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let (prefix, number, space_id) = (target.kind.prefix, target.number, target.space_id);
    let text = class.to_string();
    let default_text = target.default.to_string();
    db::query!(
        "INSERT INTO artifact_classes \
            (artifact_prefix, artifact_number, space_id, class, default_class, created_at, updated_at) \
         VALUES ({prefix}, {number}, {space_id}, {text}, {default_text}, {now}, {now}) \
         ON CONFLICT (artifact_prefix, artifact_number) DO UPDATE SET \
            class = EXCLUDED.class, default_class = EXCLUDED.default_class, \
            proposal = CASE WHEN EXCLUDED.class = 'V3' THEN NULL ELSE artifact_classes.proposal END, \
            updated_at = EXCLUDED.updated_at"
    )
    .statement()
    .await?;
    Ok(())
}

/// Sets the class of artefact `reference` (`REQ-12`) to `class` for
/// `user_id`, who must be allowed to edit it (CLS-02.6). Raising applies
/// at once; lowering to the default or above it too; below the default it
/// takes a request with a reason that a second person approves
/// (CLS-02.7, [`super::lowering`]).
///
/// # Errors
///
/// `404` for an artefact the user does not see; `403` without the right to
/// edit or above their own clearance; `422` for a class below the default
/// or not admitted here; a database error.
pub async fn set_class(user_id: u64, reference: &str, class: &str) -> laravel::Result<ClassView> {
    let target = target(user_id, reference, class).await?;
    if target.wanted < target.default {
        return Err(below_default(target.default));
    }
    require_readable(user_id, target.team, target.wanted).await?;
    db::transaction(async |_| {
        // A class set directly replaces a lowering that still waits; the
        // request row first, in the same order as an approval.
        super::lowering::supersede(target.kind.prefix, target.number).await?;
        write_class(&target, target.wanted).await
    })
    .await?;
    view(target.kind.prefix, target.number).await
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
