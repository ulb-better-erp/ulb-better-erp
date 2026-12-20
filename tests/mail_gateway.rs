//! Bundle mail-gateway (#41, TKT-11, KAD-08, S3): mail goes out through the
//! outbox over SMTP to a local test server in this binary, mail comes in
//! from Exchange through the EWS adapter (Laravel's HTTP fake answers as
//! Exchange), is stored once and handed to every subscriber. No mail
//! leaves the machine. The rules are tested in the crate
//! `ulb-bundle-mail-gateway`.

use std::collections::HashMap;
use std::net::TcpListener as StdListener;
use std::sync::{Arc, Mutex};

use app::bundles::mail_gateway::{
    self as gateway, Inbound, InboundSubscriber, MailMessage, MailboxState, SubscriberFuture,
};
use app::outbox::{self, OutboxEntry, Recorded};
use laravel::db;
use laravel::http::client::{self, Request};
use laravel::testing::prelude::*;
use serde_json::json;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use ulb_bundle_mail_gateway::address::Address;
use ulb_bundle_mail_gateway::outgoing::{Auto, OutgoingMail};
use ulb_core::outbox::Outcome;

#[path = "admission/mod.rs"]
mod admission;
mod doors;

// --- A local SMTP server -------------------------------------------------

/// Listeners bound by the app builders, by port, taken by the test.
static LISTENERS: Mutex<Option<HashMap<u16, StdListener>>> = Mutex::new(None);

/// The EWS password of the test applications, made at run time.
fn ews_password() -> String {
    format!("pw-{}", std::process::id())
}

/// An application whose gateway sends to a local SMTP server without TLS
/// and reads `https://exchange.test/EWS/Exchange.asmx` (faked).
fn with_mail() -> Application {
    let listener = StdListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    LISTENERS
        .lock()
        .expect("lock")
        .get_or_insert_with(HashMap::new)
        .insert(port, listener);
    app::testing::configure()
        .with_env("MAIL_GATEWAY_FROM", "service@ulb.example")
        .with_env("MAIL_GATEWAY_FROM_NAME", "ULB Service")
        .with_env("MAIL_GATEWAY_SMTP_HOST", "127.0.0.1")
        .with_env("MAIL_GATEWAY_SMTP_PORT", port.to_string())
        .with_env("MAIL_GATEWAY_SMTP_SECURITY", "none")
        .with_env("MAIL_GATEWAY_SMTP_TIMEOUT", "5")
        .with_env("MAIL_GATEWAY_EWS_URL", "https://exchange.test/EWS/Exchange.asmx")
        .with_env("MAIL_GATEWAY_EWS_USERNAME", "svc-platform")
        .with_env("MAIL_GATEWAY_EWS_PASSWORD", ews_password())
        .with_env("MAIL_GATEWAY_MAILBOXES", "service@ulb.example, it@ulb.example")
        .create()
}

/// As [`with_mail`], with TLS and a login the local server does not offer.
fn with_starttls() -> Application {
    with_security("starttls")
}

fn with_tls() -> Application {
    with_security("tls")
}

fn with_security(security: &str) -> Application {
    let listener = StdListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("address").port();
    LISTENERS
        .lock()
        .expect("lock")
        .get_or_insert_with(HashMap::new)
        .insert(port, listener);
    app::testing::configure()
        .with_env("MAIL_GATEWAY_FROM", "service@ulb.example")
        .with_env("MAIL_GATEWAY_SMTP_HOST", "127.0.0.1")
        .with_env("MAIL_GATEWAY_SMTP_PORT", port.to_string())
        .with_env("MAIL_GATEWAY_SMTP_SECURITY", security)
        .with_env("MAIL_GATEWAY_SMTP_USERNAME", "svc")
        .with_env("MAIL_GATEWAY_SMTP_TIMEOUT", "5")
        .create()
}

/// What the local server received: one entry per `DATA`.
type Received = Arc<Mutex<Vec<String>>>;

/// Starts the SMTP server on the listener bound for this application. It
/// answers `550` for a recipient whose address starts with `unknown`.
fn smtp_server() -> Received {
    let port = gateway::settings().smtp_port;
    let listener = LISTENERS
        .lock()
        .expect("lock")
        .as_mut()
        .and_then(|listeners| listeners.remove(&port))
        .expect("listener of this application");
    listener.set_nonblocking(true).expect("nonblocking");
    let listener = tokio::net::TcpListener::from_std(listener).expect("tokio listener");
    let received: Received = Arc::default();
    let store = received.clone();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            tokio::spawn(converse(socket, store.clone()));
        }
    });
    received
}

