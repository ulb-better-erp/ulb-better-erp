//! Delivery of the outbox kind `mail.send` over SMTP (KAD-08, TKT-06).
//! The handler checks the payload again, builds the RFC 5322 message with a
//! message ID from the outbox key (a repeated delivery carries the same ID)
//! and `Auto-Submitted`, and sends it with the configured relay. A missing
//! setting or a switched-off bundle keeps the entry waiting; `5xx` answers
//! and bad payloads fail it for the operator.

use std::time::Duration;

use lettre::message::header::{ContentType, Header, HeaderName, HeaderValue};
use lettre::message::{Mailbox, Message};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use ulb_bundle_mail_gateway::address::Address;
use ulb_bundle_mail_gateway::outgoing::{self, OutgoingMail};
use ulb_bundle_mail_gateway::settings::Security;
use ulb_core::outbox::Outcome;

use super::config::{Smtp, settings};
use crate::outbox::{Delivery, HandlerFuture, OutboxHandler};

/// The outbox kind of a mail.
pub const SEND: &str = "mail.send";

inventory::submit! { OutboxHandler {
    kind: SEND,
    run: deliver,
    connection: crate::outbox::Connection::External { kind: "mail", carries: ulb_core::InformationClass::V2 },
} }

/// The `Auto-Submitted` header (RFC 3834).
#[derive(Debug, Clone)]
struct AutoSubmitted(String);

impl Header for AutoSubmitted {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str("Auto-Submitted")
    }

    fn parse(text: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self(text.to_owned()))
    }

    fn display(&self) -> HeaderValue {
        HeaderValue::new(Self::name(), self.0.clone())
    }
}

fn mailbox(address: &Address, name: Option<String>) -> Result<Mailbox, String> {
    address
        .as_str()
        .parse()
        .map(|email| Mailbox::new(name, email))
        .map_err(|error| format!("address `{address}`: {error}"))
}

fn bracketed(ids: &[String]) -> String {
    ids.iter().map(|id| format!("<{id}>")).collect::<Vec<_>>().join(" ")
}

/// The message as it goes out; `Err` for a mail that cannot be built.
///
/// # Errors
///
/// The reason, when an address or a header is refused.
pub fn build(mail: &OutgoingMail, key: &str, smtp: &Smtp) -> Result<Message, String> {
    let mut builder = Message::builder()
        .from(mailbox(&smtp.from, smtp.from_name.clone())?)
        .subject(mail.subject.clone())
        .message_id(Some(format!("<{}>", outgoing::message_id(key, smtp.from.domain()))))
        .header(AutoSubmitted(mail.auto.header().to_owned()))
        .header(ContentType::TEXT_PLAIN);
    for to in &mail.to {
        builder = builder.to(mailbox(to, None)?);
    }
    for cc in &mail.cc {
        builder = builder.cc(mailbox(cc, None)?);
    }
    if let Some(reply_to) = &mail.reply_to {
        builder = builder.reply_to(mailbox(reply_to, None)?);
    }
    if let Some(id) = &mail.in_reply_to {
        builder = builder.in_reply_to(format!("<{id}>"));
    }
    if !mail.references.is_empty() {
        builder = builder.references(bracketed(&mail.references));
    }
    builder.body(mail.text.clone()).map_err(|error| error.to_string())
}

fn transport(smtp: &Smtp) -> Result<AsyncSmtpTransport<Tokio1Executor>, String> {
    let tls = || TlsParameters::new(smtp.host.clone()).map_err(|error| format!("TLS: {error}"));
    let tls = match smtp.security {
        Security::Plain => Tls::None,
        Security::StartTls => Tls::Required(tls()?),
        Security::Tls => Tls::Wrapper(tls()?),
    };
    let mut builder = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(smtp.host.clone())
        .port(smtp.port)
        .tls(tls)
        .timeout(Some(Duration::from_secs(smtp.timeout)));
    if let Some((user, password)) = &smtp.login {
        builder = builder.credentials(Credentials::new(user.clone(), password.clone()));
    }
    Ok(builder.build())
}

/// Sends `mail` under the outbox key `key` with the settings `smtp`.
pub async fn send(mail: &OutgoingMail, key: &str, smtp: &Smtp) -> Outcome {
    if let Err(error) = mail.check() {
        return Outcome::Reject(error.to_string());
    }
    let message = match build(mail, key, smtp) {
        Ok(message) => message,
        Err(error) => return Outcome::Reject(error),
    };
    let transport = match transport(smtp) {
        Ok(transport) => transport,
        Err(error) => return Outcome::Retry(error),
    };
    match transport.send(message).await {
        Ok(_) => Outcome::Delivered,
        Err(error) => outgoing::after_smtp_error(error.status().map(u16::from), &error.to_string()),
    }
}

fn deliver(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        match super::is_on().await {
            Ok(true) => {}
            Ok(false) => return Outcome::Retry(format!("bundle `{}` is switched off", super::KEY)),
            Err(error) => return Outcome::Retry(error.to_string()),
        }
        let mail: OutgoingMail = match serde_json::from_value(delivery.payload) {
            Ok(mail) => mail,
            Err(error) => return Outcome::Reject(format!("payload is no mail: {error}")),
        };
        match settings().smtp() {
            Ok(smtp) => send(&mail, &delivery.key, &smtp).await,
            Err(error) => Outcome::Retry(error.to_string()),
        }
    })
}
