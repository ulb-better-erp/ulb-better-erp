//! Calendar entries through Exchange (#42, SVC-05): a bundle plans an
//! appointment with [`schedule`] or calls it off with [`cancel`], inside
//! the transaction of its own change. The row in
//! `mail_gateway_appointments` is the platform's appointment; the outbox
//! kind `mail.calendar` brings the calendar of the function account
//! (`MAIL_GATEWAY_CALENDAR`) in step with it through the EWS adapter.
//!
//! ```ignore
//! mail_gateway::schedule_appointment("cadences:meeting:12", &appointment).await?;
//! mail_gateway::cancel_appointment("cadences:meeting:12").await?;
//! ```
//!
//! Every change counts up the row's version and records one entry
//! (`calendar-{key}-{version}`). A delivery writes the row as it is then,
//! so an older entry that comes late finds Exchange in step and does
//! nothing. The platform reads no calendar: what the platform shows comes
//! from its rows alone (`ulb_bundle_mail_gateway::calendar`).

use laravel::db;
use serde_json::json;
use ulb_bundle_mail_gateway::address::Address;
use ulb_bundle_mail_gateway::calendar::{self as rules, Appointment, ITEM_NOT_FOUND, Step};
use ulb_bundle_mail_gateway::ews::EwsError;
use ulb_core::outbox::Outcome;

use super::MailAppointment;
use super::config::{Calendar, settings};
use crate::outbox::{self, Delivery, HandlerFuture, OutboxHandler, Recorded};

/// The outbox kind that brings one appointment to Exchange.
pub const CALENDAR: &str = "mail.calendar";

/// Most requests one delivery sends (find, then create or update, and a
/// create after an item that was deleted in Outlook).
const STEPS_MAX: usize = 4;

inventory::submit! { OutboxHandler {
    kind: CALENDAR,
    run: deliver,
    connection: crate::outbox::Connection::External { kind: "mail", carries: ulb_core::InformationClass::V2 },
} }

fn unprocessable(error: impl ToString) -> laravel::Error {
    laravel::abort_with(422, error.to_string())
}

async fn record(key: &str, version: i64) -> laravel::Result<Recorded> {
    outbox::record(
        CALENDAR,
        &format!("calendar-{key}-{version}"),
        &json!({ "key": key, "version": version }),
    )
    .await
}

/// Plans or changes the appointment `key`; call it inside the transaction
/// of the change that causes it. A cancelled appointment planned again
/// comes back.
///
/// # Errors
///
/// `422` for a bad key or appointment; database errors.
pub async fn schedule(key: &str, appointment: &Appointment) -> laravel::Result<Recorded> {
    rules::check_key(key).map_err(unprocessable)?;
    appointment.check().map_err(unprocessable)?;
    let (key, appointment) = (key.to_owned(), appointment.clone());
    db::transaction(async move |_tx| {
        let attendees = serde_json::to_string(&appointment.attendees)
            .map_err(|error| laravel::abort_with(500, error.to_string()))?;
        let (subject, text, start, end, location) = (
            &appointment.subject,
            &appointment.text,
            &appointment.start,
            &appointment.end,
            &appointment.location,
        );
        let now = laravel::now().timestamp();
        let version: Option<i64> = db::query!(
            "INSERT INTO mail_gateway_appointments (key, subject, text_body, starts_at, ends_at, location, attendees,
                 cancelled, version, synced_version, created_at, updated_at)
             VALUES ({key}, {subject}, {text}, {start}, {end}, {location}, {attendees}, false, 1, 0, {now}, {now})
             ON CONFLICT (key) DO UPDATE SET subject = EXCLUDED.subject, text_body = EXCLUDED.text_body,
                 starts_at = EXCLUDED.starts_at, ends_at = EXCLUDED.ends_at, location = EXCLUDED.location,
                 attendees = EXCLUDED.attendees, cancelled = false,
                 version = mail_gateway_appointments.version + 1, updated_at = EXCLUDED.updated_at
             RETURNING version"
        )
        .scalar()
        .await?;
        let version = version.ok_or_else(|| laravel::abort_with(500, "no version returned"))?;
        record(&key, version).await
    })
    .await
}

/// Calls off the appointment `key`; the attendees get the cancellation.
/// `Ok(None)` for a key the platform does not know; cancelling twice
/// records nothing new.
///
/// # Errors
///
/// `422` for a bad key; database errors.
pub async fn cancel(key: &str) -> laravel::Result<Option<Recorded>> {
    rules::check_key(key).map_err(unprocessable)?;
    let key = key.to_owned();
    db::transaction(async move |_tx| {
        let Some(row) = find(&key).await? else {
            return Ok(None);
        };
        if row.cancelled {
            return Ok(Some(Recorded::Duplicate));
        }
        let (id, now) = (row.id.cast_signed(), laravel::now().timestamp());
        let version: Option<i64> = db::query!(
            "UPDATE mail_gateway_appointments SET cancelled = true, version = version + 1, updated_at = {now}
             WHERE id = {id} RETURNING version"
        )
        .scalar()
        .await?;
        let version = version.ok_or_else(|| laravel::abort_with(500, "no version returned"))?;
        record(&key, version).await.map(Some)
    })
    .await
}