async fn converse(socket: tokio::net::TcpStream, store: Received) {
    let (read, mut write) = socket.into_split();
    let mut lines = BufReader::new(read).lines();
    let _ = write.write_all(b"220 test.local ESMTP\r\n").await;
    while let Ok(Some(line)) = lines.next_line().await {
        let upper = line.to_ascii_uppercase();
        let answer: &[u8] = if upper.starts_with("EHLO") || upper.starts_with("HELO") {
            b"250 test.local\r\n"
        } else if upper.starts_with("RCPT TO:<UNKNOWN") {
            b"550 5.1.1 no such mailbox\r\n"
        } else if upper == "DATA" {
            let _ = write.write_all(b"354 go ahead\r\n").await;
            let mut data = String::new();
            while let Ok(Some(line)) = lines.next_line().await {
                if line == "." {
                    break;
                }
                data.push_str(&line);
                data.push('\n');
            }
            store.lock().expect("lock").push(data);
            b"250 2.0.0 queued\r\n"
        } else if upper == "QUIT" {
            let _ = write.write_all(b"221 bye\r\n").await;
            break;
        } else {
            b"250 OK\r\n"
        };
        let _ = write.write_all(answer).await;
    }
}

fn mail(to: &str) -> OutgoingMail {
    OutgoingMail {
        to: vec![Address::parse(to).unwrap()],
        cc: vec![Address::parse("copy@example.org").unwrap()],
        reply_to: Some(Address::parse("tickets@ulb.example").unwrap()),
        subject: "Ihre Anfrage TKT-7: Drucker".to_owned(),
        text: "Guten Tag,\nwir kümmern uns.".to_owned(),
        in_reply_to: Some("abc-1@example.org".to_owned()),
        references: vec!["first@example.org".to_owned(), "abc-1@example.org".to_owned()],
        auto: Auto::Replied,
    }
}

async fn entry(key: &str) -> OutboxEntry {
    db::query!("SELECT * FROM outbox_entries WHERE dedupe_key = {key}")
        .select_one_as::<OutboxEntry>()
        .await
        .unwrap()
        .unwrap_or_else(|| panic!("entry {key}"))
}

// --- Sending ---------------------------------------------------------------

#[laravel::test(app = with_mail)]
async fn a_mail_goes_out_through_the_outbox_with_its_headers(_app: Application) {
    let received = smtp_server();
    assert!(matches!(
        gateway::send("ticket-7-receipt", &mail("max@example.org")).await,
        Ok(Recorded::New(_))
    ));
    assert_eq!(
        gateway::send("ticket-7-receipt", &mail("max@example.org")).await.ok(),
        Some(Recorded::Duplicate)
    );
    let report = outbox::deliver_due(10).await.unwrap();
    assert_eq!(
        (report.done, report.failed, report.retrying),
        (1, 0, 0),
        "{:?}",
        entry("ticket-7-receipt").await.last_error
    );
    let data = received.lock().unwrap().join("");
    for header in [
        "Message-ID: <ticket-7-receipt@ulb.example>",
        "Auto-Submitted: auto-replied",
        "From: \"ULB Service\" <service@ulb.example>",
        "To: max@example.org",
        "Cc: copy@example.org",
        "Reply-To: tickets@ulb.example",
        "In-Reply-To: <abc-1@example.org>",
        "References: <first@example.org> <abc-1@example.org>",
        "Content-Type: text/plain; charset=utf-8",
    ] {
        assert!(data.contains(header), "{header} in\n{data}");
    }
    assert!(data.contains("Subject: Ihre Anfrage TKT-7: Drucker"), "{data}");
}

#[laravel::test(app = with_mail)]
async fn a_template_mail_is_german_and_marked_as_a_notification(_app: Application) {
    let received = smtp_server();
    let to = vec![Address::parse("max@example.org").unwrap()];
    gateway::send_template(
        "test-1",
        "test_mail",
        to.clone(),
        &[("requested_by", "Erika"), ("sender", "ULB")],
    )
    .await
    .unwrap();
    assert_eq!(outbox::deliver_due(10).await.unwrap().done, 1);
    let data = received.lock().unwrap().join("");
    assert!(data.contains("Subject: Testnachricht der Plattform"), "{data}");
    assert!(data.contains("Auto-Submitted: auto-generated"), "{data}");
    let unknown = gateway::send_template("test-2", "no_such_template", to.clone(), &[]).await;
    assert_eq!(unknown.err().map(|error| error.status().as_u16()), Some(500));
    let missing = gateway::send_template("test-3", "test_mail", to, &[("sender", "ULB")]).await;
    assert_eq!(missing.err().map(|error| error.status().as_u16()), Some(500));
}

