//! A change of an entity as a merge request (#339, CAT-03): the form's
//! edit is checked against the stored entity, recorded with an outbox
//! entry in one transaction, and delivered as branch, commit and merge
//! request in the project the entity was read from
//! (`ulb_bundle_software_catalog::change`). The platform never merges; the
//! catalog reads the new file once the merge request is merged.
//!
//! * Only entities read from a GitLab project; the target is that
//!   project's default branch, never chosen in the form.
//! * `software_catalog.manage` on the deciding unit (as for the extra
//!   information), at most [`PER_HOUR`] changes per account and hour.
//! * The merge request names the account that asked; the commit is made
//!   with the platform's token.

use laravel::db;
use laravel::model::create;
use serde::Serialize;
use serde_json::{Map, Value, json};
use ulb_bundle_gitlab_sync::api::{self, Failure};
use ulb_bundle_gitlab_sync::items::worth_retrying;
use ulb_bundle_software_catalog::change::{self as rules, EditField, MergeRequest, Plan};
use ulb_bundle_software_catalog::{Entity, EntityRef};
use ulb_core::outbox::Outcome;

use super::meta::{self, MANAGE};
use super::models::{CatalogChange, CatalogEntity, CatalogSource};
use crate::bundles::gitlab_sync::settings::connect;
use crate::bundles::gitlab_sync::transport::Http;
use crate::models::User;
use crate::outbox::{Delivery, HandlerFuture, OutboxHandler};

/// Outbox kind: open the merge request of a change.
pub const KIND: &str = "gitlab.catalog.merge-request";

/// The connection the merge request goes over; the handler declares it and
/// `open` asks for the service's link to it, so both use the same value.
const CONNECTION: crate::outbox::Connection = crate::outbox::connections::GITLAB;

inventory::submit! { OutboxHandler {
    kind: KIND,
    run: deliver,
    connection: CONNECTION,
} }

/// A change waiting in the outbox.
pub const PENDING: &str = "pending";
/// Its merge request is open.
pub const OPENED: &str = "opened";
/// Merged: the next read takes the file.
pub const MERGED: &str = "merged";
/// Closed without merging.
pub const CLOSED: &str = "closed";
/// GitLab refused it for good; `problem` says why.
pub const FAILED: &str = "failed";

/// Most changes one account asks for in an hour.
pub const PER_HOUR: i64 = 20;

/// Changes an entity page lists, newest first.
const SHOWN: u64 = 10;

/// A change as the entity page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChangeView {
    pub number: u64,
    pub state: String,
    pub url: Option<String>,
    pub problem: Option<String>,
}

impl From<CatalogChange> for ChangeView {
    fn from(row: CatalogChange) -> Self {
        Self {
            number: row.id,
            state: row.state,
            url: row
                .merge_request_url
                .filter(|url| ulb_bundle_software_catalog::entity::is_web_url(url)),
            problem: row.problem,
        }
    }
}

/// The latest changes of `reference`, newest first.
///
/// # Errors
///
/// A database error.
pub async fn changes_of(reference: &str) -> laravel::Result<Vec<ChangeView>> {
    let rows = CatalogChange::query()
        .filter(CatalogChange::entity_ref.eq(reference))
        .order_by(CatalogChange::id.desc())
        .limit(SHOWN)
        .get()
        .await?;
    Ok(rows.into_iter().map(ChangeView::from).collect())
}

/// One form field with its current value.
#[derive(Debug, Clone, Serialize)]
pub struct FieldView {
    #[serde(flatten)]
    pub field: EditField,
    pub value: Value,
}

/// An entity a reference field may point to.
#[derive(Debug, Clone, Serialize)]
pub struct Suggestion {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
}

/// The change form: the kind's fields and the catalog's entities to pick.
#[derive(Debug, Clone, Serialize)]
pub struct Form {
    pub fields: Vec<FieldView>,
    pub suggestions: Vec<Suggestion>,
}

/// The GitLab project of an entity's source, if it was read from one.
fn project_of(source: Option<&CatalogSource>) -> Option<u64> {
    source.and_then(|source| source.gitlab_project_id)
}

