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

# Built in #72 [D]

Decided by Claude under the owner's delegation; overridable.

* **Store:** `requirements` (space, newest title, newest and released
  version) and `requirement_versions` (number, title, sections as JSON,
  author; unique per requirement and number). Saving moves
  `current_version` only from the version the editor started on
  (`UPDATE ... WHERE current_version = base`), so two editors get one new
  version and one `409`, never a duplicate. An unchanged save is `409`.
* **Rules** (`ulb_bundle_requirements`): keys `1` to `999.999.999`, at most
  three levels, strictly ascending; at most 100 sections, 20,000
  characters of text, 10 images per section and 20 markers per image;
  markers are `arrow`, `circle` or `rect` with two points per mille and a
  label of at most 80 characters. Unknown fields are refused; every
  problem is named at once (`422`). Every image must be a file of the
  requirement's space.
* **Approvals bound to a version:** a new version deletes the
  requirement's approvals (they named the old content). The post-function
  `requirements.release` records the newest version as released; the page
  says which version is built and which waits.
* **Rights:** reading as the space (and the bundle's switch for it);
  writing with `requirements.write` on the space's team, which the role
  Leitung gets like every non-root key.
* **Commands (REST and MCP):** `requirements.index`
  (`GET /api/requirements`), `requirements.space`
  (`GET /api/spaces/{space_id}/requirements`), `requirements.store`
  (`POST /api/spaces/{space_id}/requirements`), `requirements.show`
  (`GET /api/requirements/{requirement_id}?version=`), `requirements.update`
  (`PUT /api/requirements/{requirement_id}`). No answer names an account
  (`ShowsNoPersons`); approvers come from `approvals.show` under its rules.
* **Pages:** `/requirements` (list, form for a new one in spaces the
  viewer writes in; navigation entry "Anforderungen") and
  `/requirements/{id}` (sections, images with markers, versions with what
  each changed, the approval panel on the right, a link to the workflow
  page; editor of the next version). Images and markers are painted on a
  canvas ([sketch](/design/components/sketch.md)); markers are entered by
  number fields or by two clicks.
* **Demo:** workflow `anforderung` bound to `REQ` (release gated by
  `approvals.approved`), role Leitung approves `REQ` (RACI); in
  Katalogdienste "Merkliste exportieren" released in version 1 with
  version 2 waiting, and "Barrierefreie Trefferliste" with a screenshot
  and three markers (`tests/fixtures/demo-promises/requirements.sql`).

# Built in #74 [D]

Decided by Claude under the owner's delegation; overridable.

* **Intake:** `requirement_intakes` (one per space, own name, open or
  closed), opened by `spaces.manage` like a ticket desk, so a submitter
  never learns the space's name. `requirements.intakes.list` lists the
  open intakes of spaces where the bundle is on.
* **Submission:** `requirements.submit` stores a requirement with the
  submitter's first version and a row in `requirement_submissions`. It
  starts in the workflow's initial state like any requirement; the team
  moves it on. The submitter wrote version 1, so `WriterSource` names
  them and they never approve it. A submission carries no images (files
  of a space the submitter cannot read).
* **Reading:** the submitter reads their own submission (the intake's
  name instead of the space's, no workflow state, no approvals) and lists
  it in `requirements.index`; never the team's other requirements. A
  closed intake keeps the submitter's read access.

# Built in #79 [D]

Decided by Claude under the owner's delegation (2026-12-16: decide on the
basis of earlier decisions, the owner may revise); overridable.

* **Bundle `penpot-link`:** `penpot_links` (requirement, URL, Penpot file
  ID, title, preview file, creator; one link per design and requirement,
  at most 20 per requirement). Commands `penpot_link.list|store|destroy`
  under `/api/requirements/{id}/penpot-links`; the panel "Designs in
  Penpot" on the requirement's page.
* **Only our Penpot:** a link must be `https://` on the host of
  `PENPOT_URL` (default `https://design.penpot.app`), without credentials,
  with a `file-id` that is a UUID; anything else is refused, so a
  requirement cannot carry links to other sites dressed as designs.
* **Title and preview are given by the team** and stored with the link:
  the platform holds no Penpot token and never calls Penpot, so nothing of
  Penpot is copied or synchronised (slice decision). The preview is an
  image file of the requirement's space; a submitter outside the team sees
  the link without the preview. Fetching the title from Penpot with a
  token stays possible later without changing the stored link.

# Built in #73 [D]

Decided by Claude under the owner's delegation (2026-12-16: decide on the
basis of earlier decisions, the owner may revise); overridable.

* **Chain (ANF-02):** `requirement_section_items` links a section key of
  a requirement to a work item (at most 20 per section). Commands
  `requirements.chain` (GET), `requirements.chain.link` and
  `requirements.chain.unlink` under `/api/requirements/{id}/chain`; the
  panel "Stand der Umsetzung" on the requirement's page. Each linked work
  item shows its merge requests and every environment of its repository
  (`delivery_of`), review apps with their merge request. Links follow the
  section key, so they survive new versions; a section that a version
  drops leaves the chain and takes no new link.