#[laravel::test(app = with_mail)]
async fn an_invalid_mail_is_refused_before_the_outbox(_app: Application) {
    let mut bad = mail("max@example.org");
    bad.subject = "a\r\nBcc: victim@example.org".to_owned();
    let error = gateway::send("bad-1", &bad).await.expect_err("refused");
    assert_eq!(error.status().as_u16(), 422);
    let count = db::query!("SELECT COUNT(*) FROM outbox_entries")
        .scalar::<i64>()
        .await
        .unwrap();
    assert_eq!(count, Some(0));
}

#[laravel::test(app = with_mail)]
async fn a_refused_recipient_fails_for_the_operator_and_a_bad_payload_too(_app: Application) {
    let _received = smtp_server();
    gateway::send("refused-1", &mail("unknown@example.org")).await.unwrap();
    outbox::record(gateway::SEND, "payload-1", &json!({ "to": "nobody" }))
        .await
        .unwrap();
    let report = outbox::deliver_due(10).await.unwrap();
    assert_eq!(report.failed, 2);
    let refused = entry("refused-1").await.last_error.unwrap_or_default();
    assert!(refused.starts_with("SMTP 550"), "{refused}");
    let payload = entry("payload-1").await.last_error.unwrap_or_default();
    assert!(payload.starts_with("payload is no mail"), "{payload}");
}

#[laravel::test(app = with_mail)]
async fn a_server_that_is_down_is_tried_again(_app: Application) {
    // The listener of this application is dropped: nobody answers.
    let port = gateway::settings().smtp_port;
    LISTENERS
        .lock()
        .unwrap()
        .as_mut()
        .and_then(|listeners| listeners.remove(&port));
    gateway::send("down-1", &mail("max@example.org")).await.unwrap();
    assert_eq!(outbox::deliver_due(10).await.unwrap().retrying, 1);
    let error = entry("down-1").await.last_error.unwrap_or_default();
    assert!(error.starts_with("SMTP: "), "{error}");
}

#[laravel::test(app = with_starttls)]
async fn a_server_without_starttls_is_not_used_in_clear_text(_app: Application) {
    let received = smtp_server();
    gateway::send("tls-1", &mail("max@example.org")).await.unwrap();
    assert_eq!(outbox::deliver_due(10).await.unwrap().retrying, 1);
    assert!(received.lock().unwrap().is_empty(), "nothing sent without TLS");
}

#[laravel::test(app = with_tls)]
async fn a_server_without_tls_is_not_used(_app: Application) {
    let received = smtp_server();
    gateway::send("tls-2", &mail("max@example.org")).await.unwrap();
    assert_eq!(outbox::deliver_due(10).await.unwrap().retrying, 1);
    assert!(received.lock().unwrap().is_empty(), "nothing sent without TLS");
}

#[laravel::test]
async fn without_settings_or_with_the_bundle_off_mail_waits(_app: Application) {
    gateway::send("waiting-1", &mail("max@example.org")).await.unwrap();
    assert_eq!(outbox::deliver_due(10).await.unwrap().retrying, 1);
    assert_eq!(
        entry("waiting-1").await.last_error.as_deref(),
        Some("MAIL_GATEWAY_SMTP_HOST is not set")
    );

    app::registry::set_switch(gateway::KEY, 0, false).await.unwrap();
    db::query!("UPDATE outbox_entries SET available_at = NOW() WHERE dedupe_key = 'waiting-1'")
        .update()
        .await
        .unwrap();
    assert_eq!(outbox::deliver_due(10).await.unwrap().retrying, 1);
    assert_eq!(
        entry("waiting-1").await.last_error.as_deref(),
        Some("bundle `mail-gateway` is switched off")
    );
}

// --- Receiving --------------------------------------------------------------

/// Mails the fixture subscriber got: (stored id, subject, attachment names).
static TAKEN: Mutex<Vec<(u64, String, Vec<String>)>> = Mutex::new(Vec::new());

fn sink(inbound: Inbound) -> SubscriberFuture {
    Box::pin(async move {
        if inbound.mail.subject.contains("Fehler") {
            return Outcome::Retry("subscriber down".to_owned());
        }
        let names = inbound.attachments.iter().map(|file| file.name.clone()).collect();
        TAKEN
            .lock()
            .unwrap()
            .push((inbound.id, inbound.mail.subject.clone(), names));
        Outcome::Delivered
    })
}

inventory::submit! { InboundSubscriber { name: "test_sink", run: sink } }

