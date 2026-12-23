//! Extra information on catalog entities (#338, CAT-04): the fields of the
//! definition `catalog-entity-meta` (`ulb_bundle_software_catalog::meta`),
//! stored per entity reference.
//!
//! * **Confidentiality classes** (Vertraulichkeitsklassen), fields of type
//!   `confidentiality` in the definition (bundled: data, software code,
//!   documentation): the catalog entry is hidden wherever this build's zone
//!   does not admit the class governing the entry (bundled: code), the docs
//!   pages wherever it does not admit the class governing the docs
//!   (bundled: documentation); the class governing the data (bundled: data)
//!   decides connections and BI through `super::data_class` (#368); other
//!   classes are recorded and shown. V4 is refused for each.
//! * **Owning team:** an organisation unit. A team other than the one whose
//!   GitLab project holds the file is shown as a problem, not corrected.
//! * **Stakeholders:** persons and units with a role. A person is named only
//!   to whom RCH-02 shows that person (`org::persons_seen_by`); an edit
//!   keeps the persons the editor does not see.
//! * **Edit:** `software_catalog.manage` on the owning team (or, without
//!   one, on the team of the file's project, else the root); a new owning
//!   team needs the key there too.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Map, Value};
use ulb_bundle_software_catalog::meta::{self as rules, Definition, FieldType, Party, Stakeholder};

use super::models::{CatalogClassRequest, CatalogEntityMeta, CatalogSource};
use crate::models::User;
use crate::org::{OrgUnit, OrgUnitMember, load_tree, persons_seen_by};
use crate::roles::PermissionEntry;
use crate::zones::ZONE;

/// The key that lets a team edit the extra information of its entities.
pub const MANAGE: &str = "software_catalog.manage";

inventory::submit! {
    PermissionEntry {
        key: MANAGE,
        root_only: false,
        description: "Edit the extra information of software catalog entities (confidentiality classes, owning team, \
            stakeholders) whose owning team is this unit or below.",
    }
}

/// The bundled definition; `500` if it breaks its own rules (a test reads it).
///
/// # Errors
///
/// `500`.
pub fn definition() -> laravel::Result<Definition> {
    rules::bundled().map_err(|problem| laravel::abort_with(500, problem))
}

/// The stored values of every entity, by reference.
///
/// # Errors
///
/// A database error.
pub async fn all_values() -> laravel::Result<BTreeMap<String, Map<String, Value>>> {
    Ok(CatalogEntityMeta::query()
        .get()
        .await?
        .into_iter()
        .map(|row| (row.entity_ref, row.field_values.0))
        .collect())
}

/// The stored values of `reference` (empty when none are stored).
///
/// # Errors
///
/// A database error.
pub async fn values_of(reference: &str) -> laravel::Result<Map<String, Value>> {
    Ok(
        CatalogEntityMeta::first_where(CatalogEntityMeta::entity_ref.eq(reference))
            .await?
            .map(|row| row.field_values.0)
            .unwrap_or_default(),
    )
}

/// The key of the class field governing `what` in the bundled definition
/// (none only if the definition broke its rules, which a test rules out:
/// then the default class applies).
#[must_use]
pub fn governing(what: rules::Governs) -> Option<&'static str> {
    bundled().and_then(|definition| definition.governing(what))
}

fn bundled() -> Option<&'static Definition> {
    static BUNDLED: std::sync::LazyLock<Option<Definition>> = std::sync::LazyLock::new(|| rules::bundled().ok());
    BUNDLED.as_ref()
}

/// The class of `values` in the field governing `what`; a field without a
/// value takes the one it is derived from (the KPI class is the data class
/// unless set, CLS-01.2).
#[must_use]
pub fn class_for(values: &Map<String, Value>, what: rules::Governs) -> ulb_core::InformationClass {
    match (bundled(), governing(what)) {
        (Some(definition), Some(key)) => rules::class_in(definition, values, key),
        _ => ulb_core::InformationClass::default(),
    }
}

/// One class group of an entity as lists show it (CLS-01.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClassView {
    pub key: String,
    pub label: String,
    /// Such as `V2`.
    pub class: &'static str,
}

