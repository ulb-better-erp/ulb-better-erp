---
type: Architecture
title: Bundle requirements
description: Requirements management (#71; ANF-01, 02, 03, 07, 11) with the stakeholder portal (#75; STK-01..05) and Penpot links (#78; ANF-10) - documents, versions, approvals, the chain to environments, slices and planned abuse checks.
tags: [architecture, bundle, requirements, stakeholder-portal, penpot, approvals, workflows]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-15T16:30:00Z }
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08, sections 4 and 5 (ANF, STK)
  - id: prototype
    resource: project files, experiment-2026-12-10/04_Prototyp (REQ-12, portal)
    title: The owner's clickable prototype of 2026-12-10 (requirement page, stages, portal)
---

# Scope

Bundles 8 (`requirements`), 9 (`penpot-link`) and 13 (`stakeholder-portal`)
of [bundles](/architecture/bundles.md), requirements ANF-01, 02, 03, 07,
09, 10, 11 and STK-01..05 ([source]). ANF-04, 05, 06 and 08 are built by
[approvals](/architecture/approvals.md); this bundle is their first
document type besides tickets. Code: crates
`crates/bundles/<key>` (framework-free rules) and glue
`src/bundles/<key>/` ([repository layout](/ops/bundles.md)).

# Design [V]

Proposed by Claude under the owner's delegation; overridable. The shape
follows the owner's prototype ([prototype]): requirement `REQ-12` with
numbered sections, versions, approvals on the right, stages per section.

* **Document:** a requirement is the artifact type `REQ` (`REQ-<n>`) in
  one team space, with a title, its submitter and named stakeholders
  (accounts) and its product owner (an account of the team).
* **Versions (ANF-01):** the content is a list of sections, each with a
  stable key (`1`, `2.1`), a heading or text, and images. Saving a change
  stores the next version; a stored version never changes. Sections keep
  their key across versions, so links and stages survive a new version.
* **Approvals (ANF-01, ANF-04..06, ANF-08):** `REQ` registers a
  `WriterSource` (every author of a version) and is set to RACI. A version
  is released when the requirement's workflow passes a transition gated by
  `approvals.approved`; a post-hook records the released version. A new
  version after the release waits for its own approval, while the
  released version stays the one that is built ("Umgesetzt wird Version
  2, Version 3 wartet auf Freigabe").
* **Images with markers (ANF-07):** an image is a file of the files
  bundle in the requirement's space; its markers (arrow, circle,
  rectangle, with a short label) are stored as vectors next to it and
  drawn over it, never burned in, so a marker can be changed in the next
  version.
* **Submission (ANF-11):** an account that is not in the team submits a
  requirement to a space it may submit to; it lands in state
  "Eingereicht" on the requirement's workflow and the submitter becomes a
  stakeholder of it. Submitting needs no right in the space.
* **Chain (ANF-02, ANF-03):** a section links work items; a work item's
  merge requests, review apps and environments come from
  [gitlab-sync](/architecture/gitlab-sync.md) (`delivery_of`). Each
  section has one stage in plain text (STK-04): Eingereicht, Freigegeben,
  In Umsetzung, Auf Test, Live, derived from section -> work item -> merge
  request -> deployment; a manual step (a work item moved by hand) counts
  like an automatic one. A change of stage sends feedback to the
  stakeholders (`FeedbackSink` for `REQ`).
* **Gaps in the chain (#289):** merge requests without a work item, work
  items of a requirement without a section, deployments without a merge
  request are listed for the team; a stakeholder sees only "Stand
  unvollständig" on the stage.
* **GitLab (ANF-09):** diffs and details are linked to GitLab, never
  rebuilt (#291).
* **Penpot (ANF-10):** a link stores a Penpot design URL with its title
  and preview image; no sync of Penpot content (slice decision).

# Stakeholder portal [V]

* **Slim view (STK-02, STK-05):** `/portal/requirements` lists the
  requirements an account is stakeholder or product owner of, with the
  stage in plain text per requirement and section and where to see it
  (STK-01: the environment's link). It shows no ticket, board or work
  item, not even as a badge.
* **Functions (STK-03):** acceptance on test (Passt / Passt nicht per
  section), questions to the team on the requirement, submitting a new
  requirement, the account's own bug reports (its tickets).
* **Who sees a requirement:** whoever sees its space, plus its
  stakeholders and product owner (`Access::Own`, like a ticket's
  requester). A stakeholder never sees the team's other requirements.

# Slices

| Issue | Slice | Requirements | After |
|---|---|---|---|
| #72 | Documents, sections, versions, approvals, images with markers, demo set, search | ANF-01, ANF-07 | declare |
| #74 | Submission by stakeholders | ANF-11 | #72 |
| #73 | Chain to work items, merge requests, environments; stages; feedback | ANF-02, ANF-03 | #72 |
| #289 | Gaps in the chain | ANF-02, STK-04 | #73 |
| #76 | Stakeholder portal with stages and environments | STK-01, 02, 04, 05 | #73 |
| #322 | Questions on a requirement until answered (portal part) | STK-03 | #76 |
| #79 | Penpot links | ANF-10 | #72 |
| #291 | "In GitLab öffnen" | ANF-09 | gitlab-sync |

# Abuse potential [V]

Planned checks; each slice names its tests here.

| # | Risk | Answer |
|---|---|---|
| R1 | A stakeholder reads the team's other requirements, tickets or work items | Visibility per requirement (`Access::Own`), no work item in any portal answer, both doors |
| R2 | The author approves their own version | `WriterSource` of `REQ` names every author of every version; approvals refuses them |
| R3 | A released version is changed afterwards | Versions are never updated, only appended |
| R4 | A marker or image smuggles script | Markers are numbers and a short text, drawn as SVG by the client; images go through the files bundle |
| R5 | Mass submissions from outside the team | Write limit per account on both doors (#237) |