fn taken(id: u64) -> Vec<(String, Vec<String>)> {
    TAKEN
        .lock()
        .unwrap()
        .iter()
        .filter(|(taken, _, _)| *taken == id)
        .map(|(_, subject, names)| (subject.clone(), names.clone()))
        .collect()
}

const NS: &str = "xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
    xmlns:m=\"http://schemas.microsoft.com/exchange/services/2006/messages\" \
    xmlns:t=\"http://schemas.microsoft.com/exchange/services/2006/types\"";

fn envelope(body: &str) -> String {
    format!("<s:Envelope {NS}><s:Body>{body}</s:Body></s:Envelope>")
}

/// Exchange's answer to a search: `(item id, receive time)` per mail.
fn found(items: &[(&str, &str)]) -> String {
    let items: String = items
        .iter()
        .map(|(id, at)| {
            format!("<t:Message><t:ItemId Id=\"{id}\"/><t:DateTimeReceived>{at}</t:DateTimeReceived></t:Message>")
        })
        .collect();
    envelope(&format!(
        "<m:FindItemResponse><m:ResponseMessages><m:FindItemResponseMessage ResponseClass=\"Success\">\
         <m:ResponseCode>NoError</m:ResponseCode><m:RootFolder><t:Items>{items}</t:Items></m:RootFolder>\
         </m:FindItemResponseMessage></m:ResponseMessages></m:FindItemResponse>"
    ))
}

/// The MIME source of the item `id` in the fake mailbox.
fn source(id: &str) -> Option<String> {
    let mail = match id {
        "ITEM-1" => {
            "From: Max Muster <max@example.org>\r\nTo: service@ulb.example\r\nSubject: Drucker kaputt\r\n\
            Message-ID: <m1@example.org>\r\nContent-Type: multipart/mixed; boundary=\"b\"\r\n\r\n--b\r\n\
            Content-Type: text/plain\r\n\r\nDer Drucker druckt nicht.\r\n--b\r\nContent-Type: image/png\r\n\
            Content-Disposition: attachment; filename=\"foto.png\"\r\nContent-Transfer-Encoding: base64\r\n\r\n\
            iVBORw0K\r\n--b--\r\n"
        }
        "ITEM-2" => {
            "From: robot@example.org\r\nAuto-Submitted: auto-replied\r\nSubject: Abwesend\r\n\
            Message-ID: <m2@example.org>\r\n\r\nIch bin nicht da.\r\n"
        }
        "ITEM-3" => "no headers at all",
        "ITEM-4" => {
            "From: erika@example.org\r\nSubject: Fehler beim Abonnenten\r\nMessage-ID: <m4@example.org>\r\n\r\nx"
        }
        _ => return None,
    };
    Some(mail.to_owned())
}

/// Exchange's answer to `GetItem` for the ids in `request`; `BUSY-*` items
/// answer that the server is busy, `DROP-*` items get no message at all.
fn mime_answer(request: &str) -> String {
    let messages: String = request
        .split("<t:ItemId Id=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(|id| match source(id) {
            Some(mail) => format!(
                "<m:GetItemResponseMessage ResponseClass=\"Success\"><m:ResponseCode>NoError</m:ResponseCode>\
                 <m:Items><t:Message><t:MimeContent>{}</t:MimeContent><t:ItemId Id=\"{id}\"/></t:Message></m:Items>\
                 </m:GetItemResponseMessage>",
                ulb_core::secrets::base64(mail.as_bytes())
            ),
            // Exchange leaves the message out altogether.
            None if id.starts_with("DROP") => String::new(),
            None if id.starts_with("BUSY") => "<m:GetItemResponseMessage ResponseClass=\"Error\"><m:MessageText>busy\
                </m:MessageText><m:ResponseCode>ErrorServerBusy</m:ResponseCode></m:GetItemResponseMessage>"
                .to_owned(),
            None => "<m:GetItemResponseMessage ResponseClass=\"Error\"><m:MessageText>gone</m:MessageText>\
                <m:ResponseCode>ErrorItemNotFound</m:ResponseCode></m:GetItemResponseMessage>"
                .to_owned(),
        })
        .collect();
    envelope(&format!(
        "<m:GetItemResponse><m:ResponseMessages>{messages}</m:ResponseMessages></m:GetItemResponse>"
    ))
}

/// An Exchange whose mailbox `service@` holds `items` and whose other
/// mailboxes are empty.
fn exchange(items: Vec<(&'static str, &'static str)>) -> client::HttpFake {
    client::fake()
        .with("exchange.test/*", move |request: &Request| {
            let body = String::from_utf8_lossy(request.body()).into_owned();
            let answer = if body.contains("<m:GetItem>") {
                mime_answer(&body)
            } else if body.contains("service@ulb.example") {
                found(&items)
            } else {
                found(&[])
            };
            client::response().status(200).body(answer)
        })
        .prevent_stray_requests()
}

