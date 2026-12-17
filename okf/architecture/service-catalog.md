---
type: Architecture
title: Service catalog
description: Bundle service-catalog (#90; #92, #292, #91, #93; SVC-01 to SVC-11) - the internal service catalog in the core data set 2.4, the register and its API, visibility, mandatory fields per decision point, phases of service engineering; rights and abuse potential.
tags: [architecture, bundle, service-catalog, service-engineering, api]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-15T17:30:00Z }
sources:
  - id: issue-92
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/92
    title: "service-catalog: Service core data set and API"
  - id: issue-292
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/292
    title: "service-catalog: field list of the core data set 2.4 and mandatory fields per decision point"
  - id: data-set
    resource: project files, experiment-2026-12-10/06_Quellen_PDFs (internal, not in this repository)
    title: Kerndatensatz Service, Metadata Element Set Servicekatalog, Version 2.4; Handbuch Service Engineering
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08, section 6
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| SVC-01 | Service engineering in five phases with decision points | `ulb_bundle_service_catalog::phase`; commands `service_catalog.ready`, `service_catalog.rework` |
| SVC-02 | Fill the core data set and offer it through an API | field table `crates/bundles/service-catalog/fixtures/core-data-set.json`, commands `service_catalog.*` |
| SVC-03, SVC-04 | Sub-columns "in Arbeit" / "bereit"; approval moves a draft on | board on `/services`; approvals of type `SV` (bundle approvals) with the hook `OnApproved` |
| SVC-06 | The draft page feeds the service register | `/services` (register), `/services/{id}` |
| SVC-08 | German only | one German label and help text per field |
| SVC-09, SVC-10 | Internal catalog, for the library only | visibility rules in `ulb_bundle_service_catalog::api` |
| SVC-11 | Health metrics only for certain roles | key `service_catalog.health`, commands `service_catalog.health.show` / `.record`, shown on request |

