//! Feedback on a service draft (SLC-09.10, SLC-09.11,
//! `okf/requirements/slc/SLC-09.md`); the rules are
//! `ulb_bundle_service_catalog::feedback`.
//!
//! * **Ask:** the draft's product owner asks active persons they see (an
//!   editor also its stakeholders) a question with a deadline; each becomes a
//!   stakeholder. Not once the service is retired.
//! * **Answer:** each person asked sees the question with its deadline on
//!   the portal and answers until the end of that day in Europe/Berlin.
//! * **Read:** the answers are stored on the draft for its editors and its
//!   product owner; anyone else gets `404`, as for a missing draft. A
//!   product owner who is no editor sees only the names they may see
//!   (RCH-02).

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::{Value, json};
use ulb_bundle_service_catalog::feedback::{
    MAX_ANSWER, MAX_ASKED, MAX_OPEN, MAX_QUESTION, check_due, check_text, open,
};
use ulb_bundle_service_catalog::parties::Role;
use ulb_bundle_service_catalog::phase::Retirement;
use ulb_core::{Classified, InformationClass};

use super::{
    KEY, PREFIX, Service, ServiceFeedback, ServiceFeedbackRequest, ServiceParty, find, manages, parties, service_id,
    text,
};
use crate::models::User;
use crate::registry::navigation::PortalSection;
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

/// A question names the draft and who asked: intranet data [D].
impl Classified for ServiceFeedbackRequest {
    const CLASS: InformationClass = InformationClass::V2;
}

/// An answer is free text of a person about a draft: intranet data, like
/// the draft [D].
impl Classified for ServiceFeedback {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The library's time zone: a deadline ends with its day there.
const ZONE: &str = "Europe/Berlin";

/// The day of `at` in the library's time zone, `YYYY-MM-DD`.
#[must_use]
pub fn local_day(at: laravel::time::Timestamp) -> String {
    let zone = laravel::time::tz::TimeZone::get(ZONE).unwrap_or(laravel::time::tz::TimeZone::UTC);
    at.to_zoned_datetime(zone).strftime("%Y-%m-%d").to_string()
}

fn today() -> String {
    local_day(laravel::now().timestamp())
}

fn retired(row: &Service) -> bool {
    ulb_bundle_service_catalog::lifecycle::out_of_service(row.retirement.as_deref().and_then(Retirement::parse))
}

/// One answer as the draft's editors read it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AnswerView {
    /// `None` for a person the viewer may not see (RCH-02).
    pub user_id: Option<u64>,
    pub name: Option<String>,
    pub answer: Option<String>,
}

/// One question with its answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RequestView {
    pub id: u64,
    pub question: String,
    pub due_on: String,
    pub open: bool,
    pub answers: Vec<AnswerView>,
}

/// A person the product owner may ask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub id: u64,
    pub name: String,
}

/// The feedback of a draft for its editors and product owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Feedback {
    pub requests: Vec<RequestView>,
    /// Whether the viewer is the product owner, who asks.
    pub may_ask: bool,
    /// For the product owner: whom they may ask.
    pub choices: Vec<Choice>,
}

/// A question to the viewer, as the portal shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Asked {
    pub feedback_id: u64,
    pub service_id: String,
    pub name: String,
    pub question: String,
    pub due_on: String,
    pub open: bool,
    pub answer: Option<String>,
}

async fn product_owner(id: u64) -> laravel::Result<Option<u64>> {
    Ok(ServiceParty::query()
        .filter(ServiceParty::service_id.eq(id) & ServiceParty::role.eq(Role::ProductOwner.key()))
        .first()
        .await?
        .map(|party| party.user_id))
}

async fn stakeholders(id: u64) -> laravel::Result<BTreeSet<u64>> {
    Ok(ServiceParty::query()
        .filter(ServiceParty::service_id.eq(id) & ServiceParty::role.eq(Role::Stakeholder.key()))
        .pluck(ServiceParty::user_id)
        .await?
        .into_iter()
        .collect())
}

/// Whom the product owner `user_id` may ask about draft `id`: active
/// persons they see and, if they edit the draft, its stakeholders (whom
/// editors see, SLC-09.3); never themselves.
async fn askable(user_id: u64, id: u64, editor: bool) -> laravel::Result<BTreeSet<u64>> {
    let mut out = parties::nameable(user_id).await?;
    if editor {
        out.extend(stakeholders(id).await?);
    }
    out.remove(&user_id);
    Ok(User::query()
        .filter(User::id.is_in(out.into_iter().collect::<Vec<_>>()) & User::disabled_at.is_null())
        .pluck(User::id)
        .await?
        .into_iter()
        .collect())
}