/// 2026-12-10 05:00 UTC, before the fake mails arrived: a mailbox seen for
/// the first time starts its watermark at "now".
fn before_the_mails(app: &Application) {
    app.travel_to(laravel::time::Timestamp::from_second(1_796_878_800).expect("time"));
}

async fn stored() -> Vec<MailMessage> {
    MailMessage::query()
        .order_by(MailMessage::id.asc())
        .get()
        .await
        .unwrap()
}

async fn mailbox(address: &str) -> MailboxState {
    MailboxState::query()
        .filter(MailboxState::address.eq(address))
        .first()
        .await
        .unwrap()
        .expect("state")
}

#[laravel::test(app = with_mail)]
async fn new_mail_is_stored_once_and_handed_to_every_subscriber(app: Application) {
    before_the_mails(&app);
    let http = exchange(vec![
        ("ITEM-1", "2026-12-10T06:00:00Z"),
        ("ITEM-2", "2026-12-10T06:01:00Z"),
        ("ITEM-3", "2026-12-10T06:02:00Z"),
        ("GONE-1", "2026-12-10T06:03:00Z"),
    ]);
    let report = gateway::poll().await.unwrap();
    assert_eq!(
        (report.mailboxes, report.new, report.known, report.refused, report.later),
        (2, 2, 0, 2, 0)
    );
    assert_eq!(report.errors, Vec::<String>::new());
    let basic = format!(
        "Basic {}",
        ulb_core::secrets::base64(format!("svc-platform:{}", ews_password()).as_bytes())
    );
    http.assert_sent(|request| request.has_header("authorization", &basic));

    let rows = stored().await;
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (rows[0].mailbox.as_str(), rows[0].message_id.as_str()),
        ("service@ulb.example", "m1@example.org")
    );
    assert_eq!(rows[0].automatic, None);
    assert_eq!(rows[1].automatic.as_deref(), Some("Auto-Submitted: auto-replied"));
    assert_eq!(
        mailbox("service@ulb.example").await.received_until,
        "2026-12-10T06:03:00Z"
    );

    let inbound = gateway::load(rows[0].id).await.unwrap().expect("stored mail");
    assert_eq!(inbound.mail.from_name.as_deref(), Some("Max Muster"));
    assert_eq!(inbound.mail.text.trim_end(), "Der Drucker druckt nicht.");
    let file = &inbound.attachments[0];
    assert_eq!(
        (file.name.as_str(), file.content_type.as_str(), file.size),
        ("foto.png", "image/png", 6)
    );
    assert_eq!(
        gateway::attachment_content(file.id).await.unwrap(),
        Some(b"\x89PNG\r\n".to_vec())
    );
    assert_eq!(gateway::attachment_content(999_999).await.unwrap(), None);
    assert!(gateway::load(999_999).await.unwrap().is_none());

    app.job(app::outbox::DeliverDueOutbox).await.assert_succeeded();
    assert_eq!(
        taken(rows[0].id),
        [("Drucker kaputt".to_owned(), vec!["foto.png".to_owned()])]
    );
    assert_eq!(taken(rows[1].id).len(), 1);

    let again = gateway::poll().await.unwrap();
    assert_eq!((again.new, again.known), (0, 2), "found again, stored once");
    assert_eq!(stored().await.len(), 2);
}

#[laravel::test(app = with_mail)]
async fn a_busy_item_holds_the_watermark_and_comes_again(app: Application) {
    before_the_mails(&app);
    let _http = exchange(vec![
        ("ITEM-1", "2026-12-10T06:00:00Z"),
        ("BUSY-1", "2026-12-10T06:05:00Z"),
    ]);
    let report = gateway::poll().await.unwrap();
    assert_eq!((report.new, report.later), (1, 1));
    assert_eq!(
        mailbox("service@ulb.example").await.received_until,
        "2026-12-10T06:00:00Z"
    );
}