SVC-05 (appointments) is built by cadences-calendar (#105), SVC-07
(roles planned on a draft) by capacity (#61), which reads the draft from N
([bundles](/architecture/bundles.md)).

# Design [V]

Proposed by Claude under the owner's delegation; overridable.

* **Field table:** the core data set 2.4 is data, not code: element, section,
  API label, German label, type (free text, long text, closed list, open
  suggestion list, set by the platform), list values, help text and the
  decision point from which a field is mandatory (`mandatory_from`, 0 = a
  new draft). Written once by hand from the data set ([data-set]); no names
  of persons. The doctype engine (bundle 23) can take the file over.
* **Record:** the values of a draft are one `jsonb` keyed by the API
  labels. The API (`service_catalog.show`) sends every label, an empty one
  as `null`; `id` is the Service-ID `SV-<n>` (also the artifact ID) and
  `realizationStatus` follows from the phase: "In Vorbereitung" in phases 1
  to 4, "Aktiv" in phase 5, "Abgekündigt" or "Außer Betrieb" only for an
  operated service.
* **Mandatory per decision point** ([issue-292]): a new draft needs name and
  short description (visibility defaults to `privat`, provider to `ULB`);
  points 1 to 4 add fields until the data set is nearly complete before
  operation. An edit never empties a field a passed point needed. Which
  field at which point is an assumption of this page **[V]** (the handbook
  leaves it open; open question for the owner below); changing it is a
  change of the table.

| Point | New fields |
|---|---|
| 0 (new draft) | visibilityLevel, name, shortDescription |
| 1 (after Idee) | mediumDescription, targetGroups, provider |
| 2 (after Konkretisieren) | families, groups, keywords, features, requesters, maintainer |
| 3 (after Konzipieren) | longDescription, variants, quality, serviceLevel, price, requirements |
| 4 (after Implementieren) | webInfo, deploymentTime, accessPoint, operatingHours, supportHours, contactOrganizations, regulations |

* **Visibility:** `privat` for members of the same institution as the unit
  that looks after the service (`OrgTree::can_see`: its domain, units
  above it, shares), as the data set defines it; `lokal` and `öffentlich`
  for every signed-in account in a unit. An account in no unit reads
  nothing: the catalog is for the library only (SVC-10). Integrations with
  an API token read `öffentlich` only once bundle integrations (#89) issues
  tokens. `maintainer` is internal information and never leaves the
  platform.
* **Rights:** key `service_catalog.manage` on the unit that looks after the
  service, a unit whose kind owns services (GRD-11). At most 1000 services.
* **Families and groups:** the data set has closed lists kept by ULB and
  CIT; their values are not in the source, so they are open suggestion
  lists until the values are given **[V]**.
* **Contact:** `contactPeople` holds functions, not names of persons, so the
  catalog stays free of personal data.
* **Phases and sub-columns (#91):** a draft stands in a phase and in one of
  its sub-columns, "in Arbeit" or "bereit" (columns `phase` and `step`; the
  last phase has only "in Arbeit"). A manager marks a draft ready once it
  holds every field its next decision point needs; a ready draft keeps them
  and can go back to work. The register page is the board of the five
  phases with both sub-columns.
* **Decision points are approvals (#91):** a ready draft `SV-<n>` is
  approved by the rules of the approvals bundle for type `SV` (any role,
  RACI or DACI as the bundle's method; the demo names role Leitung under
  DACI). Roles count where the unit that looks after the service sits
  (`OwnedType`), so a lead above the team approves. Whoever wrote the draft
  (created or edited it, table `service_writers`) never approves it. The
  last approval, whichever door it came through, runs the hook `OnApproved`
  of type `SV`: the draft moves to the next phase, in work, and every
  approval is withdrawn so the next point starts afresh. Marking ready and
  going back to work withdraw approvals too, so no approval given before
  the draft was ready counts. Every move is one `UPDATE ... WHERE phase AND
  step`: two moves at once give one move and one `409`.
* **Health metrics (#93):** a service has at most 20 indicators (key,
  German label, value, unit, optional target, which side of it is good);
  each is rated "im Ziel", "außerhalb des Ziels" or "ohne Ziel", in words.
  Only holders of the key `service_catalog.health` on the unit that looks
  after the service (or above) read them; the key goes to whichever roles
  may see them (Leitung holds it like every key that is not root-only).
  Recording sends the whole set and needs that key and
  `service_catalog.manage`, so nobody overwrites values they cannot see;
  integrations record through the same command. The values sit in their own
  table (`service_health`), never in the register, the record, the page's
  props or a search hit, and the page loads them only when someone presses
  "Kennzahlen zeigen", so they reach a shared screen on purpose only. Where
  the numbers come from (tickets, monitoring, metrics-reports) is up to
  whoever records them **[V]**.

# Decided under the owner's delegation [V]

The owner delegated open questions on 2026-12-16 ("decide on the basis of
existing decisions, I may revise later"), so these are no longer open:

* **Mandatory fields per decision point (#292):** the table above stands as
  decided: name and short description from the start, the rest step by
  step up to decision point 4, as the study's notes on the handbook say.
  A change is one edit of `mandatory_from` in the field table; the generic
  test `a_draft_lacking_any_field_mandatory_at_a_decision_point_names_that_field`
  follows it.
* **Service families and groups:** open suggestion lists (type `open_list`,
  as the data set defines them): values typed once are offered again; no
  fixed list until the owner names one.

# Closing package (#90)

How the bundle meets the acceptance criteria every bundle shares
([bundles](/architecture/bundles.md)):

| Criterion | Where it holds |
|---|---|
| All slices closed | #92, #91 and #93 (PR 408) merged; #292 decided above |
| The switch blocks an action and a view | Generic over every bundle: `every_switch_blocks_every_command_and_view_of_its_bundle` |
| Every command on REST and MCP | Generic: `every_get_command_answers_alike_on_both_doors`, `every_write_command_refuses_alike_on_both_doors`; the bundle's own tests compare both doors per command (`tests/service_catalog.rs`) |
| Abuse potential completed | The section below, S1 to S9; `cargo xtask abuse-tests` checks every named test |
| Playwright | `e2e/tests/services.spec.ts`: register, a draft naming what its decision point needs, ready on the board, health metrics on request |
| Requirement criteria | SVC-01 to SVC-04, SVC-06, SVC-08 to SVC-11 `test`; SVC-02.5 stays a gap of #89 (integration tokens), SVC-05 of #105, SVC-07 of #61 |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| S1 | Someone outside the library, or of another institution, reads a private service | Visibility checked on the server for register, page, API and search; an account in no unit reads nothing; hidden and missing answer `404` alike | `the_catalog_is_read_only_inside_the_library_by_visibility`, `only_the_library_reads_the_catalog_and_integrations_only_public_entries` |
| S2 | Someone without the key creates or edits a draft, or creates one for a unit that cannot own services | `service_catalog.manage` on the unit and GRD-11 checked on both doors | `only_a_manager_of_a_service_owning_unit_creates_and_edits` |
| S3 | A draft passes a decision point, or is emptied after it, without the data its phase needs | `missing` per point from the field table; edits keep every field of passed points | `a_draft_lacking_any_field_mandatory_at_a_decision_point_names_that_field`, `an_edit_never_empties_a_field_a_passed_decision_point_needed` |
| S4 | Internal information leaves the platform through the API | Internal fields left out of the integration view | `internal_information_never_leaves_the_platform` |
| S5 | Mass drafts or oversized values | One write limit per account on both doors; at most 1000 services in one statement; lengths and list sizes per field | `the_check_names_every_refused_field`, `every_write_command_refuses_alike_on_both_doors` |
| S6 | One door offers what the other refuses | Every command on REST and MCP in one test | `a_draft_feeds_the_register_and_the_api_sends_the_data_sets_labels`, `every_get_command_answers_alike_on_both_doors` |
| S7 | Someone moves their own draft past a decision point, or an approval given while the draft was still in work counts | The writers of a draft never approve it (four-eyes rule of the approvals bundle); marking ready, going back and moving on withdraw every approval | `the_last_approval_of_someone_who_did_not_write_it_moves_the_draft_on`, `sending_a_ready_draft_back_withdraws_its_approvals` |
| S8 | A ready draft is emptied while its decision point is being decided | An edit of a ready draft keeps every field of its point; only a manager marks ready or sends back | `only_a_filled_draft_is_marked_ready_and_stays_filled` |
| S9 | Health metrics reach someone without the key, or a screen by accident | Own key on the unit, own table and command; no other read carries them (generic over the bundle's GET commands, page and search); shown only on request | `only_holders_of_the_health_key_see_and_record_the_health_metrics`, `health_metrics_appear_only_when_asked_for` |
