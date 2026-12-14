//! Bundle `mail-gateway` (#40, slice #41, TKT-11, KAD-08, S3;
//! `okf/architecture/mail-gateway.md`): the platform sends mail over SMTP
//! and reads function mailboxes of the organisation's Exchange through one
//! port, the EWS adapter first (open point Q7). The rules are in the crate
//! `ulb-bundle-mail-gateway`; this module is the glue:
//!
//! * [`send`] and [`send_template`] record a mail in the caller's
//!   transaction (outbox kind `mail.send`); `smtp.rs` delivers it.
//! * `inbound.rs` polls the mailboxes every minute, stores each new mail
//!   once and hands it to every [`InboundSubscriber`] (tickets, #49).
//! * [`schedule_appointment`] and [`cancel_appointment`] keep the
//!   platform's appointments and write them into the calendar of a
//!   function account (#42, SVC-05; outbox kind `mail.calendar`).
//! * Operator commands over REST and MCP (`commands.rs`), guarded by the
//!   root-only key `mail_gateway.manage`; the console has `mail_gateway:poll`.

mod calendar;
mod classes;
mod commands;
mod config;
mod console;
mod demo;
mod ews;
mod inbound;
mod models;
mod smtp;

use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use ulb_bundle_mail_gateway::address::Address;
use ulb_bundle_mail_gateway::outgoing::OutgoingMail;
use ulb_bundle_mail_gateway::templates;

pub use calendar::{
    CALENDAR, appointment_of, cancel as cancel_appointment, find as find_appointment, schedule as schedule_appointment,
};
pub use commands::MANAGE;
pub use config::{Calendar, ConfigError, MailGateway, settings};
pub use inbound::{
    AttachmentInfo, INBOUND, Inbound, InboundSubscriber, PollReport, SubscriberFuture, attachment_content, load, poll,
    subscribers,
};
pub use models::{MailAppointment, MailAttachment, MailMessage, MailboxState};
pub use smtp::SEND;

use crate::outbox::{self, Recorded};
use crate::registry::{BundleEntry, DeclarationCheck};

/// The bundle's key.
pub const KEY: &str = "mail-gateway";

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &[],
        description: "Mail over SMTP out and from Exchange function mailboxes in (TKT-11, KAD-08)",
    }
}

/// Whether the bundle is on for the instance (it has no space).
///
/// # Errors
///
/// A database error.
pub async fn is_on() -> laravel::Result<bool> {
    let switches = crate::registry::all_switches().await?;
    Ok(ulb_core::registry::is_on(
        KEY,
        None,
        &switches,
        &crate::registry::depends_on,
    ))
}

// The inbound subscribers are checked at boot with every declaration.
inventory::submit! { DeclarationCheck { bundle: KEY, problems: inbound::check } }

/// Records `mail` for sending under the outbox key `key`; call it inside
/// the transaction of the change that causes the mail. The same key never
/// sends twice ([`Recorded::Duplicate`]).
///
/// # Errors
///
/// `422` with the reason for a mail that is not valid; database errors.
pub async fn send(key: &str, mail: &OutgoingMail) -> laravel::Result<Recorded> {
    mail.check()
        .map_err(|error| laravel::abort_with(422, error.to_string()))?;
    let payload = serde_json::to_value(mail).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    outbox::record(SEND, key, &payload).await
}

/// Records a notification of the platform (`Auto-Submitted:
/// auto-generated`) to `to` under the outbox key `key`, for bundles that
/// use mail as an optional integration (chat mentions, ticket feedback):
/// nothing happens while this bundle is off, without SMTP or for an
/// address the gateway refuses, so no mail waits for a sender that does
/// not exist. Returns whether a mail was recorded.
///
/// # Errors
///
/// A database error.
pub async fn notify(key: &str, to: &str, subject: &str, text: &str) -> laravel::Result<bool> {
    if !is_on().await? || settings().smtp().is_err() {
        return Ok(false);
    }
    let Ok(address) = Address::parse(to) else {
        return Ok(false);
    };
    let mail = OutgoingMail {
        to: vec![address],
        cc: Vec::new(),
        reply_to: None,
        subject: subject.to_owned(),
        text: text.to_owned(),
        in_reply_to: None,
        references: Vec::new(),
        auto: ulb_bundle_mail_gateway::outgoing::Auto::Generated,
    };
    send(key, &mail).await?;
    Ok(true)
}

/// Records the German template `template` with `values` to `to` (see
/// [`send`]); the template decides whether it is a notification or an
/// answer (`Auto-Submitted`).
///
/// # Errors
///
/// `500` for an unknown template or wrong values (a programming error,
/// found by the caller's tests); otherwise as [`send`].
pub async fn send_template(
    key: &str,
    template: &str,
    to: Vec<Address>,
    values: &[(&str, &str)],
) -> laravel::Result<Recorded> {
    let template = templates::template(template).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let (subject, text) =
        templates::render(template, values).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let mail = OutgoingMail {
        to,
        cc: Vec::new(),
        reply_to: None,
        subject,
        text,
        in_reply_to: None,
        references: Vec::new(),
        auto: template.auto,
    };
    send(key, &mail).await
}

/// The queued job that reads the function mailboxes.
#[derive(Debug, Queueable)]
pub struct PollMailboxes;

inventory::submit! { crate::outbox::connections::ScheduledFlow { job: "mail_gateway.poll", connection: crate::outbox::connections::MAIL } }

#[job(name = "mail_gateway.poll", timeout = 4.minutes())]
impl PollMailboxes {
    async fn handle(self) -> laravel::Result<()> {
        if !crate::outbox::connections::admit("mail_gateway.poll").await {
            return Ok(());
        }
        let report = poll().await?;
        for error in &report.errors {
            tracing::warn!(%error, "mail gateway poll");
        }
        Ok(())
    }
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.job(PollMailboxes).every_minute().without_overlapping();
}

inventory::submit! {
    crate::registry::search::NotSearchable { bundle: KEY, reason: "no page of its own: mails become tickets, which are found" }
}