#[laravel::test(app = with_mail)]
async fn a_missing_fetch_answer_holds_the_watermark_and_misplaces_no_mail(app: Application) {
    before_the_mails(&app);
    let _http = exchange(vec![
        ("ITEM-1", "2026-12-10T06:00:00Z"),
        ("DROP-1", "2026-12-10T06:01:00Z"),
        ("ITEM-2", "2026-12-10T06:02:00Z"),
    ]);
    let report = gateway::poll().await.unwrap();
    assert_eq!((report.new, report.later), (2, 1), "{report:?}");
    let received: Vec<(String, String)> = stored()
        .await
        .into_iter()
        .map(|mail| (mail.message_id, mail.received_at))
        .collect();
    assert_eq!(
        received,
        [
            ("m1@example.org".to_owned(), "2026-12-10T06:00:00Z".to_owned()),
            ("m2@example.org".to_owned(), "2026-12-10T06:02:00Z".to_owned()),
        ],
        "each mail under its own item"
    );
    assert_eq!(
        mailbox("service@ulb.example").await.received_until,
        "2026-12-10T06:00:00Z"
    );
}

#[laravel::test(app = with_mail)]
async fn a_failing_subscriber_gets_the_mail_again_later(_app: Application) {
    let _http = exchange(vec![("ITEM-4", "2026-12-10T06:00:00Z")]);
    assert_eq!(gateway::poll().await.unwrap().new, 1);
    let report = outbox::deliver_due(10).await.unwrap();
    assert_eq!(report.retrying, 1);
    let id = stored().await[0].id;
    let entry = entry(&format!("mail-inbound-{id}-test_sink")).await;
    assert_eq!(entry.last_error.as_deref(), Some("subscriber down"));
}

#[laravel::test(app = with_mail)]
async fn exchange_errors_are_reported_and_kept_on_the_mailbox(_app: Application) {
    let _http = client::fake()
        .with("exchange.test/*", client::response().status(401).body("Unauthorized"))
        .prevent_stray_requests();
    let report = gateway::poll().await.unwrap();
    assert_eq!(report.errors.len(), 2, "{:?}", report.errors);
    assert_eq!(report.errors[0], "service@ulb.example: EWS HTTP 401: Unauthorized");
    let state = mailbox("service@ulb.example").await;
    assert_eq!(state.last_error.as_deref(), Some("EWS HTTP 401: Unauthorized"));
    assert!(state.last_polled_at.is_some());
}

#[laravel::test(app = with_mail)]
async fn a_soap_fault_and_a_lost_connection_are_reported(_app: Application) {
    let fault = envelope("<s:Fault><faultcode>s:Client</faultcode><faultstring>bad request</faultstring></s:Fault>");
    let _http = client::fake()
        .with(
            "exchange.test/*",
            client::sequence()
                .push(client::response().status(500).body(fault))
                .push(client::failed_connection()),
        )
        .prevent_stray_requests();
    let report = gateway::poll().await.unwrap();
    assert_eq!(report.errors[0], "service@ulb.example: EWS s:Client: bad request");
    assert!(
        report.errors[1].starts_with("it@ulb.example: EWS ErrorConnectionFailed"),
        "{:?}",
        report.errors
    );
}

#[laravel::test(app = with_mail)]
async fn a_failed_fetch_postpones_the_mails_of_the_search(_app: Application) {
    let items = found(&[("ITEM-1", "2026-12-10T06:00:00Z")]);
    let _http = client::fake()
        .with("exchange.test/*", move |request: &Request| {
            if String::from_utf8_lossy(request.body()).contains("<m:GetItem>") {
                client::response().status(503).body("busy")
            } else {
                client::response().status(200).body(items.clone())
            }
        })
        .prevent_stray_requests();
    let report = gateway::poll().await.unwrap();
    assert_eq!((report.new, report.later), (0, 2));
    assert_eq!(report.errors[0], "service@ulb.example: EWS HTTP 503: busy");
    let state = mailbox("service@ulb.example").await;
    assert_eq!(state.last_error.as_deref(), Some("EWS HTTP 503: busy"));
}

#[laravel::test]
async fn without_an_endpoint_or_with_the_bundle_off_nothing_is_read(app: Application) {
    assert_eq!(
        gateway::poll().await.unwrap().skipped.as_deref(),
        Some("MAIL_GATEWAY_EWS_URL is not set")
    );
    app.command("mail_gateway:poll")
        .await
        .assert_successful()
        .assert_error_output_contains("nothing read, MAIL_GATEWAY_EWS_URL is not set");
    app::registry::set_switch(gateway::KEY, 0, false).await.unwrap();
    assert_eq!(
        gateway::poll().await.unwrap().skipped.as_deref(),
        Some("bundle `mail-gateway` is switched off")
    );
    app.job(gateway::PollMailboxes).await.assert_succeeded();
}

fn bad_endpoint() -> Application {
    app::testing::configure()
        .with_env("MAIL_GATEWAY_EWS_URL", "http://exchange.test/EWS/Exchange.asmx")
        .with_env("MAIL_GATEWAY_MAILBOXES", "service@ulb.example")
        .create()
}

