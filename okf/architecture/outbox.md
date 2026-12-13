---
type: Architecture
title: Outbox
description: How side effects (mail, GitLab writes, webhooks) are recorded in the transaction of the change and delivered by a job with retries, backoff, dedupe keys and an operator view; core slice #14.
tags: [architecture, core, outbox, jobs, notifications, idempotency]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T21:35:00Z }
sources:
  - id: issue-14
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/14
    title: "core: Outbox for notifications"
  - id: queues
    resource: laravel-rust 0.2.0 docs/queues.md, "Database transactions"
    title: A job dispatched in a transaction is pushed after the commit
---

# Problem

A change and its side effect (a mail for TKT-06/KAD-08, a GitLab write, a
webhook) must happen together. Laravel for Rust pushes a job dispatched
inside `db::transaction` only after the commit; if that push fails, the
change is committed and the effect is lost ([queues]). Sending inside the
transaction is worse: a slow receiver holds the transaction, and a
rollback after the send cannot take the mail back.

# Design

* **[D]** A part writes the effect as a row of `outbox_entries` with
  `app::outbox::record(kind, key, payload)` **inside its own transaction**.
  The row exists if and only if the change commits (test
  `a_rolled_back_change_leaves_no_entry`).
* **[D]** Delivery is a queued job, `outbox.deliver`, pushed by the
  scheduler every 10 s. It claims up to 50 due entries in one
  `UPDATE ... WHERE id IN (SELECT ... FOR UPDATE SKIP LOCKED)`, so several
  workers never take the same entry; claiming counts the attempt and sets a
  lease of 300 s. A worker that dies leaves the entry `running`; after the
  lease it is due again (test `a_crashed_attempt_is_claimed_again_after_its_lease`).
  The job's own timeout (4 min) stays below the lease.
* **[D]** One handler per kind (`mail.send`, `gitlab.issue.update`, ...),
  registered by its bundle with `inventory::submit! { OutboxHandler { .. } }`
  ([runtime self-registration](/architecture/patterns/runtime-self-registration.md)).
  `record` refuses a kind without a handler, so a typo fails in the part's
  own tests. The handler answers `Delivered`, `Retry(error)` (temporary:
  timeout, 5xx) or `Reject(error)` (permanent: 4xx, bad payload).
* **[V]** Every handler declares its `connection` (#369): internal, or the
  external kind and the class of the data it sends; an entry above the
  kind's clearance is held before the handler runs
  ([data access](/architecture/data-access.md)).
* **[D] Retry schedule** (`ulb_core::outbox::RetryPolicy::DEFAULT`): 8
  attempts, waits 30 s, 1, 2, 4, 8, 16, 32 min (63.5 min in total), capped
  at 1 h. Reason: a receiver that is down for about an hour (a mail server
  restart, a GitLab upgrade) still gets the effect, and the operator learns
  of a lasting failure within about an hour.
* **Idempotency** has two halves. The table holds one row per `dedupe_key`
  (unique index; a second `record` with the same key is a no-op). The
  handler passes the key to the receiver (mail `Message-ID`, webhook
  `Idempotency-Key`, a GitLab marker), because a delivery can repeat:
  after a crash between the receiver's answer and the stored `done`. So
  delivery is at least once; exactly once *as seen by the receiver*
  ([concurrency invariant 6](/ai-control/concurrency.md)).
* **Operator view:** a failed entry keeps its last error (cut to 2,000
  characters), its attempts and `failed_at`; the job logs a warning.
  `laravel outbox:failed` lists them (exit 1 if any), `laravel outbox:retry
  <id>` makes one pending again with the full schedule, `laravel
  outbox:run` delivers now. **[V] Over REST and MCP (#152):**
  `core.outbox.failed` (`GET /api/outbox/failed`) and `core.outbox.retry`
  (`POST /api/outbox/{entry_id}/retry`), guarded by the root-only key
  `core.outbox.manage` (`403` without it; a lead of the root does not
  hold it). The list shows what the console shows (id, kind, dedupe key,
  attempts, last error, `failed_at`), never the payload, which may carry
  personal data of the effect. Retry answers `404` for an unknown entry
  and `422` for one that is not failed. Tests in `tests/outbox.rs`.
* **Confidentiality class [D]:** rows are V2. An effect of a V3 change is
  recorded in the database of zone V3 ([zones](/architecture/zones.md)), so
  zone N's outbox never holds V3 payloads.
* Laravel's own `failed_jobs` table is not used for effects: the job does
  not retry; each entry carries its own schedule.

# Where it lives

| Part | Path |
|---|---|
| Rules: names, states, backoff, next state, retry check | `crates/core/src/outbox.rs`, tests `outbox_tests.rs` |
| Table | `database/migrations/2026_12_08_213000_create_outbox_entries_table.rs` |
| record, claim, deliver, job, schedule | `src/outbox/mod.rs` |
| Console commands | `src/outbox/console.rs` |
| Tests (transaction, backoff, lease, dedupe, operator) | `tests/outbox.rs` |

# Red team

* Two workers, one entry: `SKIP LOCKED` in the claim; the lease is set in
  the same statement.
* A slow handler beyond the lease would be claimed twice: the job timeout
  (4 min) is below the lease (5 min); the receiver dedupes by key anyway.
* A poison payload: answered `Reject`, never a panic loop; invalid JSON and
  an unknown kind fail at once (test
  `an_entry_without_handler_or_json_fails_for_the_operator`).
* A receiver answering with a huge error page: the error is cut.
* **[U]** Delivery latency under 2,000 users (10 s tick, 50 per run) is not
  measured yet; the load test (#106 family) covers webhook and mail
  delivery ([integration](/architecture/integration-workflows.md), I5).