/// How `user_id` reads the feedback of a draft.
struct Reader {
    row: Service,
    owner: bool,
    editor: bool,
}

/// The draft `id` for `user_id` if they read its feedback: an editor or
/// its product owner; `404` for anyone else.
async fn require_reader(user_id: u64, id: u64) -> laravel::Result<Reader> {
    let row = find(user_id, id).await?;
    let owner = product_owner(id).await? == Some(user_id);
    let editor = manages(user_id, row.owner_unit_id).await?;
    if !owner && !editor {
        return Err(laravel::abort_with(404, "no such service"));
    }
    Ok(Reader { row, owner, editor })
}

/// The feedback of draft `id` as `user_id` reads it.
///
/// # Errors
///
/// `404` unless they edit the draft or are its product owner; a database
/// error.
pub async fn list(user_id: u64, id: u64) -> laravel::Result<Feedback> {
    let Reader { row, owner, editor } = require_reader(user_id, id).await?;
    let today = today();
    // Editors see every person asked (stakeholders, SLC-09.3); a product
    // owner who is no editor only whom RCH-02 lets them see.
    let seen = if editor {
        None
    } else {
        Some(parties::nameable(user_id).await?)
    };
    let mut requests = Vec::new();
    for request in ServiceFeedbackRequest::query()
        .filter(ServiceFeedbackRequest::service_id.eq(id))
        .order_by(ServiceFeedbackRequest::id.desc())
        .get()
        .await?
    {
        let mut answers = Vec::new();
        for asked in ServiceFeedback::query()
            .filter(ServiceFeedback::request_id.eq(request.id))
            .order_by(ServiceFeedback::id)
            .get()
            .await?
        {
            let named = seen.as_ref().is_none_or(|seen| seen.contains(&asked.user_id));
            let person = if named { User::find(asked.user_id).await? } else { None };
            answers.push(AnswerView {
                user_id: person.as_ref().map(|person| person.id),
                name: person.map(|person| person.name),
                answer: asked.answer,
            });
        }
        requests.push(RequestView {
            open: open(&request.due_on, &today) && !retired(&row),
            id: request.id,
            question: request.question,
            due_on: request.due_on,
            answers,
        });
    }
    let mut choices = Vec::new();
    let may_ask = owner && !retired(&row);
    if may_ask {
        for person in askable(user_id, id, editor).await? {
            if let Some(user) = User::find(person).await? {
                choices.push(Choice {
                    id: user.id,
                    name: user.name,
                });
            }
        }
        choices.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    }
    Ok(Feedback {
        requests,
        may_ask,
        choices,
    })
}

/// The product owner `user_id` asks `asked` about draft `id`.
///
/// # Errors
///
/// `404` for a draft they may not read; `403` unless they are its product
/// owner; `422` for a retired service, a refused text, deadline or person,
/// or too many open questions; a database error.
pub async fn ask(user_id: u64, id: u64, question: &str, due_on: &str, asked: &[u64]) -> laravel::Result<Feedback> {
    let row = find(user_id, id).await?;
    if product_owner(id).await? != Some(user_id) {
        return Err(not_owner());
    }
    if retired(&row) {
        return Err(laravel::abort_with(
            422,
            "Der Dienst ist eingestellt; er nimmt keine Fragen mehr.",
        ));
    }
    let question = check_text(question, MAX_QUESTION).map_err(|error| laravel::abort_with(422, error))?;
    let today = today();
    check_due(due_on, &today).map_err(|error| laravel::abort_with(422, error))?;
    // The input schema holds at most MAX_ASKED ids, and fewer stay after
    // repeated ones count once.
    let asked: BTreeSet<u64> = asked.iter().copied().collect();
    if asked.is_empty() {
        return Err(laravel::abort_with(
            422,
            format!("Fragen Sie 1 bis {MAX_ASKED} Personen."),
        ));
    }
    let allowed = askable(user_id, id, manages(user_id, row.owner_unit_id).await?).await?;
    if let Some(unknown) = asked.iter().find(|person| !allowed.contains(person)) {
        // Like an unknown account: who is not seen stays unseen.
        return Err(laravel::abort_with(
            422,
            format!("Konto {unknown} kann hier nicht gefragt werden."),
        ));
    }
    let now = laravel::now().timestamp();
    laravel::db::transaction(async |_| {
        // One draft at a time: the open count holds for parallel asks.
        laravel::db::query!("SELECT id FROM services WHERE id = {id} FOR UPDATE")
            .statement()
            .await?;
        // A party change takes the same row lock: the asker is still the
        // product owner now.
        if product_owner(id).await? != Some(user_id) {
            return Err(not_owner());
        }
        let waiting: Option<i64> = laravel::db::query!(
            "SELECT count(*) FROM service_feedback_requests WHERE service_id = {id} AND due_on >= {today}"
        )
        .scalar()
        .await?;
        if usize::try_from(waiting.unwrap_or(0)).unwrap_or(usize::MAX) >= MAX_OPEN {
            return Err(laravel::abort_with(
                422,
                format!("Ein Entwurf hat höchstens {MAX_OPEN} offene Fragen; warten Sie eine Frist ab."),
            ));
        }
        let request_id: Option<i64> = laravel::db::query!(
            "INSERT INTO service_feedback_requests (service_id, question, due_on, asked_by, created_at, updated_at)
             VALUES ({id}, {question}, {due_on}, {user_id}, {now}, {now}) RETURNING id"
        )
        .scalar()
        .await?;
        let request_id = request_id.ok_or_else(|| laravel::abort(500))?;
        for person in &asked {
            let person = *person;
            laravel::db::query!(
                "INSERT INTO service_feedback (request_id, user_id, created_at, updated_at)
                 VALUES ({request_id}, {person}, {now}, {now})"
            )
            .statement()
            .await?;
            parties::add_stakeholder(id, person).await?;
        }
        Ok(())
    })
    .await?;
    list(user_id, id).await
}