#[laravel::test(app = bad_endpoint)]
async fn an_endpoint_without_tls_is_refused(app: Application) {
    let report = gateway::poll().await.unwrap();
    assert_eq!(report.errors.len(), 1);
    assert!(
        report.errors[0].starts_with("MAIL_GATEWAY_EWS_URL must be an https:// URL"),
        "{:?}",
        report.errors
    );
    app.command("mail_gateway:poll").await.assert_exit_code(1);
}

#[laravel::test(app = with_mail)]
async fn the_console_polls_like_the_job(app: Application) {
    let _http = exchange(vec![("ITEM-1", "2026-12-10T06:00:00Z")]);
    // The job first: the mail it stores is one the console then knows.
    app.job(gateway::PollMailboxes).await.assert_succeeded();
    assert_eq!(stored().await.len(), 1);
    app.command("mail_gateway:poll")
        .await
        .assert_successful()
        .assert_error_output_contains("2 mailboxes, 0 new, 1 known, 0 refused, 0 postponed");
    assert_eq!(stored().await.len(), 1);
}

#[laravel::test]
async fn every_inbound_subscriber_is_valid(_app: Application) {
    assert_eq!(app::registry::check(), Ok(()));
    let names: Vec<&str> = gateway::subscribers().iter().map(|s| s.name).collect();
    assert!(names.contains(&"test_sink"), "{names:?}");
}

#[laravel::test]
async fn the_mail_handlers_refuse_what_they_cannot_hand_over(_app: Application) {
    outbox::record(
        gateway::INBOUND,
        "in-1",
        &json!({ "message": 1, "subscriber": "nobody" }),
    )
    .await
    .unwrap();
    outbox::record(gateway::INBOUND, "in-2", &json!({ "subscriber": "test_sink" }))
        .await
        .unwrap();
    outbox::record(
        gateway::INBOUND,
        "in-3",
        &json!({ "message": 999_999, "subscriber": "test_sink" }),
    )
    .await
    .unwrap();
    assert_eq!(outbox::deliver_due(10).await.unwrap().failed, 3);
    assert_eq!(
        entry("in-1").await.last_error.as_deref(),
        Some("no inbound subscriber `nobody`")
    );
    assert_eq!(entry("in-2").await.last_error.as_deref(), Some("payload names no mail"));
    assert_eq!(entry("in-3").await.last_error.as_deref(), Some("mail 999999 is gone"));
}

// --- Operator commands over REST and MCP -------------------------------------

/// A member of the root with a root role holding `mail_gateway.manage`.
async fn operator() -> app::models::User {
    let user = admission::member().await;
    let root = admission::root().await;
    app::roles::give_root_role("Betrieb", |entry| entry.key == gateway::MANAGE, user.id, root.id)
        .await
        .expect("role");
    user
}

fn command(name: &str) -> &'static app::registry::Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

