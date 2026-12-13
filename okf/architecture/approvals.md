---
type: Architecture
title: Approvals
description: Bundle approvals (#43, first slice #44, ANF-04, ANF-05) - approval rules that bind a role to an artifact type and/or a space, the four-eyes rule, approvals as a workflow condition; rights and abuse potential.
tags: [architecture, bundle, approvals, workflows, roles]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-12T23:30:00Z }
sources:
  - id: issue-44
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/44
    title: "approvals: Approval rules by role, type and space"
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| ANF-04 | Approvals follow roles the department sets up and assigns itself | `approvals.rules.store` names a run-time role (`core.roles`); `ulb_bundle_approvals::roles_held` |
| ANF-05 | Approval rules per artifact type and per space, or both | `ulb_bundle_approvals::{Rule, applies}`, table `approval_rules` |
| #44 | Whoever wrote an item cannot approve it | `ulb_bundle_approvals::approve`, `WriterSource` per artifact type |
| #44 | Approvals are workflow conditions | condition `{"type": "hook", "key": "approvals.approved"}`, `workflows::ConditionHook` |

# Design [V]

Proposed by Claude under the owner's delegation; overridable.

* **Rule:** a role, an artifact type (prefix such as `TK`), a space, or
  both type and space; one of the two is needed (database `CHECK`). A rule
  applies to a document when every target it names matches; a rule with a
  space never applies to a document of no space. One rule per role and
  target (unique index, `409`), at most 500 rules.
* **Approved:** at least one rule applies and each has an approval that
  counts. A document no rule applies to is never approved, so a workflow
  condition never passes because a rule is missing.
* **Who approves:** whoever sees the artifact and holds the role of an
  open applicable rule where the document lives (the space's team, the
  root for a document of no space), by the same rule as a permission
  (`ulb_core::org::roles::Actor::holds`: scope covers the place, scope in
  the role owner's subtree, reached as a member). One call approves every
  open rule whose role the caller holds.
* **Four-eyes rule:** the bundle of an artifact type names who wrote a
  document (`WriterSource`; tickets: the requester and every author of an
  entry). A writer is refused (`403`) before the role is checked. An
  approval counts only while its approver has not written the document:
  who writes after approving loses the approval, and the next approver
  replaces it. A type without a writer source cannot be approved: no rule
  may name it, and a space rule approves none of its documents.
* **Workflow condition:** the workflows engine gained a generic condition
  `hook` that other bundles register (`ConditionHook`, like the
  post-function `PostHook`). `approvals.approved` holds when the document
  is approved; while the bundle is off for the space it does not hold, so
  a switched-off bundle blocks rather than lets through.
* **Parallel approvals:** each approval is one `INSERT ... ON CONFLICT`
  statement on (artifact, rule); two approvers of one rule at once get one
  approval and one `409`.
* **Open [V]:** an approval is not yet bound to a revision of the document
  (concurrency scenario "approval given while the document changes",
  ANF-08); the approval panel beside the document and RACI/DACI follow in
  #45.

# Rights [D]

* **See rules:** everyone signed in; only rules whose space and whose
  role's owner the caller sees.
* **Add, remove a rule:** `approvals.manage` where it takes effect: on the
  space's team for a rule with a space, on the root for a type in every
  space. A role whose owner does not contain that place is refused
  (`422`): it would take no effect there, so a rule of every space needs a
  role of the root. Rights run before the shape checks, so a caller
  without rights learns nothing about the rules; the 500-rule limit is
  part of the insert statement.
* **Transition race:** the workflow checks hook conditions again inside
  the transaction that moves the state, so an approval withdrawn between
  view and click refuses the transition.
* **See a document's approvals:** whoever sees the artifact (`404` alike
  for a missing and a hidden one). Approvers are named only to who sees
  them as persons (RCH-02).

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| A1 | The author approves their own document, with the right role or through another door | The four-eyes rule is checked on the server before the role, for every door; writing after approving voids the approval | `whoever_wrote_a_document_cannot_approve_it` |
| A2 | Someone without the role approves, or a role takes effect outside its owner | Roles held by the permission rule; a rule refuses a role that does not take effect everywhere it applies (a rule of every space needs a role of the root, found in review) | `only_a_holder_of_an_applicable_role_approves`, `a_role_holds_where_a_permission_of_it_would_hold`, `only_managers_change_rules_where_they_take_effect` |
| A3 | A gated transition runs without approval, or while the bundle is off | The condition is evaluated on the server; unknown or switched-off conditions never hold | `approvals_are_workflow_conditions`, `a_hook_condition_holds_only_when_its_bundle_says_so` |
| A4 | Another institute learns that a document or space exists | `404` alike for hidden and missing artifacts, spaces and rules | `only_a_holder_of_an_applicable_role_approves`, `only_managers_change_rules_where_they_take_effect` |
| A5 | Approvers of a team shown to the level above | Named only to who sees the person | `approvers_are_named_only_to_who_sees_them` |
| A6 | A type that cannot name its writers slips through | Not approvable: no rule names it, it is never approved | `a_document_whose_type_names_no_writers_is_never_approved`, `every_writer_source_and_condition_is_registered_once_for_a_known_type` |
| A7 | Mass rules or approvals | One write limit per account on both doors (#237); at most 500 rules | `every_write_command_is_limited_per_account_on_both_doors`, `the_rules_are_limited` |
| A8 | One door offers a command the other refuses | Every command runs through REST and MCP in one test | `every_command_answers_alike_through_rest_and_mcp`, `the_list_names_every_command_of_the_bundle` |

# Demo data

`demo:seed` adds the rule "Leitung approves tickets (`TK`)" and lets the
lead of Abteilung 1.1 (anna.weber) approve the demo ticket "Titel doppelt
im Katalog", which its requester and the team wrote.