fn not_owner() -> laravel::Error {
    laravel::abort_with(403, "Nur der Product Owner des Entwurfs stellt Fragen.")
}

/// Whether the draft `row` is hidden from `user_id`: its unit or the draft
/// is flagged.
async fn hidden(user_id: u64, row: &Service) -> laravel::Result<bool> {
    if crate::org::hidden_by_flag(user_id).await?.contains(&row.owner_unit_id) {
        return Ok(true);
    }
    Ok(crate::v4_flags::retain_visible(user_id, PREFIX, vec![row.id], |id| *id)
        .await?
        .is_empty())
}

/// The questions put to `user_id`, newest first.
///
/// # Errors
///
/// A database error.
pub async fn mine(user_id: u64) -> laravel::Result<Vec<Asked>> {
    let today = today();
    let mut out = Vec::new();
    for row in ServiceFeedback::query()
        .filter(ServiceFeedback::user_id.eq(user_id))
        .order_by(ServiceFeedback::id.desc())
        .get()
        .await?
    {
        let Some(request) = ServiceFeedbackRequest::find(row.request_id).await? else {
            continue;
        };
        let Some(service) = Service::find(request.service_id).await? else {
            continue;
        };
        if hidden(user_id, &service).await? {
            continue;
        }
        out.push(Asked {
            feedback_id: row.id,
            service_id: service_id(service.id),
            name: text(&service.field_values.0, "name"),
            open: open(&request.due_on, &today) && !retired(&service),
            question: request.question,
            due_on: request.due_on,
            answer: row.answer,
        });
    }
    Ok(out)
}

/// The question `feedback_id` put to `user_id`; `404` for any other.
async fn own(user_id: u64, feedback_id: u64) -> laravel::Result<(ServiceFeedbackRequest, Service)> {
    let missing = || laravel::abort_with(404, "no such question");
    let row = ServiceFeedback::find(feedback_id)
        .await?
        .filter(|row| row.user_id == user_id)
        .ok_or_else(missing)?;
    let request = ServiceFeedbackRequest::find(row.request_id)
        .await?
        .ok_or_else(missing)?;
    let service = Service::find(request.service_id).await?.ok_or_else(missing)?;
    if hidden(user_id, &service).await? {
        return Err(missing());
    }
    Ok((request, service))
}

/// `user_id` answers the question `feedback_id`; a later answer replaces
/// the earlier one until the deadline.
///
/// # Errors
///
/// `404` for a question not put to them; `422` for a refused text or a
/// passed deadline; a database error.
pub async fn answer(user_id: u64, feedback_id: u64, answer: &str) -> laravel::Result<Vec<Asked>> {
    let (request, service) = own(user_id, feedback_id).await?;
    let today = today();
    if !open(&request.due_on, &today) || retired(&service) {
        return Err(passed());
    }
    let answer = check_text(answer, MAX_ANSWER).map_err(|error| laravel::abort_with(422, error))?;
    let now = laravel::now().timestamp();
    // The deadline holds in the write too, should the day end meanwhile.
    let changed = laravel::db::query!(
        "UPDATE service_feedback SET answer = {answer}, updated_at = {now}
         WHERE id = {feedback_id} AND user_id = {user_id}
           AND EXISTS (SELECT 1 FROM service_feedback_requests r WHERE r.id = request_id AND r.due_on >= {today})"
    )
    .update()
    .await?;
    if changed == 0 {
        return Err(passed());
    }
    mine(user_id).await
}