/// Whether `editor_id` may ask for a change of the entity: read from a
/// GitLab project, and the key on the deciding unit.
///
/// # Errors
///
/// A database error.
pub async fn may_change(editor_id: u64, reference: &str, source: Option<&CatalogSource>) -> laravel::Result<bool> {
    if project_of(source).is_none() {
        return Ok(false);
    }
    let values = meta::values_of(reference).await?;
    meta::manages(editor_id, meta::deciding_unit(&values, source).await?).await
}

/// The form for `entity`, its fields filled from the stored document.
#[must_use]
pub fn form(entity: &Entity, all: &[Entity]) -> Option<Form> {
    let fields = rules::editable(entity.kind?)
        .into_iter()
        .map(|field| FieldView {
            value: rules::value_of(&entity.document, &field),
            field,
        })
        .collect();
    let suggestions = all
        .iter()
        .map(|other| Suggestion {
            reference: other.reference.to_string(),
            title: other.text("metadata.title").unwrap_or(&other.reference.name).to_owned(),
        })
        .collect();
    Some(Form { fields, suggestions })
}

fn refused(problems: &[ulb_bundle_software_catalog::Problem]) -> laravel::Error {
    let text: Vec<String> = problems.iter().map(ToString::to_string).collect();
    laravel::abort_with(422, text.join("; "))
}

/// Records a change of `entity` by `editor_id`: checked, then stored with
/// its outbox entry in one transaction.
///
/// # Errors
///
/// `422` for an entity not read from a GitLab project, a refused edit or
/// one that changes nothing; `403` without [`MANAGE`] on the deciding
/// unit; `429` over [`PER_HOUR`]; a database error.
pub async fn request(editor_id: u64, entity: &Entity, edit: &Map<String, Value>) -> laravel::Result<ChangeView> {
    let reference = entity.reference.to_string();
    let row = CatalogEntity::first_where(CatalogEntity::entity_ref.eq(reference.as_str())).await?;
    let source = match &row {
        Some(row) => CatalogSource::first_where(CatalogSource::source.eq(row.source.as_str())).await?,
        None => None,
    };
    let Some(project) = project_of(source.as_ref()) else {
        return Err(laravel::abort_with(
            422,
            "the entity is not read from a GitLab project: a change needs the project's catalog-info.yaml",
        ));
    };
    if !may_change(editor_id, &reference, source.as_ref()).await? {
        return Err(laravel::abort_with(403, format!("needs {MANAGE} on the owning team")));
    }
    let edited = rules::apply(&entity.document, edit).map_err(|problems| refused(&problems))?;
    if edited == entity.document {
        return Err(laravel::abort_with(422, "the edit changes nothing"));
    }
    let now = laravel::now().timestamp();
    let recent: Option<i64> = db::query!(
        "SELECT count(*) FROM catalog_changes WHERE requested_by = {editor_id}
             AND created_at > {now} - interval '1 hour'"
    )
    .scalar()
    .await?;
    if recent.unwrap_or_default() >= PER_HOUR {
        return Err(laravel::abort_with(
            429,
            format!("at most {PER_HOUR} catalog changes per hour"),
        ));
    }
    record(editor_id, &entity.reference, project, edit).await
}

async fn record(
    editor_id: u64,
    reference: &EntityRef,
    project: u64,
    edit: &Map<String, Value>,
) -> laravel::Result<ChangeView> {
    db::transaction(async |_| {
        let mut row = create!(CatalogChange {
            entity_ref: reference.to_string(),
            gitlab_project_id: project,
            requested_by: editor_id,
            edit: laravel::db::Json(edit.clone()),
            state: PENDING
        })
        .await?;
        let branch = rules::branch_name(reference, row.id);
        laravel::model::update!(row { branch: Some(branch) }).await?;
        crate::outbox::record(KIND, &format!("{KIND}:CAT-{}", row.id), &json!({ "change": row.id })).await?;
        Ok::<_, laravel::Error>(ChangeView::from(row))
    })
    .await
}

#[derive(Debug, serde::Deserialize)]
struct Payload {
    change: u64,
}