#[laravel::test(app = with_mail)]
async fn the_operator_sees_mails_and_mailboxes_and_polls_on_both_doors(_app: Application) {
    let app = &_app;
    before_the_mails(app);
    let _http = exchange(vec![
        ("ITEM-1", "2026-12-10T06:00:00Z"),
        ("ITEM-2", "2026-12-10T06:01:00Z"),
    ]);
    let operator = operator().await;
    let (status, body) = doors::tool(app, &operator, command("mail_gateway.poll"), &json!({})).await;
    assert_eq!((status, body["new"].clone()), (200, json!(2)), "{body}");
    for (status, body) in [
        doors::rest(app, &operator, command("mail_gateway.messages.index"), &json!({})).await,
        doors::tool(app, &operator, command("mail_gateway.messages.index"), &json!({})).await,
    ] {
        assert_eq!(status, 200, "{body}");
        assert_eq!(body[0]["subject"], "Abwesend");
        assert_eq!(body[1]["from"], "max@example.org");
        assert_eq!(body[1]["attachments"], 1);
        assert!(body[0].get("text_body").is_none(), "no bodies in the list: {body}");
    }
    let first = stored().await[0].id;
    let (_, older) = doors::rest(
        app,
        &operator,
        command("mail_gateway.messages.index"),
        &json!({ "before": first + 1 }),
    )
    .await;
    assert_eq!(older.as_array().map(Vec::len), Some(1), "{older}");
    let (_, none) = doors::rest(
        app,
        &operator,
        command("mail_gateway.messages.index"),
        &json!({ "before": first }),
    )
    .await;
    assert_eq!(none, json!([]));
    let (status, boxes) = doors::rest(app, &operator, command("mail_gateway.mailboxes.index"), &json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(boxes[0]["address"], "it@ulb.example");
    assert_eq!(boxes[1]["received_until"], "2026-12-10T06:01:00Z");
}

#[laravel::test(app = with_mail)]
async fn the_operator_sends_a_test_mail(_app: Application) {
    let app = &_app;
    let received = smtp_server();
    let operator = operator().await;
    let (status, body) = doors::rest(
        app,
        &operator,
        command("mail_gateway.test_mail"),
        &json!({ "to": "max@example.org" }),
    )
    .await;
    assert_eq!(status, 202, "{body}");
    assert!(body["outbox_entry"].as_u64().is_some(), "{body}");
    let (status, _) = doors::tool(
        app,
        &operator,
        command("mail_gateway.test_mail"),
        &json!({ "to": "nope" }),
    )
    .await;
    assert_eq!(status, 422);
    assert_eq!(outbox::deliver_due(10).await.unwrap().done, 1);
    let data = received.lock().unwrap().join("");
    assert!(data.contains("Testnachricht der Plattform"), "{data}");
}

#[laravel::test]
async fn without_the_key_every_command_is_refused(_app: Application) {
    let app = &_app;
    // A lead of the root holds every key that is not root-only, not this one.
    for user in [admission::member().await, admission::lead().await] {
        for (name, input) in [
            ("mail_gateway.messages.index", json!({})),
            ("mail_gateway.mailboxes.index", json!({})),
            ("mail_gateway.poll", json!({})),
            ("mail_gateway.test_mail", json!({ "to": "max@example.org" })),
        ] {
            assert_eq!(
                doors::rest(app, &user, command(name), &input).await.0,
                403,
                "{name} over REST"
            );
            assert_eq!(
                doors::tool(app, &user, command(name), &input).await.0,
                403,
                "{name} over MCP"
            );
        }
    }
    let count = db::query!("SELECT COUNT(*) FROM outbox_entries")
        .scalar::<i64>()
        .await
        .unwrap();
    assert_eq!(count, Some(0), "no test mail without the key");
}

#[laravel::test]
async fn the_switch_blocks_the_commands(_app: Application) {
    let app = &_app;
    let operator = operator().await;
    app::registry::set_switch(gateway::KEY, 0, false).await.unwrap();
    let (status, body) = doors::rest(app, &operator, command("mail_gateway.messages.index"), &json!({})).await;
    assert_eq!(status, 403, "{body}");
    let (status, _) = doors::tool(app, &operator, command("mail_gateway.poll"), &json!({})).await;
    assert_eq!(status, 403);
}

// --- Closing package #40: generic over every command of the bundle ------------------

fn gateway_commands() -> Vec<&'static app::registry::Command> {
    let commands: Vec<_> = app::registry::commands()
        .into_iter()
        .filter(|command| command.bundle == gateway::KEY)
        .collect();
    assert!(commands.len() >= 5, "the gateway's commands are registered");
    commands
}

/// Every command of the bundle, also one added later: refused without the
/// root-only key on both doors, and answering the operator alike on both
/// doors (same status; same body for reads).
#[laravel::test(app = with_mail)]
async fn every_gateway_command_answers_alike_on_both_doors(_app: Application) {
    let app = &_app;
    before_the_mails(app);
    let _http = exchange(vec![("ITEM-1", "2026-12-10T06:00:00Z")]);
    let operator = operator().await;
    gateway::poll().await.unwrap();
    for user in [admission::member().await, admission::lead().await] {
        for command in gateway_commands() {
            // An input the schema admits (#882), so the key decides.
            let input = if command.name == "mail_gateway.test_mail" {
                json!({ "to": "postfach@example.org" })
            } else {
                json!({})
            };
            let rest = doors::rest(app, &user, command, &input).await.0;
            let tool = doors::tool(app, &user, command, &input).await.0;
            assert_eq!((rest, tool), (403, 403), "{} without the key", command.name);
        }
    }
    for command in gateway_commands() {
        let (rest_status, rest_body) = doors::rest(app, &operator, command, &json!({})).await;
        let (tool_status, tool_body) = doors::tool(app, &operator, command, &json!({})).await;
        assert_eq!(rest_status, tool_status, "{}: {rest_body} / {tool_body}", command.name);
        assert_ne!(rest_status, 403, "{} refuses the operator", command.name);
        if command.method == app::registry::Method::Get {
            assert_eq!(rest_status, 200, "{}", command.name);
            assert_eq!(rest_body, tool_body, "{} reads alike on both doors", command.name);
        }
    }
}
