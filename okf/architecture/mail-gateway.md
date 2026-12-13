---
type: Architecture
title: Mail gateway
description: Bundle mail-gateway (issue 40, slices 41 and 42, closed by 40) - SMTP out through the outbox, Exchange function mailboxes in through the EWS adapter, hand-over to subscribers such as tickets, platform appointments in the calendar of a function account, loop protection, rights, switch and abuse potential.
tags: [architecture, bundle, mail, smtp, exchange, ews, outbox, tickets, calendar]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-10T07:30:00Z }
sources:
  - id: issue-41
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/41
    title: "mail-gateway: SMTP out and Exchange client in"
  - id: ews-finditem
    resource: https://learn.microsoft.com/en-us/exchange/client-developer/web-service-reference/finditem-operation
    title: EWS FindItem operation
  - id: ews-getitem
    resource: https://learn.microsoft.com/en-us/exchange/client-developer/web-service-reference/getitem-operation-email-message
    title: EWS GetItem operation (email message), MimeContent
  - id: issue-42
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/42
    title: "mail-gateway: Calendar entries through Exchange"
  - id: ews-createitem
    resource: https://learn.microsoft.com/en-us/exchange/client-developer/web-service-reference/createitem-operation-calendar-item
    title: EWS CreateItem operation (calendar item)
  - id: ews-updateitem
    resource: https://learn.microsoft.com/en-us/exchange/client-developer/web-service-reference/updateitem-operation
    title: EWS UpdateItem operation
  - id: ews-deleteitem
    resource: https://learn.microsoft.com/en-us/exchange/client-developer/web-service-reference/deleteitem-operation
    title: EWS DeleteItem operation
  - id: rfc3834
    resource: https://www.rfc-editor.org/rfc/rfc3834
    title: RFC 3834 - Recommendations for automatic responses to electronic mail
  - id: owner-0912
    resource: project chat, 2026-12-10 09:12 UTC
    title: "basic über https."
  - id: laravel-mail
    resource: laravel-rust 0.2.0 docs/mail.md, "Writing a transport"
    title: Laravel for Rust ships no SMTP transport
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| TKT-11 | Requests arrive by mail | inbound: poll, store, hand-over |
| KAD-08 | The platform sends mail itself; templates in German | outbox kind `mail.send`, `templates.rs` |
| S3, Q3, Q7 | SMTP out, Exchange in, no mail server in between; EWS adapter first | [open points](/open-points.md) Q7 |
| SVC-05 | Appointments planned in the platform reach the calendar; through the Exchange client, no Stalwart [D] | calendar: outbox kind `mail.calendar` |

# Model [V]

* **Out.** A part calls `app::bundles::mail_gateway::send(key, &mail)` or
  `send_template(key, template, to, values)` inside its transaction; the mail
  becomes an outbox entry of kind `mail.send` ([outbox](/architecture/outbox.md)).
  The handler checks the mail again, builds it with `lettre` (Laravel for
  Rust has no SMTP transport, [laravel-mail]) and sends it to the relay of
  `MAIL_GATEWAY_SMTP_*`. The message ID is `<key@sender domain>`, so a
  repeated delivery carries the same ID. `5xx` fails the entry for the
  operator, `4xx` and connection errors retry, a missing setting or a
  switched-off bundle keeps it waiting.
* **Every mail of the platform carries `Auto-Submitted`** ([rfc3834]):
  `auto-generated` for notifications, `auto-replied` for answers to an
  incoming mail (template `request_received`), so autoresponders do not
  answer the platform.
* **In.** The job `mail_gateway.poll` runs every minute (also
  `mail_gateway:poll` and the command `mail_gateway.poll`). For each
  function mailbox of `MAIL_GATEWAY_MAILBOXES` it asks EWS `FindItem` for
  the inbox items received at or after the mailbox's watermark (oldest
  first, 50) and fetches their MIME source with `GetItem` (10 per request)
  ([ews-finditem], [ews-getitem]). **The platform only reads**: it never
  marks, moves or deletes, so staff who work in the same mailbox in Outlook
  see it unchanged, and a mail someone already read is still taken. A
  mailbox seen for the first time starts at "now"; old mail is not imported.
