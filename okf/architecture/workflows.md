---
type: Architecture
title: Workflows
description: Bundle workflows (#37, first slice #38, WF-01) - a workflow engine for documents like Jira's; versioned definitions, bindings of artifact types, server-checked transitions, post-function hooks, rights and abuse potential.
tags: [architecture, bundle, workflows, documents, jira]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-11T08:00:00Z }
sources:
  - id: issue-38
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/38
    title: "workflows: Workflow engine for documents like Jira"
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| WF-01 | A workflow is a versioned definition of states, transitions, conditions and post-functions | `ulb_bundle_workflows::Definition`, tables `workflows`, `workflow_versions` |
| WF-01 | Any registered artifact type can be bound to a workflow; transitions are checked on the server | `workflows.bindings.update`, `workflows.documents.transition`, `ulb_bundle_workflows::check` |
| WF-01 | Workflows are edited in the UI and through REST/MCP; a definition change is a new version | `/workflows/{id}`, `workflows.store`, `workflows.versions.store` |
| TKT-06 | Per workflow, each transition can send feedback to the requesters, for manual changes and for changes coming from the work item (#39) | post-function `feedback`, `FeedbackSink`, "Feedback to requesters" below |

Design source: [integration and document workflows](/architecture/integration-workflows.md).

# Layout [D]

Decided by Claude under the owner's delegation; overridable.

* Framework-free rules in `crates/bundles/workflows` (`ulb-bundle-workflows`):
  the definition and its checks, the transition check and the
  post-functions as pure functions. The glue in `src/bundles/workflows/`
  stores workflows, versions, bindings and documents and checks rights
  ([bundles](/ops/bundles.md), "First bundle").
* **Definition:** states (key, German label, category `todo`,
  `in_progress`, `done` as Jira's status categories), the initial state,
  and transitions (key, label, `from` states or none for "from every
  state", `to`, conditions, validators, post-functions). Every problem is
  reported at once: limits (50 states, 200 transitions), keys, labels,
  duplicates, unknown states, unknown permission keys or hooks, states
  that cannot be reached from the initial state. Unknown fields are
  refused, not dropped; every tagged variant is a struct variant, because
  serde ignores extra fields of unit variants (found with #38, test
  `no_tagged_variant_accepts_an_extra_field`).
* **Conditions:** `permission` (the actor holds the key on the document's
  team, on the root for an artifact of no space), `assignee`, and `hook`:
  a condition another bundle registers (`ConditionHook`, #44, such as
  `approvals.approved`); it never holds while its bundle is off for the
  space.
  **Validators:** `comment`. **Post-functions:** `assign_to_actor`,
  `unassign`, `set_resolution`, `clear_resolution`, and `hook`: a
  post-function another bundle registers (`PostHook` with
  `inventory::submit!`). A hook runs in the transition's database
  transaction (its error rolls all back) and only while its bundle is on
  for the document's space.
* **Versions:** a stored version never changes; a change is the next
  version (`409` for an unchanged definition). A document starts on the
  newest version of its type's workflow and stays on it; moving running
  documents to a newer version is open [V].
* **Bindings:** one workflow per artifact type (prefix such as `TK`),
  instance-wide [V]; per space or team like Jira's workflow schemes is a
  follow-up. Unbinding stops new documents, running ones go on.
* **Documents:** an artifact on a workflow; its row (`workflow_documents`)
  is written with its first transition, so reading changes nothing. A
  transition changes the state only from the state its check saw
  (`UPDATE ... WHERE state = from`), so two parallel transitions cannot
  both run (`409`).
* **Parallel writes:** creating a key, storing the next version and
  binding a type are one statement each (`ON CONFLICT`), never
  check-then-insert: two managers at the same moment get `409` or the
  later binding, never the unique index's `500`. Found with #38 by the
  browser tests (two projects binding at once); the server tests hold the
  other manager's write open in a second database session, so the race
  happens every time.
* **Editor [V]:** the definition is edited as indented text with a
  readable preview (states, transitions with their rules in German) and
  the server's problems; a form editor with a diagram is a follow-up.
* **Documents on a workflow [V]:** the editor lists up to 50 documents on
  any version of the workflow, newest change first, each linking its page
  `/workflows/documents/{artifact}` (state and approval panel); only those
  the viewer sees (the page's own space check), so no artifact leaks
  (`the_editor_links_the_documents_the_viewer_sees`).
* **Confidentiality class:** every row is V2; a document's state is shown only
  to who sees the artifact, whose class the references already limit per
  zone.

# Feedback to requesters [V] (#39, TKT-06)

* The "simple workflow-status tool" is the workflow itself: a transition
  gets the post-function `feedback` with a German text, at most one per
  transition, 1 to 2,000 characters, placeholders `{{artifact}}`,
  `{{state}}` (label of the state reached) and `{{transition}}`; anything
  else is refused when the version is stored. The editor preview shows it
  as "Rückmeldung an Anfragende".
* Requesters belong to the artifact type, so its bundle delivers the text:
  it registers a `FeedbackSink` for its prefix (`inventory::submit!`),
  which runs in the transition's transaction and only while that bundle is
  on for the space. A type without one has no requesters and ignores the
  feedback; a prefix registered twice fails a test.
* Tickets (`TK`): the text becomes the team's answer on the ticket (never
  internal, so the requester reads it on the portal like every answer) and
  a mail to the requester's address with `[TK-<id>]` in the subject,
  through mail-gateway while it is on and has SMTP (optional integration,
  outbox key `ticket-feedback-<entry>`).
* Manual and automatic changes take one path: every caller, the command
  and a bundle that moves a document on its own (a ticket following its
  work item, #51), runs `workflows::transition`, so the feedback rules
  apply alike.

# Rights [D]

* **See workflows and bindings:** everyone signed in; a definition names
  permission keys, never an account.
* **Create, add a version, bind:** the root-only key `workflows.manage`.
* **See a document:** whoever sees the artifact (its type's resolver,
  `references::located`), else `404` alike for a missing and a hidden
  artifact.
* **Run a transition [V] (#37):** whoever sees the artifact and, for an
  artifact in a space, also sees that space (its team and the units above
  it); then the transition's conditions (`403`) and validators (`422`). A
  reader who sees the artifact but not its space, such as a ticket's
  requester, reads the state and is offered no transition
  (`Facts::reader_only`, `403` on every door). Found in #39: otherwise a
  requester could close their own ticket or send its feedback to
  themselves.
* **Persons (RCH-02):** assignee and actors are named only to who sees
  them as persons; the level above sees `assigned: true` and the history
  without names.

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| W1 | Rights bypass through REST or MCP: a transition the page hides is run through another door | One command per action; `check` runs on the server for every door; the view offers exactly what the server runs | `transitions_are_checked_on_the_server_for_every_actor`, `the_server_runs_exactly_what_the_view_offers`, `available_and_check_agree_for_every_state_transition_and_actor`, `mcp_answers_like_rest` |
| W2 | Another institute learns that an artifact exists | The artifact's resolver decides; a hidden and a missing artifact answer the same `404`, before the switch | `transitions_are_checked_on_the_server_for_every_actor`, `the_switch_of_a_space_stops_its_documents` |
| W3 | A changed definition silently changes running documents | Versions are never changed; documents stay on their version | `a_document_stays_on_the_version_it_started_on` |
| W4 | A malformed definition (unknown field, unreachable state, unknown key) is stored and breaks documents later | Every problem is refused before storing; unknown fields too | `every_error_has_a_case`, `no_tagged_variant_accepts_an_extra_field`, `a_bad_definition_is_refused_with_every_problem_on_both_doors` |
| W5 | Persons of a team shown to the level above through assignee or history | Named only to who sees the person | `assignees_and_actors_are_named_only_to_who_sees_them` |
| W6 | A post-function of a switched-off bundle or a failing one leaves a half-done transition | Hooks run in the transaction, only while their bundle is on | `hooks_run_in_the_transaction_and_only_while_their_bundle_is_on` |
| W7 | Mass transitions | One write limit per account on both doors (#237) | `every_write_command_is_limited_per_account_on_both_doors` |
| W8 | Only administrators change workflows | `workflows.manage` is root-only | `only_managers_change_workflows_and_bindings`, `the_manage_key_is_root_only` |
| W9 | Two managers writing at once corrupt or fail (`500`) | One statement per write with `ON CONFLICT` | `a_binding_made_at_the_same_moment_is_replaced_not_refused`, `a_workflow_created_at_the_same_moment_is_a_conflict`, `a_version_stored_at_the_same_moment_is_a_conflict` |
| W10 | Feedback leaks internal text or reaches the wrong person | Only the text the workflow manager wrote, filled with the ID and labels; delivered by the type's bundle to its requester only; never an internal note | `a_transition_with_feedback_answers_and_mails_the_requester`, `a_feedback_text_is_short_closed_and_uses_known_placeholders_once` |
| W11 | Mail flood to requesters through transitions | One mail per transition run; the write limit on transitions (W7); no mail without the gateway | `a_transition_with_feedback_answers_and_mails_the_requester`, `a_bundle_moving_the_document_itself_gives_the_same_feedback` |
| W12 | A reader of a document (a ticket's requester) runs the team's transitions | Readers see the state but run no transition, checked in the engine so page and server agree | `a_reader_runs_no_transition_whatever_the_conditions`, `available_and_check_agree_for_every_state_transition_and_actor`, `the_requester_reads_the_state_but_runs_no_transition` |
| W13 | One door offers a command the other refuses | Every command runs through REST and MCP in one test; a new command must join its list | `every_command_answers_alike_through_rest_and_mcp`, `the_list_names_every_command_of_the_bundle` |

# Demo data

`demo:seed` creates the workflow "Prüfung mit Freigabe" (Entwurf, In
Prüfung, Freigegeben), binds tickets (`TK`) to it ("Freigeben" sends feedback to the requester)
and submits the demo
ticket "Titel doppelt im Katalog" for review; the approval is left for
whoever tries the demo (`workflows.manage`, the admin account).