/// Every confidentiality class of `values`, in the order of the
/// definition: groups are data of the definition (CLS-01.8).
#[must_use]
pub fn classes_of(values: &Map<String, Value>) -> Vec<ClassView> {
    bundled().map_or_else(Vec::new, |definition| {
        rules::classes_in(definition, values)
            .into_iter()
            .map(|(key, label, class)| ClassView {
                key,
                label,
                class: class.label(),
            })
            .collect()
    })
}

/// Whether this build's zone admits the catalog entry of an entity with
/// `values`: the class governing the entry decides (bundled: software code).
#[must_use]
pub fn admitted(values: Option<&Map<String, Value>>) -> bool {
    ZONE.admits(values.map_or_else(Default::default, |values| class_for(values, rules::Governs::Entry)))
}

/// Whether this build's zone admits the documentation of an entity with
/// `values`: the class governing the docs decides (bundled: documentation).
#[must_use]
pub fn docs_admitted(values: &Map<String, Value>) -> bool {
    ZONE.admits(class_for(values, rules::Governs::Docs))
}

/// A unit or a person as a page names it; a person the viewer does not see
/// has neither id nor name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartyView {
    /// `person` or `unit`.
    pub kind: &'static str,
    pub id: Option<u64>,
    pub name: Option<String>,
}

/// One stakeholder as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StakeholderView {
    /// The field it is stored in.
    pub field: String,
    pub party: PartyView,
    pub role: String,
}

/// The extra information as the entity page shows it.
#[derive(Debug, Clone, Serialize)]
pub struct MetaView {
    pub definition: Definition,
    /// The values; stakeholder fields are in `stakeholders` instead.
    pub values: Map<String, Value>,
    /// Names of the units the values name, by id.
    pub units: BTreeMap<u64, String>,
    pub stakeholders: Vec<StakeholderView>,
    /// What does not fit, one sentence each.
    pub problems: Vec<String>,
    /// Whether the viewer may edit it.
    pub may_edit: bool,
    /// A class change that waits for a second person (CLS-01.7), shown to
    /// who may edit.
    pub pending: Option<PendingView>,
}

/// A class group a waiting change moves, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendingChange {
    pub key: String,
    pub label: String,
    pub before: &'static str,
    pub after: &'static str,
}

/// A class change that waits for a second person (CLS-01.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendingView {
    /// The requester's name, when the viewer sees that person (RCH-02).
    pub requested_by: Option<String>,
    /// Whether the viewer asked for it (then they may only withdraw it).
    pub own: bool,
    pub changes: Vec<PendingChange>,
    /// Whether the viewer may approve it: another holder of the key.
    pub may_approve: bool,
}

fn stakeholder_fields(definition: &Definition) -> Vec<&str> {
    definition
        .fields
        .iter()
        .filter(|field| field.kind == FieldType::Stakeholders)
        .map(|field| field.key.as_str())
        .collect()
}

fn unit_fields(definition: &Definition) -> Vec<&str> {
    definition
        .fields
        .iter()
        .filter(|field| field.kind == FieldType::OrgUnit)
        .map(|field| field.key.as_str())
        .collect()
}

async fn unit_name(id: u64) -> laravel::Result<Option<String>> {
    Ok(OrgUnit::find(id).await?.map(|unit| unit.name))
}

/// The unit whose key decides an edit: the owning team, else the team of
/// the file's project, else the root.
pub(super) async fn deciding_unit(
    values: &Map<String, Value>,
    source: Option<&CatalogSource>,
) -> laravel::Result<Option<u64>> {
    if let Some(owner) = rules::owner_of(values) {
        return Ok(Some(owner));
    }
    if let Some(unit) = source.and_then(|source| source.org_unit_id) {
        return Ok(Some(unit));
    }
    Ok(load_tree().await?.root())
}

/// Whether `user_id` holds [`MANAGE`] on `unit`.
pub(super) async fn manages(user_id: u64, unit: Option<u64>) -> laravel::Result<bool> {
    let Some(unit) = unit else { return Ok(false) };
    let tree = load_tree().await?;
    Ok(crate::roles::actor(user_id).await?.holds(&tree, MANAGE, unit))
}