* **Stages (ANF-03, `ulb_bundle_requirements::chain`):** a work item is
  in progress once moved between board columns or with a merge request,
  on test with a merge request on an available review app or merged,
  live when merged while an environment of tier `production` is available
  or when closed (by hand too). A section is submitted until the
  requirement is released, then follows its least advanced work item; one
  started item makes it in progress. "Live" does not check that this very
  merge was deployed: the platform reads no single deployments [V].
* **Feedback:** the job `requirements.stages` (every minute, internal
  flow) records each section's stage; a change writes a
  `requirement_feedback` entry that the requirement's readers see, and a
  mail to the submitter through the mail gateway when it is on. The first
  stage of a section is recorded without feedback. Spaces with the bundle
  switched off are skipped.
* **Who sees what:** who sees the space sees the stages and the work items
  they may see themselves; a submitter outside the team sees stages and
  feedback, never a work item (STK-02).

# Built in #289 [D]

Decided by Claude under the owner's delegation (2026-12-16); overridable.

* **Gap (STK-04.2, `chain::incomplete`):** a section is a gap when its
  requirement is released, the section links no work item and another
  section is already in progress or further. Merge requests without a
  work item and work items of a requirement without a section cannot
  occur in this model (links run from a section to a work item, merge
  requests belong to a work item), so the released section without work
  is the one break of the chain.
* **Stakeholders:** a submitter outside the team reads "Stand
  unvollständig" instead of the stage there; the flag `incomplete` stays
  false for them. The team reads the stage with a marker.
* **Gap list:** `requirements.chain.gaps` (GET
  `/api/spaces/{space_id}/requirement-gaps`) lists every gap of the
  requirements a member sees in the space; `404` for who does not see the
  space. Linking the section closes the gap.
* **Mail (STK-01.1):** the stage mail of #73 names the new stage in plain
  words in subject and body.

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

| # | Risk | Answer | Test |
|---|---|---|---|
| R1 | Another team or institute reads or writes a requirement, or learns it exists | Visibility of the space first (`404` alike for hidden and missing), then `requirements.write` on its team (`403`), both doors; the bundle's switch per space | `only_writers_of_the_space_write_and_only_who_sees_it_reads`, `the_switch_of_a_space_stops_its_requirements`, `a_requirement_is_a_badge_and_a_search_hit_for_who_sees_it` |
| R2 | The author approves their own version, or an old approval releases new content | `WriterSource` of `REQ` names the creator and every author; a new version withdraws the approvals | `approvals_are_given_to_a_version_and_release_it`, `every_author_of_a_version_is_a_writer` |
| R3 | A released version is changed afterwards, or a parallel save overwrites another | Versions are only appended; a save names the version it started on (`409`) | `a_requirement_is_written_in_versions_that_never_change` |
| R4 | A marker or image smuggles script or names a file of another space | Markers are numbers and a short text, unknown fields refused, painted on a canvas; images must be files of the requirement's space | `images_are_files_of_the_space_and_carry_markers`, `unknown_fields_are_refused_not_dropped` |
| R5 | One door offers what the other refuses | Every command runs through REST and MCP in one test | `every_command_answers_alike_through_rest_and_mcp` |
| R6 | Mass writes | One write limit per account on both doors (#237) | `every_write_command_is_limited_per_account_on_both_doors` |
| R7 | A stakeholder reads the team's other requirements, tickets or work items (portal) | Submitter reads only their own submissions (#74) and of the chain only stages and feedback, no work item (#73); named parties like submitters and the portal without work items (#76, [stakeholder-portal](/architecture/stakeholder-portal.md) S1-S4) | `whoever_is_not_in_the_team_submits_through_an_open_intake`, `progress_shows_also_when_a_step_was_set_by_hand`, `the_stakeholder_page_shows_no_ticket_board_or_work_item` |
| R8 | A submitter approves their own submission, or submits to a closed or switched-off intake | The submitter is a writer of version 1; closed and unknown intakes answer `404` alike; the door checks the switch of the intake's own space (`403` only to who sees that space) | `a_submission_enters_the_approval_workflow`, `whoever_is_not_in_the_team_submits_through_an_open_intake`, `the_switch_of_the_intakes_space_refuses_a_submission_at_the_door` |
| R9 | A writer links a work item of a team they do not see, learns of one through the chain, or unlinks another requirement's link | Linking needs `requirements.write` and a work item the writer sees (`404` alike otherwise); the chain shows each viewer only work items they see; a link is removed only through its own requirement; at most 20 per section; both doors alike, the bundle's switch per space | `a_section_leads_to_its_work_items_merge_requests_and_environments`, `a_link_is_removed_only_through_its_own_requirement`, `a_section_links_at_most_its_limit_whatever_the_others_hold`, `every_chain_command_answers_alike_through_rest_and_mcp`, `the_switch_of_the_space_stops_the_chain` |
| R10 | A stakeholder learns through the gap list which sections the team has not planned, or the team's other requirements | The gap list is the team's: `404` for who does not see the space; a stakeholder reads only "Stand unvollständig" on their own requirement, never the flag; both doors alike | `a_section_left_out_of_the_chain_reads_incomplete_to_stakeholders`, `every_chain_command_answers_alike_through_rest_and_mcp` |
