//! Incoming mail (TKT-11): the poll reads each function mailbox through the
//! Exchange port, stores every new mail with its attachments once per
//! mailbox, and hands it to every subscriber (the bundle tickets, #49)
//! through the outbox kind `mail.inbound`: one entry per mail and
//! subscriber in the transaction that stores the mail, so a subscriber
//! that fails gets the mail again with the outbox's retries, and the
//! operator sees a lasting failure (`core.outbox.failed`).
//!
//! A subscriber registers itself in its own bundle:
//!
//! ```ignore
//! inventory::submit! { InboundSubscriber { name: "tickets", run: tickets_from_mail } }
//! ```
//!
//! It gets an [`Inbound`]: the parsed mail (sender, `Reply-To`, subject,
//! text, HTML, thread IDs, `automatic`) and the attachments' metadata; the
//! bytes come from [`attachment_content`]. It must never answer a mail
//! whose `automatic` is set (mail loops), and it must be idempotent per
//! mail ID, since a delivery can repeat.

use std::future::Future;
use std::pin::Pin;

use laravel::db;
use serde::{Deserialize, Serialize};
use serde_json::json;
use ulb_bundle_mail_gateway::address::Address;
use ulb_bundle_mail_gateway::ews::{self as codec, EwsError, Found, Taken};
use ulb_bundle_mail_gateway::inbound::{self as rules, InboundMail, Limits};
use ulb_core::outbox::Outcome;

use super::config::{Ews, settings};
use super::{MailAttachment, MailMessage, MailboxState};
use crate::outbox::{self, Delivery, HandlerFuture, OutboxHandler};

/// The outbox kind that hands a mail to one subscriber.
pub const INBOUND: &str = "mail.inbound";

inventory::submit! { OutboxHandler { kind: INBOUND, run: hand_over, connection: crate::outbox::Connection::Internal } }

/// The future a subscriber returns: the outbox's outcome.
pub type SubscriberFuture = Pin<Box<dyn Future<Output = Outcome> + Send>>;

/// A bundle that takes incoming mail, registered with `inventory::submit!`.
#[derive(Debug)]
pub struct InboundSubscriber {
    /// Name, `a-z`, `0-9`, `_`, at most 40 characters; part of the
    /// outbox key, so it never changes once mails were handed over.
    pub name: &'static str,
    /// Takes one mail; answers like an outbox handler.
    pub run: fn(Inbound) -> SubscriberFuture,
}

inventory::collect!(InboundSubscriber);

/// Every registered subscriber, by name.
#[must_use]
pub fn subscribers() -> Vec<&'static InboundSubscriber> {
    let mut all: Vec<&'static InboundSubscriber> = inventory::iter::<InboundSubscriber>.into_iter().collect();
    all.sort_by_key(|subscriber| subscriber.name);
    all
}

/// Problems of the registered subscribers: bad or repeated names. Empty
/// when all is well; runs at boot ([`crate::registry::DeclarationCheck`],
/// test `tests/declarations.rs`).
#[must_use]
pub fn check() -> Vec<String> {
    let all = subscribers();
    let mut problems: Vec<String> = all
        .iter()
        .filter(|s| {
            s.name.is_empty()
                || s.name.len() > 40
                || !s
                    .name
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
        .map(|s| format!("inbound subscriber name `{}` is not 1 to 40 of a-z, 0-9, _", s.name))
        .collect();
    for pair in all.windows(2) {
        if pair[0].name == pair[1].name {
            problems.push(format!("inbound subscriber `{}` is registered twice", pair[0].name));
        }
    }
    problems
}

/// An attachment as a subscriber sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AttachmentInfo {
    pub id: u64,
    pub name: String,
    pub content_type: String,
    pub size: i64,
}

/// A stored mail as a subscriber gets it.
#[derive(Debug, Clone, Serialize)]
pub struct Inbound {
    /// The stored mail's ID.
    pub id: u64,
    /// The function mailbox it arrived in.
    pub mailbox: String,
    /// Exchange's receive time.
    pub received_at: String,
    /// The mail; its attachments' bytes are left out ([`attachment_content`]).
    pub mail: InboundMail,
    pub attachments: Vec<AttachmentInfo>,
}

fn list<T: for<'de> Deserialize<'de>>(json: &str) -> Vec<T> {
    serde_json::from_str(json).unwrap_or_default()
}

fn to_text<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "[]".to_owned())
}