/// The extra information of `reference` as `viewer_id` sees it.
///
/// # Errors
///
/// A database error.
pub async fn view(viewer_id: u64, reference: &str, source: Option<&CatalogSource>) -> laravel::Result<MetaView> {
    let definition = definition()?;
    let stored = values_of(reference).await?;
    let shown_fields = stakeholder_fields(&definition);
    let mut values = rules::check(&definition, &Map::new()).unwrap_or_default();
    values.extend(stored.clone());
    // A class stored before its field existed reads from its source (CLS-01.2).
    for field in &definition.fields {
        if let Some(from) = &field.default_from
            && !stored.contains_key(&field.key)
            && let Some(value) = values.get(from).cloned()
        {
            values.insert(field.key.clone(), value);
        }
    }
    let mut entries: Vec<(String, Stakeholder)> = Vec::new();
    for field in &shown_fields {
        values.remove(*field);
        entries.extend(
            rules::stakeholders_of(&stored, field)
                .into_iter()
                .map(|entry| ((*field).to_owned(), entry)),
        );
    }
    let hidden = crate::org::hidden_by_flag(viewer_id).await?;
    let stakeholders = stakeholder_views(viewer_id, &hidden, entries).await?;
    // A unit hidden from the viewer is not part of what they see: no id, no
    // name (#600). Saving keeps it (`keep_unseen`).
    for field in unit_fields(&definition) {
        if values
            .get(field)
            .and_then(Value::as_u64)
            .is_some_and(|id| hidden.contains(&id))
        {
            values.remove(field);
        }
    }
    let mut units = BTreeMap::new();
    for id in unit_fields(&definition)
        .iter()
        .filter_map(|field| values.get(*field).and_then(Value::as_u64))
    {
        if let Some(name) = unit_name(id).await? {
            units.insert(id, name);
        }
    }
    let problems = owner_problems(&values, source, &units, &hidden).await?;
    let may_edit = manages(viewer_id, deciding_unit(&stored, source).await?).await?;
    let pending = if may_edit {
        pending_view(viewer_id, &definition, reference, &stored).await?
    } else {
        None
    };
    Ok(MetaView {
        definition,
        values,
        units,
        stakeholders,
        problems,
        may_edit,
        pending,
    })
}

async fn pending_view(
    viewer_id: u64,
    definition: &Definition,
    reference: &str,
    stored: &Map<String, Value>,
) -> laravel::Result<Option<PendingView>> {
    let Some(request) = CatalogClassRequest::first_where(CatalogClassRequest::entity_ref.eq(reference)).await? else {
        return Ok(None);
    };
    let own = request.requested_by == viewer_id;
    let seen = persons_seen_by(viewer_id, &BTreeSet::from([request.requested_by])).await?;
    let requested_by = if seen.contains(&request.requested_by) {
        User::find(request.requested_by).await?.map(|user| user.name)
    } else {
        None
    };
    let mut after = stored.clone();
    after.extend(request.field_values.0);
    let changes = rules::class_changes(definition, stored, &after)
        .into_iter()
        .map(|change| PendingChange {
            key: change.key,
            label: change.label,
            before: change.before.label(),
            after: change.after.label(),
        })
        .collect();
    Ok(Some(PendingView {
        requested_by,
        own,
        changes,
        may_approve: !own,
    }))
}

async fn stakeholder_views(
    viewer_id: u64,
    hidden: &BTreeSet<u64>,
    entries: Vec<(String, Stakeholder)>,
) -> laravel::Result<Vec<StakeholderView>> {
    let persons: BTreeSet<u64> = entries
        .iter()
        .filter_map(|(_, entry)| match entry.party {
            Party::Person(id) => Some(id),
            Party::Unit(_) => None,
        })
        .collect();
    let seen = persons_seen_by(viewer_id, &persons).await?;
    let mut views = Vec::with_capacity(entries.len());
    for (field, entry) in entries {
        if matches!(entry.party, Party::Unit(id) if hidden.contains(&id)) {
            continue;
        }
        let party = match entry.party {
            Party::Person(id) if seen.contains(&id) => PartyView {
                kind: "person",
                id: Some(id),
                name: User::find(id).await?.map(|user| user.name),
            },
            Party::Person(_) => PartyView {
                kind: "person",
                id: None,
                name: None,
            },
            Party::Unit(id) => PartyView {
                kind: "unit",
                id: Some(id),
                name: unit_name(id).await?,
            },
        };
        views.push(StakeholderView {
            field,
            party,
            role: entry.role,
        });
    }
    Ok(views)
}