* Fetched entries are paired with the found items by position only when
  Exchange sent one per item in order; otherwise by item ID, and an item
  without its entry waits for the next poll (a missing entry once shifted
  every later mail onto the wrong item).
* The watermark moves to the last item before the first one that failed for
  now (busy server); refused items (not a mail, too large, deleted) are
  logged and passed. Items found again are dropped by `(mailbox,
  Message-ID)` (unique index); a mail without Message-ID gets a stable ID
  from the hash of its source.
* **Hand-over.** Storing a new mail records one outbox entry of kind
  `mail.inbound` per registered `InboundSubscriber` in the same
  transaction. The subscriber (tickets, #49) gets an `Inbound`: sender,
  `Reply-To`, addressees, subject, text (from HTML when there is no text),
  HTML, thread IDs (`In-Reply-To`, `References`), `automatic`, and the
  attachments' metadata; bytes come from `attachment_content(id)`. Retries,
  backoff and the operator's view are the outbox's. A subscriber must never
  answer a mail whose `automatic` is set and must be idempotent per mail ID.
* **Loop protection.** `automatic` is set for `Auto-Submitted` other than
  `no`, `Precedence: bulk|junk|list`, `List-Id`, `Return-Path: <>`
  (bounces), Exchange's `X-Auto-Response-Suppress` with `All`, `OOF` or
  `AutoReply`, and mail from the platform's own addresses.
* **Exchange port.** EWS is the first adapter (SOAP over HTTPS, Exchange
  2016 schema, on premises [E]); a Graph adapter comes later behind the
  same calls. The codec is framework-free (`crates/bundles/mail-gateway`),
  the HTTP call uses Laravel's client, faked in tests.
* **[E] EWS login: HTTP Basic over HTTPS** (owner, project chat
  2026-12-10 09:12: "basic über https."). NTLM and Kerberos are not needed;
  Laravel's HTTP client would not support them.
* **Calendar (#42).** A bundle (cadences-calendar, #20) calls
  `schedule_appointment(key, &appointment)` or `cancel_appointment(key)`
  inside its transaction. The row in `mail_gateway_appointments` is the
  platform's appointment; each change counts up its version and records an
  outbox entry `mail.calendar` (`calendar-{key}-{version}`). The handler
  writes the row as it is then into the calendar of the function account
  `MAIL_GATEWAY_CALENDAR`: `CreateItem` with invitations to the attendees,
  `UpdateItem` with `AlwaysOverwrite` (the platform wins over an edit in
  Outlook) and the update to the attendees, `DeleteItem` with the
  cancellation ([ews-createitem], [ews-updateitem], [ews-deleteitem]). An
  older entry that comes late finds Exchange in step and sends nothing.
* Every item carries the platform key as an extended property (fixed
  property set of the platform). Without a known item ID the handler first
  searches the calendar **for that key only**, so a create whose answer was
  lost is never repeated. An item deleted in Outlook comes back on the next
  change; a cancel of it is done.
* **The platform calendar shows only platform appointments:** the platform
  never lists or reads an Exchange calendar; its views come from its rows
  (operator list `mail_gateway.appointments.index`; the user calendar comes
  with #20).
* **[U]** Two workers delivering two entries of the same new appointment at
  the same moment could both create it; the outbox delivers in order and
  this needs two changes within one delivery round.
* **[U]** More than 50 mails within the same second in one mailbox would
  hold the watermark; not expected for function mailboxes.

# Settings

| Variable | Meaning | Default |
|---|---|---|
| `MAIL_GATEWAY_FROM`, `MAIL_GATEWAY_FROM_NAME` | Sender | none: no mail goes out |
| `MAIL_GATEWAY_SMTP_HOST`, `_PORT`, `_SECURITY` | Relay; `starttls`, `tls` or `none` (`none` with a login only to localhost) | none, 587, `starttls` |
| `MAIL_GATEWAY_SMTP_USERNAME`, `_PASSWORD`, `_PASSWORD_FILE`, `_TIMEOUT` | Login (file wins), seconds | none, 30 |
| `MAIL_GATEWAY_EWS_URL` | EWS endpoint, `https://` (`http://` only to localhost) | none: no mailbox is read |
| `MAIL_GATEWAY_EWS_USERNAME`, `_PASSWORD`, `_PASSWORD_FILE` | Login | none |
| `MAIL_GATEWAY_MAILBOXES` | Function mailboxes, comma-separated | required to read mail |
| `MAIL_GATEWAY_CALENDAR` | Function account whose calendar gets the appointments; the EWS login needs delegate rights on it | none: appointments wait in the outbox |

A wrong setting does not stop the start (the check would edit the central
`src/app.rs`); it shows as the outbox entry's error or the poll's error.

# Rights [V]

The commands `mail_gateway.messages.index` (sender, subject, times, robot
reason, attachment count; no bodies), `mail_gateway.mailboxes.index`,
`mail_gateway.appointments.index` (platform appointments with attendees and
sync state),
`mail_gateway.poll` and `mail_gateway.test_mail` need the root-only key
`mail_gateway.manage`. Requesters' mail reaches people through the
subscribers (tickets) and their rights, not through this bundle. The bundle
has no space: only its instance switch counts; off, the poll reads nothing
and outbox entries wait.

# Confidentiality class [D]

Rows are V2 (intranet): a requester's mail holds personal data; an
appointment names staff, times and rooms. The gateway
runs in zone N; V3 content does not belong in a function mailbox.

# Tests

Rules: `crates/bundles/mail-gateway/src/*_tests.rs`. Glue: `tests/mail_gateway.rs`
and `tests/mail_calendar.rs` (a fake Exchange calendar in memory that fails
every search not restricted to one platform key) with a local SMTP server in the test binary and Exchange answered by
Laravel's HTTP fake; no mail leaves the machine in CI. **[U]** A run against
a real Exchange (or Stalwart's EWS) is not part of CI.

# Acceptance criteria of #40

| Criterion | How it is met | Test |
|---|---|---|
| All sub-issues closed | #41 (SMTP out, Exchange in, PR 256) and #42 (calendar, PR 280) are merged and closed | - |
| The switch blocks at least one action and one view | the registry switch refuses every command of the bundle on both doors; off, the poll reads nothing and outbox entries of the gateway wait | `every_switch_blocks_every_command_and_view_of_its_bundle`, `the_switch_blocks_the_commands`, `without_the_key_or_with_the_switch_off_the_calendar_is_refused`, `without_an_endpoint_or_with_the_bundle_off_nothing_is_read`, `without_settings_or_with_the_bundle_off_mail_waits`, `without_the_calendar_setting_or_with_the_bundle_off_appointments_wait` |
| Every command reachable through REST and MCP | every command of the bundle, also a later one, answers alike on both doors and is refused alike without the key | `every_gateway_command_answers_alike_on_both_doors`, `every_api_route_is_a_command_and_every_command_a_route` |
| Abuse potential completed | the table below, one test per risk, checked by `cargo xtask abuse-tests` | `abuse-tests` in CI |

The bundle has no view of its own (no page); its read commands are the
views over REST and MCP. The user calendar comes with cadences-calendar
(#20).

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| M1 | Header injection through subject, names or template values | one-line subject check, names and subject values lose control characters, addresses refuse anything but `local@domain` | `the_subject_is_one_line_of_limited_length`, `values_lose_line_breaks_in_the_subject_only`, `everything_else_is_refused`, `an_invalid_mail_is_refused_before_the_outbox` |
| M2 | Mail loops with autoresponders, bounces or the platform itself | `Auto-Submitted` on every mail; robot mail marked `automatic`, subscribers must not answer it | `robot_mails_are_marked_so_nobody_answers_them`, `the_platforms_own_mail_coming_back_is_marked`, `a_mail_goes_out_through_the_outbox_with_its_headers` |
| M3 | Mass mail through the platform | at most 50 addressees per mail; test mail only with the root-only key; write limit per account (#237) | `addressees_are_needed_and_limited`, `without_the_key_every_command_is_refused` |
| M4 | Reading requesters' mail without right | root-only key on every command, both doors; list without bodies | `without_the_key_every_command_is_refused`, `the_operator_sees_mails_and_mailboxes_and_polls_on_both_doors` |
| M5 | REST and MCP differ | one command each, both doors tested, generic over every command of the bundle | `the_operator_sees_mails_and_mailboxes_and_polls_on_both_doors`, `the_operator_sends_a_test_mail`, `every_gateway_command_answers_alike_on_both_doors` |
| M6 | Switch bypassed | registry switch on commands; poll and handlers check it too | `the_switch_blocks_the_commands`, `without_an_endpoint_or_with_the_bundle_off_nothing_is_read`, `without_settings_or_with_the_bundle_off_mail_waits`, `every_switch_blocks_every_command_and_view_of_its_bundle` |
| M7 | Huge or crafted incoming mail (memory, storage, path traversal in file names) | 25 MiB per mail, 20 attachments, 256 KiB of text and HTML kept, file names without paths | `the_limits_refuse_large_mails_and_many_attachments`, `bodies_are_cut_at_the_limit`, `file_names_lose_paths_and_control_characters` |
| M8 | Passwords in clear text, or a fake Exchange over plain HTTP | SMTP login without TLS only to localhost; STARTTLS required, not opportunistic; EWS only over `https://` | `no_password_in_clear_text_to_another_host`, `ews_urls_need_tls_except_to_this_machine`, `a_server_without_starttls_is_not_used_in_clear_text`, `an_endpoint_without_tls_is_refused` |
| M9 | XML injection into EWS requests, entity tricks in answers | every value escaped; answers read with `roxmltree`, which expands no external entities | `requests_escape_what_they_carry`, `answers_that_are_no_ews_answers_are_invalid` |
| M10 | Mail lost or handed over twice | watermark holds before a temporary failure; unique `(mailbox, Message-ID)`; hand-over through the outbox with retries | `a_busy_item_holds_the_watermark_and_comes_again`, `new_mail_is_stored_once_and_handed_to_every_subscriber`, `a_failing_subscriber_gets_the_mail_again_later`, `fetched_entries_never_go_to_the_wrong_mail`, `a_missing_fetch_answer_holds_the_watermark_and_misplaces_no_mail` |

| M11 | Mass invitations through appointments | at most 50 attendees; only other bundles schedule, no command does | `an_appointment_is_checked_field_by_field` |
| M12 | Reading staff calendars through the platform, or Outlook entries shown in the platform | no request lists a calendar; the only search is restricted to one platform key; the list shows only platform rows, root-only key | `no_request_reads_the_calendar_beyond_one_key`, `the_platform_calendar_shows_only_platform_appointments_on_both_doors`, `without_the_key_or_with_the_switch_off_the_calendar_is_refused` |
| M13 | Duplicate or stale entries in Exchange | key property and search before create; versions; `AlwaysOverwrite` | `a_lost_answer_never_creates_an_appointment_twice`, `changes_before_a_delivery_go_out_once_as_the_latest_state`, `an_item_deleted_in_outlook_comes_back_and_a_cancel_of_it_is_done` |
| M14 | XML injection through subject, text, room or key | every value escaped, keys limited to `a-z0-9._:-` | `a_create_carries_the_key_the_times_and_the_attendees_escaped`, `keys_are_short_lower_case_names` |

* The HTML body is stored as received and never rendered by this bundle; a
  subscriber that shows it must sanitise it.
* Spam and phishing reach the subscribers as they reach the mailbox;
  filtering stays with Exchange.