/// The mail stored under `id`, `None` if there is none.
///
/// # Errors
///
/// A database error.
pub async fn load(id: u64) -> laravel::Result<Option<Inbound>> {
    let Some(row) = MailMessage::find(id).await? else {
        return Ok(None);
    };
    let files = MailAttachment::query()
        .filter(MailAttachment::message_id.eq(id))
        .order_by(MailAttachment::position.asc())
        .get()
        .await?;
    let from = Address::parse(&row.from_address).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let reply_to = Address::parse(&row.reply_to).unwrap_or_else(|_| from.clone());
    let mail = InboundMail {
        message_id: row.message_id,
        from,
        from_name: row.from_name,
        reply_to,
        to: list(&row.to_addresses),
        cc: list(&row.cc_addresses),
        subject: row.subject,
        text: row.text_body,
        html: row.html_body,
        cut: row.cut,
        in_reply_to: row.in_reply_to,
        references: list(&row.references),
        sent_at: row.sent_at,
        automatic: row.automatic,
        attachments: Vec::new(),
    };
    let attachments = files
        .into_iter()
        .map(|file| AttachmentInfo {
            id: file.id,
            name: file.name,
            content_type: file.content_type,
            size: file.size,
        })
        .collect();
    Ok(Some(Inbound {
        id,
        mailbox: row.mailbox,
        received_at: row.received_at,
        mail,
        attachments,
    }))
}

/// The bytes of the attachment `id`, `None` if there is none.
///
/// # Errors
///
/// A database error.
pub async fn attachment_content(id: u64) -> laravel::Result<Option<Vec<u8>>> {
    let id = id.cast_signed();
    let row = db::query!("SELECT content FROM mail_gateway_attachments WHERE id = {id}")
        .select_one()
        .await?;
    match row {
        Some(row) => Ok(Some(row.try_get::<Vec<u8>>("content")?)),
        None => Ok(None),
    }
}

async fn insert_message(mailbox: &Address, received_at: &str, mail: &InboundMail) -> laravel::Result<Option<u64>> {
    let (mailbox, message_id, from, reply_to) = (
        mailbox.as_str(),
        mail.message_id.as_str(),
        mail.from.as_str(),
        mail.reply_to.as_str(),
    );
    let (to, cc, references) = (to_text(&mail.to), to_text(&mail.cc), to_text(&mail.references));
    let (from_name, subject, text, html) = (&mail.from_name, &mail.subject, &mail.text, &mail.html);
    let (cut, in_reply_to, sent_at, automatic) = (mail.cut, &mail.in_reply_to, mail.sent_at, &mail.automatic);
    let now = laravel::now().timestamp();
    let id: Option<i64> = db::query!(
        "INSERT INTO mail_gateway_messages (mailbox, message_id, from_address, from_name, reply_to, to_addresses,
             cc_addresses, subject, text_body, html_body, cut, in_reply_to, \"references\", sent_at, automatic,
             received_at, created_at, updated_at)
         VALUES ({mailbox}, {message_id}, {from}, {from_name}, {reply_to}, {to}, {cc}, {subject}, {text}, {html},
             {cut}, {in_reply_to}, {references}, {sent_at}, {automatic}, {received_at}, {now}, {now})
         ON CONFLICT (mailbox, message_id) DO NOTHING RETURNING id"
    )
    .insert_returning_id()
    .await?;
    Ok(id.map(i64::unsigned_abs))
}