/// The owning team differs from the team of the file's GitLab project.
async fn owner_problems(
    values: &Map<String, Value>,
    source: Option<&CatalogSource>,
    units: &BTreeMap<u64, String>,
    hidden: &BTreeSet<u64>,
) -> laravel::Result<Vec<String>> {
    let (Some(owner), Some(team)) = (rules::owner_of(values), source.and_then(|source| source.org_unit_id)) else {
        return Ok(Vec::new());
    };
    if owner == team || hidden.contains(&team) {
        return Ok(Vec::new());
    }
    let owner_name = units.get(&owner).cloned().unwrap_or_else(|| format!("unit {owner}"));
    let team_name = unit_name(team).await?.unwrap_or_else(|| format!("unit {team}"));
    Ok(vec![format!(
        "the owning team {owner_name} is not {team_name}, the team whose GitLab project holds the file"
    )])
}

fn refused(refusals: &[rules::Refusal]) -> laravel::Error {
    let text: Vec<String> = refusals
        .iter()
        .map(|refusal| format!("{}: {}", refusal.field, refusal.message))
        .collect();
    laravel::abort_with(422, text.join("; "))
}

/// Every unit and person the checked values name exists.
/// A unit hidden from the editor counts as unknown (#600).
async fn check_parties(editor_id: u64, definition: &Definition, values: &Map<String, Value>) -> laravel::Result<()> {
    let hidden = crate::org::hidden_by_flag(editor_id).await?;
    for field in unit_fields(definition) {
        if let Some(id) = values.get(field).and_then(Value::as_u64)
            && (hidden.contains(&id) || OrgUnit::find(id).await?.is_none())
        {
            return Err(laravel::abort_with(422, format!("{field}: no organisation unit {id}")));
        }
    }
    for field in stakeholder_fields(definition) {
        for entry in rules::stakeholders_of(values, field) {
            let known = match entry.party {
                Party::Person(id) => User::find(id).await?.is_some(),
                Party::Unit(id) => !hidden.contains(&id) && OrgUnit::find(id).await?.is_some(),
            };
            if !known {
                return Err(laravel::abort_with(
                    422,
                    format!("{field}: names no known person or unit"),
                ));
            }
        }
    }
    Ok(())
}

/// Keeps the stakeholders of `stored` that `editor_id` does not see: an
/// edit cannot drop a person the editor was never shown.
async fn keep_unseen(
    editor_id: u64,
    definition: &Definition,
    stored: &Map<String, Value>,
    values: &mut Map<String, Value>,
) -> laravel::Result<()> {
    let hidden = crate::org::hidden_by_flag(editor_id).await?;
    // A unit hidden from the editor stays as stored, whatever the form sent
    // back for the units it showed.
    for field in unit_fields(definition) {
        if let Some(id) = stored.get(field).and_then(Value::as_u64)
            && hidden.contains(&id)
            && values.get(field).is_none_or(Value::is_null)
        {
            values.insert(field.to_owned(), serde_json::json!(id));
        }
    }
    for field in stakeholder_fields(definition) {
        let old = rules::stakeholders_of(stored, field);
        let persons: BTreeSet<u64> = old
            .iter()
            .filter_map(|entry| match entry.party {
                Party::Person(id) => Some(id),
                Party::Unit(_) => None,
            })
            .collect();
        let seen = persons_seen_by(editor_id, &persons).await?;
        let mut new = rules::stakeholders_of(values, field);
        for entry in old {
            let unseen = match entry.party {
                Party::Person(id) => !seen.contains(&id),
                Party::Unit(id) => hidden.contains(&id),
            };
            if unseen && !new.contains(&entry) {
                new.push(entry);
            }
        }
        if new.is_empty() {
            values.remove(field);
        } else {
            let value = serde_json::to_value(new).map_err(|error| laravel::abort_with(500, error.to_string()))?;
            values.insert(field.to_owned(), value);
        }
    }
    Ok(())
}