inventory::submit! { crate::outbox::connections::carried::CarriedServices {
    kind: KIND,
    services: |payload| Box::pin(async move {
        let change = payload["change"].as_u64().unwrap_or_default();
        Ok(CatalogChange::find(change).await?.map(|row| row.entity_ref).into_iter().collect())
    }),
    asked_by_handler: true,
} }

fn deliver(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        let Ok(payload) = serde_json::from_value::<Payload>(delivery.payload) else {
            return Outcome::Reject("payload is no catalog change".to_owned());
        };
        open(payload.change)
            .await
            .unwrap_or_else(|error| Outcome::Retry(format!("database: {error}")))
    })
}

/// The transport, or a retry: GitLab may be configured later.
fn gitlab() -> Result<Http, Outcome> {
    connect()
        .map(|(_, http)| http)
        .map_err(|_| Outcome::Retry("GitLab is not configured".to_owned()))
}

async fn open(number: u64) -> laravel::Result<Outcome> {
    let Some(row) = CatalogChange::find(number).await? else {
        return Ok(Outcome::Reject(format!("CAT-{number} is gone")));
    };
    if row.state != PENDING {
        return Ok(Outcome::Delivered);
    }
    let Some(reference) = EntityRef::parse_full(&row.entity_ref) else {
        return Ok(Outcome::Reject(format!("{} is no reference", row.entity_ref)));
    };
    // Data of this service goes to GitLab only while it is linked and its
    // class fits the clearance: wait before any contact.
    if let Some(reason) = crate::outbox::connections::links::held_for(CONNECTION, &row.entity_ref).await {
        // The requester sees on the change why it waits; it stays pending.
        let mut row = row;
        laravel::model::update!(row {
            problem: Some(reason.clone())
        })
        .await?;
        return Ok(Outcome::Retry(reason));
    }
    let http = match gitlab() {
        Ok(http) => http,
        Err(outcome) => return Ok(outcome),
    };
    let author = User::find(row.requested_by)
        .await?
        .map_or_else(|| format!("Konto {}", row.requested_by), |user| user.name);
    let plan = Plan {
        number: row.id,
        project: row.gitlab_project_id,
        reference,
        edit: row.edit.0.clone(),
        author,
    };
    match rules::ensure(&http, &plan).await {
        Ok(request) => {
            take(row, &request).await?;
            Ok(Outcome::Delivered)
        }
        Err(failure) if worth_retrying(&failure) => Ok(Outcome::Retry(failure.to_string())),
        Err(failure) => {
            let mut row = row;
            laravel::model::update!(row {
                state: FAILED,
                problem: Some(failure.to_string())
            })
            .await?;
            Ok(Outcome::Reject(failure.to_string()))
        }
    }
}

/// The platform's state of GitLab's merge request state.
#[must_use]
pub fn state_of(request: &MergeRequest) -> &'static str {
    match request.state.as_str() {
        "merged" => MERGED,
        "closed" => CLOSED,
        _ => OPENED,
    }
}

async fn take(row: CatalogChange, request: &MergeRequest) -> laravel::Result<()> {
    let mut row = row;
    laravel::model::update!(row {
        state: state_of(request),
        merge_request_iid: Some(request.iid),
        merge_request_url: Some(request.web_url.clone()),
        problem: None
    })
    .await?;
    Ok(())
}

/// Asks GitLab for the state of every open merge request of a change
/// (with the catalog's read); the number whose state changed. A failure
/// leaves a change as it is: the next run asks again.
///
/// # Errors
///
/// A database error.
pub async fn refresh(http: &Http) -> laravel::Result<usize> {
    let open = CatalogChange::query()
        .filter(CatalogChange::state.eq(OPENED))
        .get()
        .await?;
    let mut changed = 0;
    for row in open {
        let Some(iid) = row.merge_request_iid else { continue };
        let asked: Result<MergeRequest, Failure> =
            api::fetch(http, &rules::merge_request(row.gitlab_project_id, iid)).await;
        if let Ok(request) = asked
            && state_of(&request) != row.state
        {
            take(row, &request).await?;
            changed += 1;
        }
    }
    Ok(changed)
}