/// Stores `mail` from `mailbox` with its attachments and records its
/// hand-over to every subscriber, in one transaction. `Ok(None)` when the
/// mailbox had this mail already (same message ID): nothing changes.
///
/// # Errors
///
/// A database error; then nothing is stored.
pub async fn store(mailbox: &Address, received_at: &str, mail: &InboundMail) -> laravel::Result<Option<u64>> {
    let (mailbox, received_at, mail) = (mailbox.clone(), received_at.to_owned(), mail.clone());
    db::transaction(async move |_tx| {
        let Some(id) = insert_message(&mailbox, &received_at, &mail).await? else {
            return Ok(None);
        };
        let now = laravel::now().timestamp();
        let message = id.cast_signed();
        for (position, file) in mail.attachments.iter().enumerate() {
            let position = i32::try_from(position).unwrap_or(i32::MAX);
            let size = i64::try_from(file.content.len()).unwrap_or(i64::MAX);
            let (name, kind, content) = (&file.name, &file.content_type, file.content.clone());
            db::query!(
                "INSERT INTO mail_gateway_attachments (message_id, position, name, content_type, size, content,
                     created_at, updated_at)
                 VALUES ({message}, {position}, {name}, {kind}, {size}, {content}, {now}, {now})"
            )
            .insert()
            .await?;
        }
        for subscriber in subscribers() {
            let key = format!("mail-inbound-{id}-{}", subscriber.name);
            outbox::record(INBOUND, &key, &json!({ "message": id, "subscriber": subscriber.name })).await?;
        }
        Ok(Some(id))
    })
    .await
}

fn hand_over(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        match super::is_on().await {
            Ok(true) => {}
            Ok(false) => return Outcome::Retry(format!("bundle `{}` is switched off", super::KEY)),
            Err(error) => return Outcome::Retry(error.to_string()),
        }
        let name = delivery.payload["subscriber"].as_str().unwrap_or_default();
        let Some(subscriber) = subscribers().into_iter().find(|s| s.name == name) else {
            return Outcome::Reject(format!("no inbound subscriber `{name}`"));
        };
        let Some(id) = delivery.payload["message"].as_u64() else {
            return Outcome::Reject("payload names no mail".to_owned());
        };
        match load(id).await {
            Ok(Some(inbound)) => (subscriber.run)(inbound).await,
            Ok(None) => Outcome::Reject(format!("mail {id} is gone")),
            Err(error) => Outcome::Retry(error.to_string()),
        }
    })
}

/// What one poll did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PollReport {
    /// Why nothing was read (switched off, not configured), else `None`.
    pub skipped: Option<String>,
    /// Mailboxes read.
    pub mailboxes: u32,
    /// Mails stored for the first time.
    pub new: u32,
    /// Mails found again (already stored).
    pub known: u32,
    /// Mails refused for good (not a mail, too large); logged.
    pub refused: u32,
    /// Mails that failed for now; the next poll takes them again.
    pub later: u32,
    /// Errors, one line each.
    pub errors: Vec<String>,
}

/// The current time as an EWS watermark.
#[must_use]
pub fn now_utc() -> String {
    laravel::now().timestamp().strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
}

async fn state_of(mailbox: &Address) -> laravel::Result<MailboxState> {
    let (address, since, now) = (mailbox.as_str(), now_utc(), laravel::now().timestamp());
    db::query!(
        "INSERT INTO mail_gateway_mailboxes (address, received_until, created_at, updated_at)
         VALUES ({address}, {since}, {now}, {now}) ON CONFLICT (address) DO NOTHING"
    )
    .insert()
    .await?;
    MailboxState::query()
        .filter(MailboxState::address.eq(address))
        .first()
        .await?
        .ok_or_else(|| laravel::abort_with(500, "mailbox state vanished"))
}

async fn save_state(id: u64, received_until: &str, error: Option<String>) -> laravel::Result<()> {
    let (id, now) = (id.cast_signed(), laravel::now().timestamp());
    db::query!(
        "UPDATE mail_gateway_mailboxes SET received_until = {received_until}, last_polled_at = {now},
             last_error = {error}, updated_at = {now} WHERE id = {id}"
    )
    .update()
    .await?;
    Ok(())
}