fn passed() -> laravel::Error {
    laravel::abort_with(422, "Die Frist ist abgelaufen.")
}

inventory::submit! {
    PortalSection {
        bundle: KEY,
        key: "service_feedback",
        load: |user_id| Box::pin(async move { Ok(json!({ "questions": mine(user_id).await? })) }),
    }
}

fn service_property() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": "The service's number: SV-7 is 7" })
}

/// A question lies in no space; one not put to the caller answers `404`
/// before the switch check.
fn no_space_of_feedback(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        own(call.user.id, call.id("feedback_id")?).await?;
        Ok(None)
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.feedback", method: Method::Get, path: "/api/services/{service}/feedback",
        status: 200,
        description: "The feedback questions of a service draft with each asked person's answer (SLC-09.11), and \
            for its product owner whom they may ask. For the draft's editors and product owner; 404 for anyone else.",
        input_schema: || json!({
            "type": "object",
            "properties": { "service": service_property() },
            "required": ["service"],
            "additionalProperties": false,
        }),
        run: |call| Box::pin(async move { to_json(list(call.user.id, call.id("service")?).await?) }),
    }
}
inventory::submit! {
    CommandSpace { command: "service_catalog.feedback", space: SpaceOf::Object(super::commands::no_space_of_service) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.feedback.ask", method: Method::Post, path: "/api/services/{service}/feedback",
        status: 201,
        description: "The product owner of a service draft asks persons for feedback (SLC-09.10): a question of up \
            to 500 characters, a deadline (YYYY-MM-DD, today to a year ahead) and 1 to 30 accounts they see or \
            that are stakeholders of the draft; each becomes a stakeholder and sees the question on the portal. \
            At most 20 open questions per draft.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "service": service_property(),
                "question": { "type": "string", "minLength": 1, "maxLength": 500 },
                "due_on": { "type": "string", "pattern": "^[0-9]{4}-[0-9]{2}-[0-9]{2}$" },
                "asked": { "type": "array", "minItems": 1, "maxItems": MAX_ASKED, "items": { "type": "integer", "minimum": 1 } },
            },
            "required": ["service", "question", "due_on", "asked"],
            "additionalProperties": false,
        }),
        run: run_ask,
    }
}
inventory::submit! {
    CommandSpace {
        command: "service_catalog.feedback.ask",
        space: SpaceOf::Object(super::commands::no_space_of_service),
    }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.feedback.mine", method: Method::Get, path: "/api/service-feedback",
        status: 200,
        description: "The feedback questions put to the caller about service drafts (SLC-09.10): draft name, \
            question, deadline, whether answers are still taken and the caller's answer.",
        input_schema: || json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        run: |call| Box::pin(async move { Ok(json!({ "questions": to_json(mine(call.user.id).await?)? })) }),
    }
}
inventory::submit! { CommandSpace { command: "service_catalog.feedback.mine", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "service_catalog.feedback.mine", reason: "the caller's own questions, never who asked" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "service_catalog.feedback.answer", method: Method::Put, path: "/api/service-feedback",
        status: 200,
        description: "Answers a feedback question put to the caller (SLC-09.11), up to 2000 characters, until its \
            deadline; a later answer replaces the earlier one. The draft's editors and product owner read it.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "feedback_id": { "type": "integer", "minimum": 1, "description": "The question's number on the portal" },
                "answer": { "type": "string", "minLength": 1, "maxLength": 2000 },
            },
            "required": ["feedback_id", "answer"],
            "additionalProperties": false,
        }),
        run: run_answer,
    }
}
inventory::submit! {
    CommandSpace { command: "service_catalog.feedback.answer", space: SpaceOf::Object(no_space_of_feedback) }
}

fn run_ask(call: Call) -> CommandFuture {
    Box::pin(async move {
        let question = call
            .input
            .get("question")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let due_on = call
            .input
            .get("due_on")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let asked: Vec<u64> = call
            .input
            .get("asked")
            .and_then(Value::as_array)
            .map(|list| list.iter().filter_map(Value::as_u64).collect())
            .unwrap_or_default();
        to_json(ask(call.user.id, call.id("service")?, &question, &due_on, &asked).await?)
    })
}

fn run_answer(call: Call) -> CommandFuture {
    Box::pin(async move {
        let answer_text = call
            .input
            .get("answer")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let questions = answer(call.user.id, call.id("feedback_id")?, &answer_text).await?;
        Ok(json!({ "questions": to_json(questions)? }))
    })
}