/// Replaces the extra information of `reference` by `input`, checked by the
/// definition.
///
/// # Errors
///
/// `403` without [`MANAGE`] on the deciding unit (and on a new owning
/// team); `422` for refused values or unknown parties; a database error.
pub async fn update(
    editor_id: u64,
    reference: &str,
    source: Option<&CatalogSource>,
    input: &Map<String, Value>,
) -> laravel::Result<()> {
    let definition = definition()?;
    let stored = values_of(reference).await?;
    if !manages(editor_id, deciding_unit(&stored, source).await?).await? {
        return Err(laravel::abort_with(403, format!("needs {MANAGE} on the owning team")));
    }
    let mut values = rules::check(&definition, input).map_err(|refusals| refused(&refusals))?;
    check_parties(editor_id, &definition, &values).await?;
    let new_owner = rules::owner_of(&values);
    if new_owner.is_some() && new_owner != rules::owner_of(&stored) && !manages(editor_id, new_owner).await? {
        return Err(laravel::abort_with(
            403,
            format!("needs {MANAGE} on the new owning team"),
        ));
    }
    keep_unseen(editor_id, &definition, &stored, &mut values).await?;
    if CatalogClassRequest::first_where(CatalogClassRequest::entity_ref.eq(reference))
        .await?
        .is_some()
    {
        return Err(laravel::abort_with(
            409,
            "a class change of this entity waits for a second person: approve or withdraw it first",
        ));
    }
    if rules::needs_four_eyes(&rules::class_changes(&definition, &stored, &values)) {
        // Only the classes wait (the approver sees exactly what they
        // approve); the other fields apply now with the editor's key, the
        // classes as stored.
        let (now, classes) = split_classes(&definition, &stored, &values);
        apply(editor_id, reference, &stored, &now).await?;
        return request(editor_id, reference, &classes).await;
    }
    apply(editor_id, reference, &stored, &values).await
}

/// `values` with the classes as `stored` holds them, and the class values
/// of `values` alone (CLS-01.7: a request holds only classes).
fn split_classes(
    definition: &Definition,
    stored: &Map<String, Value>,
    values: &Map<String, Value>,
) -> (Map<String, Value>, Map<String, Value>) {
    let mut now = values.clone();
    let mut classes = Map::new();
    for field in &definition.fields {
        if !matches!(field.kind, FieldType::Confidentiality { .. }) {
            continue;
        }
        if let Some(value) = values.get(&field.key) {
            classes.insert(field.key.clone(), value.clone());
        }
        match stored.get(&field.key) {
            Some(value) => now.insert(field.key.clone(), value.clone()),
            None => now.remove(&field.key),
        };
    }
    (now, classes)
}

/// Stores a change that moves a class from or to V3 as a request for a
/// second person (CLS-01.7); `409` when one waits already (one statement,
/// so two requests at once leave one).
async fn request(editor_id: u64, reference: &str, values: &Map<String, Value>) -> laravel::Result<()> {
    let json = serde_json::to_string(values).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let now = laravel::now().timestamp();
    let inserted = laravel::db::query!(
        "INSERT INTO catalog_class_requests (entity_ref, field_values, requested_by, created_at, updated_at)
         VALUES ({reference}, CAST({json} AS jsonb), {editor_id}, {now}, {now})
         ON CONFLICT (entity_ref) DO NOTHING"
    )
    .statement()
    .await?
    .rows_affected();
    if inserted == 0 {
        return Err(laravel::abort_with(
            409,
            "a class change of this entity waits for a second person already",
        ));
    }
    Ok(())
}