/// Takes one fetched item: parse, store, count.
async fn take(
    mailbox: &Address,
    found: &Found,
    fetched: Option<Result<Vec<u8>, EwsError>>,
    own: &[Address],
    report: &mut PollReport,
) -> laravel::Result<Taken> {
    let raw = match fetched {
        Some(Ok(raw)) => raw,
        Some(Err(error)) if !error.is_temporary() => {
            tracing::warn!(mailbox = %mailbox, item = %found.id, %error, "mail item refused");
            report.refused += 1;
            return Ok(Taken::Refused);
        }
        Some(Err(_)) | None => {
            report.later += 1;
            return Ok(Taken::Later);
        }
    };
    match rules::parse(&raw, &Limits::DEFAULT, own) {
        Ok(mail) => {
            match store(mailbox, &found.received, &mail).await? {
                Some(_) => report.new += 1,
                None => report.known += 1,
            }
            Ok(Taken::Yes)
        }
        Err(error) => {
            tracing::warn!(mailbox = %mailbox, item = %found.id, %error, "incoming mail refused");
            report.refused += 1;
            Ok(Taken::Refused)
        }
    }
}

async fn fetch_chunk(ews: &Ews, chunk: &[Found]) -> Result<Vec<codec::Fetched>, EwsError> {
    let ids: Vec<String> = chunk.iter().map(|found| found.id.clone()).collect();
    let xml = super::ews::call(ews, codec::get_mime(&ids)).await?;
    codec::read_mime(&xml)
}

async fn poll_mailbox(ews: &Ews, mailbox: &Address, own: &[Address], report: &mut PollReport) -> laravel::Result<()> {
    let state = state_of(mailbox).await?;
    let found = match super::ews::call(ews, codec::find_since(mailbox.as_str(), &state.received_until)).await {
        Ok(xml) => codec::read_find(&xml),
        Err(error) => Err(error),
    };
    let found = match found {
        Ok(found) => found,
        Err(error) => {
            report.errors.push(format!("{mailbox}: {error}"));
            return save_state(state.id, &state.received_until, Some(error.to_string())).await;
        }
    };
    let mut results: Vec<(&Found, Taken)> = Vec::with_capacity(found.len());
    let mut last_error = None;
    for chunk in found.chunks(codec::FETCH) {
        let fetched = fetch_chunk(ews, chunk).await.unwrap_or_else(|error| {
            report.errors.push(format!("{mailbox}: {error}"));
            last_error = Some(error.to_string());
            Vec::new()
        });
        let ids: Vec<String> = chunk.iter().map(|found| found.id.clone()).collect();
        for (item, fetched) in chunk.iter().zip(codec::pair_fetched(&ids, fetched)) {
            results.push((item, take(mailbox, item, fetched, own, report).await?));
        }
    }
    save_state(
        state.id,
        &codec::next_watermark(&state.received_until, &results),
        last_error,
    )
    .await
}

/// Reads every configured function mailbox once.
///
/// # Errors
///
/// A database error; an Exchange error is reported, not returned.
pub async fn poll() -> laravel::Result<PollReport> {
    let mut report = PollReport::default();
    if !super::is_on().await? {
        report.skipped = Some(format!("bundle `{}` is switched off", super::KEY));
        return Ok(report);
    }
    let settings = settings();
    let ews = match settings.ews() {
        Ok(Some(ews)) => ews,
        Ok(None) => {
            report.skipped = Some("MAIL_GATEWAY_EWS_URL is not set".to_owned());
            return Ok(report);
        }
        Err(error) => {
            report.errors.push(error.to_string());
            return Ok(report);
        }
    };
    let own = settings.own_addresses();
    for mailbox in &ews.mailboxes {
        report.mailboxes += 1;
        poll_mailbox(&ews, mailbox, &own, &mut report).await?;
    }
    Ok(report)
}
