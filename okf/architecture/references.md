---
type: Architecture
title: References and badges
description: Typed artifact IDs (WI-405), the badge resolver each type registers, badges in text with short info and "groß öffnen", links shown on both sides, and why a badge never reveals hidden data (issue 11).
tags: [architecture, core, references, badges, links, zones, confidentiality-class]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T20:30:00Z }
sources:
  - id: requirements
    resource: /requirements/source-2026-12-08.md
    title: Anforderungen_Stakeholder-Plattform.md, WI-03 and UX-05 (owner upload, 2026-12-08)
  - id: issue-11
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/11
    title: "core: References and badges between all artifacts"
---

# Requirements

| ID | Requirement | Marker |
|---|---|---|
| WI-03 | IDs such as "WI-405" are badges everywhere; a click shows a short info in a modal, "groß öffnen" changes the page | [E] |
| UX-05 | Switch quickly between artifacts and link them to each other | [E] |

# IDs [D]

* An ID is `PREFIX-NUMBER`: the prefix has 2 to 6 characters of `A-Z`
  and `0-9`, a letter first; the number has no leading zero and at most
  15 digits, so it is exact in a JavaScript `Number`. `UX-05` is no ID.
* In text an ID stands alone: the characters around it are not letters,
  digits, `-` or `_` (`abcWI-4`, `WI-4-2` and `WI-4_x` hold no ID).
  Rule: `ulb_core::reference::scan`; the browser runs the same rule
  (`resources/js/references/ids.ts`); both test the shared cases in
  `crates/core/src/reference_cases.json`, so they cannot drift apart.
* Every candidate is asked from the server; only IDs it resolves become
  badges. `ISO-8601` or `UTF-8` stay plain text because no type has
  their prefix.

# Artifact types [D]

* A type registers itself with `inventory::submit!(ArtifactType { .. })`
  in its own file ([Runtime self-registration](/architecture/patterns/runtime-self-registration.md)):
  prefix, bundle, German label, the highest class of its artifacts, and a
  batch resolver `fn(Lookup { user_id, numbers }) -> [(number, Badge)]`.
* The start check (`registry::check`) refuses an invalid or duplicate
  prefix, an unknown bundle, and a type whose class the zone does not
  admit: a V3 type cannot start in zone N, V4 nowhere
  (`ulb_core::reference::check_types`).
* First type: organisation units, `ORG-<id>`, V2, visible to every
  signed-in account like the chart itself
  ([Organisation](/architecture/organisation.md)). Their full page is the
  generic `/references/ORG-<id>` until the organisation has pages.

# Visibility: a badge reveals nothing hidden [D]

* The resolver answers only for artifacts the viewer may see; the
  bundle's own rules (institute isolation, roles, V4 flag) decide.
* Unknown prefix, unknown number, hidden artifact and malformed ID give
  the same answer: left out of `references.resolve`, `404` with one text
  everywhere else. Tests compare the answers byte for byte.
* A badge is shown only if the zone admits the artifact's class **and**
  the class is at most its type's class (`may_show`): a resolver cannot
  widen its type. Answers for numbers nobody asked for are dropped.
* A type of a switched-off bundle resolves nothing (instance switch).
* A badge names its artifact's space (`Badge::space`, `None` for none);
  `references::resolve` drops it where its bundle is off in that space,
  so no resolver filters space switches itself (#265). Test:
  `a_bundle_switched_off_in_a_space_resolves_no_badge_there_on_any_door`.
* The browser loads the badges inside a short info's summary only when it
  is opened, so one badge never fetches a chain of parents.
* Abuse case Z2 of [Security zones](/architecture/zones.md) ("N resolves
  V3 references"): zone N has no V3 type (build separation plus the start
  check), so a V3 ID in a text of zone N stays plain text. The build's
  zone is `references::ZONE`, `N` until the V3 build exists (#16).
* At most 50 distinct IDs per request (`MAX_RESOLVE`); more is `422`, so
  a text cannot fan out into unbounded lookups. The browser splits its
  requests and asks each ID once per page.

# Links [D]

* A link joins any two artifacts and has no direction: stored once in
  `reference_links` with the smaller ID as `a`, unique per pair, shown
  on both sides. A pair linked twice (either direction) is `422`, a link
  to itself `422`.
* Creating or removing a link needs both ends visible to the caller;
  otherwise `404`, as for an unknown ID. Roles (#9) may narrow this.
* Viewing: the links of an artifact list only other ends the viewer may
  see, sorted by ID; a hidden end leaves no trace, not even a count.
* Open (#136): any viewer of both ends may remove any link until roles
  (#9) decide; a link whose end was deleted stays stored and invisible,
  and nobody can remove it, until deletion or the event log (#12) cleans
  it up.

# Commands (REST and MCP, bundle `core`)

| Command | REST | What |
|---|---|---|
| `references.resolve` | `GET /api/references?ids=WI-1,ORG-2` | badges of the visible IDs in `ids`, in text order |
| `references.show` | `GET /api/references/{reference}` | badge and links of one artifact |
| `references.links.store` | `POST /api/references/{reference}/links` `{to}` | link two artifacts (`201`) |
| `references.links.destroy` | `DELETE /api/references/{reference}/links/{to}` | remove a link |

# Browser

* `RefText` renders a text with every resolved ID as a badge; `Badge`
  opens the short info in a native `<dialog>` (type, class, title,
  summary with badges, "Groß öffnen" to the artifact's page).
* Page `/references/{reference}`: badge, summary, links with remove
  buttons and a form to link another ID; refusals are German field
  errors.
* Texts that are data (a badge's kind, title and summary, the form's
  field errors) come German from the server, like any stored content;
  `t()` covers the texts of the interface itself
  ([Shell](/architecture/shell.md)) [D].

# Tests

* Core: `crates/core/src/reference_tests.rs` (syntax, scan cases, type
  checks, `may_show`, link ends).
* Feature: `tests/references.rs` with fixture types that exist only in the
  test binary: hidden equals missing, class widening, limit, switch,
  links on both sides, MCP equals REST, page and form.
* Client: `resources/js/references/*.test.ts` (shared cases, badge store).
* Playwright: `e2e/tests/references.spec.ts` (badge, short info, "Groß
  öffnen", linking shown on both sides).