/// Stores `values` for `reference` and announces a data class change, in
/// one transaction.
async fn apply(
    editor_id: u64,
    reference: &str,
    stored: &Map<String, Value>,
    values: &Map<String, Value>,
) -> laravel::Result<()> {
    let changed = super::data_class::change(reference, stored, values, editor_id);
    laravel::db::transaction(async |_| {
        store(reference, values).await?;
        if let Some(changed) = &changed {
            super::data_class::announce(changed).await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await
}

/// The classes a waiting change of `reference` would set (CLS-01.7), over
/// what is stored.
///
/// # Errors
///
/// A database error.
pub async fn waiting_classes(reference: &str) -> laravel::Result<Option<Map<String, Value>>> {
    let Some(request) = CatalogClassRequest::first_where(CatalogClassRequest::entity_ref.eq(reference)).await? else {
        return Ok(None);
    };
    let mut values = values_of(reference).await?;
    values.extend(request.field_values.0);
    Ok(Some(values))
}

/// Approves the waiting class change of `reference` (CLS-01.7): another
/// holder of [`MANAGE`] on the deciding unit than who asked. The request is
/// taken in one statement, so two approvers at once apply it once.
///
/// # Errors
///
/// `404` without a waiting change, `403` for the requester or without the
/// key; a database error.
pub async fn approve(approver_id: u64, reference: &str, source: Option<&CatalogSource>) -> laravel::Result<()> {
    let stored = values_of(reference).await?;
    if !manages(approver_id, deciding_unit(&stored, source).await?).await? {
        return Err(laravel::abort_with(403, format!("needs {MANAGE} on the owning team")));
    }
    let request = CatalogClassRequest::first_where(CatalogClassRequest::entity_ref.eq(reference))
        .await?
        .ok_or_else(|| laravel::abort_with(404, "no class change waits for approval"))?;
    if request.requested_by == approver_id {
        return Err(laravel::abort_with(
            403,
            "a second person approves a class change, not who asked for it",
        ));
    }
    // The waiting classes over what is stored now: other fields changed
    // since stay as they are.
    let mut values = stored.clone();
    values.extend(request.field_values.0);
    let changed = super::data_class::change(reference, &stored, &values, approver_id);
    laravel::db::transaction(async |tx| {
        let id = request.id;
        let taken = laravel::db::query!(tx, "DELETE FROM catalog_class_requests WHERE id = {id}")
            .statement()
            .await?
            .rows_affected();
        if taken == 0 {
            return Err(laravel::abort_with(404, "no class change waits for approval"));
        }
        store(reference, &values).await?;
        if let Some(changed) = &changed {
            super::data_class::announce(changed).await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await
}

/// Withdraws the waiting class change of `reference`: who asked for it
/// (also after losing the key), or any holder of [`MANAGE`] on the deciding
/// unit (a rejection). An approval does not ask whether the requester still
/// holds the key: the approver carries the decision.
///
/// # Errors
///
/// `404` without a waiting change, `403` without the key; a database error.
pub async fn withdraw(user_id: u64, reference: &str, source: Option<&CatalogSource>) -> laravel::Result<()> {
    let stored = values_of(reference).await?;
    let own = CatalogClassRequest::first_where(CatalogClassRequest::entity_ref.eq(reference))
        .await?
        .is_some_and(|request| request.requested_by == user_id);
    if !own && !manages(user_id, deciding_unit(&stored, source).await?).await? {
        return Err(laravel::abort_with(403, format!("needs {MANAGE} on the owning team")));
    }
    let taken = laravel::db::query!("DELETE FROM catalog_class_requests WHERE entity_ref = {reference}")
        .statement()
        .await?
        .rows_affected();
    if taken == 0 {
        return Err(laravel::abort_with(404, "no class change waits for approval"));
    }
    Ok(())
}

/// Stores checked `values` for `reference` (one statement).
///
/// # Errors
///
/// A database error.
pub async fn store(reference: &str, values: &Map<String, Value>) -> laravel::Result<()> {
    let json = serde_json::to_string(values).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO catalog_entity_meta (entity_ref, field_values, created_at, updated_at)
         VALUES ({reference}, CAST({json} AS jsonb), {now}, {now})
         ON CONFLICT (entity_ref) DO UPDATE SET field_values = EXCLUDED.field_values, updated_at = EXCLUDED.updated_at"
    )
    .statement()
    .await?;
    Ok(())
}

/// A unit or person the form offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub id: u64,
    pub name: String,
}

/// What the edit form offers: every unit, and the persons `editor_id`
/// sees (RCH-02), both by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choices {
    pub units: Vec<Choice>,
    pub persons: Vec<Choice>,
}

/// The form's choices for `editor_id`.
///
/// # Errors
///
/// A database error.
pub async fn choices(editor_id: u64) -> laravel::Result<Choices> {
    let hidden = crate::org::hidden_by_flag(editor_id).await?;
    let mut units: Vec<Choice> = OrgUnit::query()
        .get()
        .await?
        .into_iter()
        .filter(|unit| !hidden.contains(&unit.id))
        .map(|unit| Choice {
            id: unit.id,
            name: unit.name,
        })
        .collect();
    units.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    let members: BTreeSet<u64> = OrgUnitMember::query()
        .pluck(OrgUnitMember::user_id)
        .await?
        .into_iter()
        .collect();
    let seen = persons_seen_by(editor_id, &members).await?;
    let mut persons = Vec::with_capacity(seen.len());
    for id in seen {
        if let Some(user) = User::find(id).await? {
            persons.push(Choice { id, name: user.name });
        }
    }
    persons.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(Choices { units, persons })
}