/// The appointment `key`, `None` if the platform does not know it.
///
/// # Errors
///
/// A database error.
pub async fn find(key: &str) -> laravel::Result<Option<MailAppointment>> {
    MailAppointment::query()
        .filter(MailAppointment::key.eq(key))
        .first()
        .await
}

/// The appointment as stored.
#[must_use]
pub fn appointment_of(row: &MailAppointment) -> Appointment {
    Appointment {
        subject: row.subject.clone(),
        text: row.text_body.clone(),
        start: row.starts_at.clone(),
        end: row.ends_at.clone(),
        location: row.location.clone(),
        attendees: serde_json::from_str::<Vec<Address>>(&row.attendees).unwrap_or_default(),
    }
}

/// Where the item is after a sync.
struct Synced {
    item: Option<String>,
}

/// Sends the steps until Exchange is in step with `row`.
async fn sync(row: &MailAppointment, calendar: &Calendar) -> Result<Synced, EwsError> {
    let ews = calendar.endpoint();
    let mailbox = calendar.mailbox.as_str();
    let appointment = appointment_of(row);
    let mut step = rules::first_step(row.cancelled, row.item_id.as_deref());
    for _ in 0..STEPS_MAX {
        step = match step {
            Step::Done => return Ok(Synced { item: None }),
            Step::Find => {
                let answer = super::ews::call(&ews, rules::find_by_key(mailbox, &row.key)).await?;
                rules::after_find(row.cancelled, rules::read_find(&answer)?)
            }
            Step::Create => {
                let answer = super::ews::call(&ews, rules::create(mailbox, &row.key, &appointment)).await?;
                return rules::read_create(&answer).map(|id| Synced { item: Some(id) });
            }
            Step::Update(id) => {
                let answer = super::ews::call(&ews, rules::update(&id, &appointment)).await?;
                match rules::read_update(&answer) {
                    Ok(()) => return Ok(Synced { item: Some(id) }),
                    Err(error) if error.code == ITEM_NOT_FOUND => rules::after_missing(row.cancelled),
                    Err(error) => return Err(error),
                }
            }
            Step::Delete(id) => {
                let answer = super::ews::call(&ews, rules::delete(&id)).await?;
                match rules::read_delete(&answer) {
                    Ok(()) => return Ok(Synced { item: None }),
                    Err(error) if error.code == ITEM_NOT_FOUND => rules::after_missing(row.cancelled),
                    Err(error) => return Err(error),
                }
            }
        };
    }
    Err(EwsError {
        code: "Invalid".to_owned(),
        message: format!("Exchange did not come in step within {STEPS_MAX} requests"),
    })
}

async fn save(row: &MailAppointment, mailbox: &str, result: &Result<Synced, EwsError>) -> laravel::Result<()> {
    let (id, version, now) = (row.id.cast_signed(), row.version, laravel::now().timestamp());
    match result {
        Ok(synced) => {
            let item = &synced.item;
            db::query!(
                "UPDATE mail_gateway_appointments SET item_id = {item}, mailbox = {mailbox},
                     synced_version = GREATEST(synced_version, {version}), last_error = NULL, updated_at = {now}
                 WHERE id = {id}"
            )
            .update()
            .await?;
        }
        Err(error) => {
            let error = error.to_string();
            db::query!("UPDATE mail_gateway_appointments SET last_error = {error}, updated_at = {now} WHERE id = {id}")
                .update()
                .await?;
        }
    }
    Ok(())
}

fn deliver(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        match super::is_on().await {
            Ok(true) => {}
            Ok(false) => return Outcome::Retry(format!("bundle `{}` is switched off", super::KEY)),
            Err(error) => return Outcome::Retry(error.to_string()),
        }
        let (Some(key), Some(version)) = (delivery.payload["key"].as_str(), delivery.payload["version"].as_i64())
        else {
            return Outcome::Reject("payload names no appointment".to_owned());
        };
        let row = match find(key).await {
            Ok(Some(row)) => row,
            Ok(None) => return Outcome::Reject(format!("appointment `{key}` is gone")),
            Err(error) => return Outcome::Retry(error.to_string()),
        };
        if row.synced_version >= version {
            return Outcome::Delivered;
        }
        let calendar = match settings().calendar() {
            Ok(calendar) => calendar,
            Err(error) => return Outcome::Retry(error.to_string()),
        };
        let result = sync(&row, &calendar).await;
        if let Err(error) = save(&row, calendar.mailbox.as_str(), &result).await {
            return Outcome::Retry(error.to_string());
        }
        match result {
            Ok(_) => Outcome::Delivered,
            Err(error) => rules::after_error(&error),
        }
    })
}
