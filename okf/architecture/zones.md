---
type: Architecture
title: Two zones for confidentiality classes
description: The normal zone and the shielded V3 zone for personnel data - one-way data flow, network and build separation, the smooth switch, and the red-team of "users barely notice" against "no leak by operating error".
tags: [architecture, security, confidentiality-class, v3, personnel, zones]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T21:50:00Z }
sources:
  - id: owner
    resource: owner message in the project thread
    title: Message of the owner in the project, 2026-12-08 16:58 UTC
---

# Requirements

Source of every **[E]**: [owner], 2026-12-08 16:58 UTC.

| ID | Requirement | Marker |
|---|---|---|
| SEC-01 | Data is distinguished by confidentiality class; personnel data is class V3: "Bei uns wird nach Informationsklasse unterschieden. Personaldaten sind V3." | [E] |
| SEC-02 | V3 data is stored separately, in a shielded place; an operating error must not let data out: "es kann nicht passieren, dass durch Fehlbedienung Daten raus gehen." | [E] |
| SEC-03 | Extra IP filters and access, ideally network and technical separation. | [E] |
| SEC-04 | Two platforms, one can include the data of the other; the switch between them is smooth through click paths; whoever has the right access and is in the right IP network "merkt es im Grunde nicht". | [E] |
| SEC-05 | There are four classes, V1 to V4: "V1 bis V4". (owner, 2026-12-08 16:59 UTC) | [E] |
| SEC-06 | V4 is data the university may basically never process, because of a very strong impact on its reputation; only with utmost care and measures: "V4 Daten sind, die wir im Grunde niemals verarbeiten dürfen ... Nur mit äußerster Vorsicht und Maßnahmen." (owner, 2026-12-08 16:59 UTC) | [E] |
| SEC-07 | V1 is open data, V2 is intranet: "V1 sind offene Daten, V2 Intranet". (owner, 2026-12-08 17:00 UTC) | [E] |
| SEC-08 | V3 also covers research data and other internal matters: "V3 sind auch Forschungsdaten oder andere Interna." (owner, 2026-12-08 17:18 UTC). "Andere Interna" is not defined further [U]. | [E] |
| SEC-09 | Data derived from V3 content can be traced through the system; from a V3 record a V2 or V1 view can be produced, like views in PostgreSQL: "Abgeleitete Daten von V3 Inhalten lassen sich verfolgen durchs System. Also dass man aus einem V3 Datensatz eine V2 oder V1 Sicht erzeugen kann, wie in PostgreSQL die Views." (owner, 2026-12-08 17:04 UTC) | [E] |
| SEC-10 | The classes are called Vertraulichkeitsklassen (confidentiality classes), not Informationsklassen, across the whole platform: "Statt Informationsklasse heißt es Vertraulichkeitsklasse." "Ja soll umbenannt werden." (owner, 2026-12-13 17:04 and 17:34 UTC). Texts and docs use the new name; code identifiers (`InformationClass`) keep theirs [V]. | [E] |

# Confidentiality class per data element [D]

* Every DocType, every field and every typed entity declares its class
  `V1`, `V2`, `V3` or `V4` in its definition; a missing class is a build
  error (CI check over Rust models and DocType definition files).
* A field's class is at least its DocType's class; a document's effective
  class is the highest of its fields.
* **V1 (open data):** zone N; may be served without sign-in where a bundle
  offers a public view, e.g. public entries of the service catalog API
  (SVC-02) [D].
* **V2 (intranet):** zone N; only for signed-in users. The default class of
  a new DocType or field is V2, so nothing becomes public by omission [D].
* **V3:** zone V3 only. The N build refuses to load a V3 definition; a V3
  custom field cannot be added to a DocType in zone N.
* **V4:** not processed. The engine refuses any DocType or field declared V4
  in both zones. Content cannot be classified by software reliably, so a
  user can mark any artifact "möglicherweise V4": it is hidden at once for
  everyone except a review role, which deletes it or lowers the class; the
  action is audited. No V4 support beyond that until the owner names the
  "Maßnahmen".
* Deterministic tests: one per rule above (missing class, V3 in N, V4
  definition, field class below DocType class, flag hides the artifact).
* **Built (#6) [D]:** `ulb_core::InformationClass` (ordered V1 < V2 < V3
  < V4, default V2), `Zone::admits`, the trait `Classified` for typed
  entities (`CLASS` has no default, so an `impl` without it does not
  compile; fields not listed in `FIELDS` have the entity's class), and
  `Definition` for definitions made at run time. A field added to a
  `Definition` without a class gets the entity's class, **but at least
  V2**: a new field of a V1 DocType is not public until someone declares
  it V1. `Definition::check(zone)` refuses a field below its entity, a
  field declared twice, V3 in zone N and V4 everywhere, and returns the
  effective class. `cargo xtask check-classes` (CI job "Fragments and OKF
  log") fails for any `#[model]` struct without `impl Classified` in the
  same crate (comments ignored, attributes over several lines read); a
  model's `impl` lives in the model's file (`User`: in
  `src/models/information_class.rs` until #8 tests `user.rs`); the
  check for DocType definition files comes with the DocType engine.
* **Built (#6) [D]:** the flag "möglicherweise V4" as a state machine
  `ulb_core::FlagState` (Clear → Flagged → Deleted, or back to Clear by
  lowering): flagged is hidden for everyone except the review role,
  including the user who flagged it; a second flag is refused; only the
  review role deletes or lowers, and lowering only to a class the zone
  admits; a flagged artifact counts as V4, so every admitted class is
  lower, and lowering to V1 is the reviewer's audited decision. Every step returns an `AuditEvent` that the caller stores with
  the framework's time. Storage, the button and the Playwright test follow
  once an artifact bundle and roles exist (follow-up issue).
* **Built (#116) [D]** (decided by Claude under the owner's delegation,
  overridable): the flag is stored per artifact ID in `v4_flags` (one row
  while flagged or deleted; lowering removes it), application module
  `src/v4_flags/`. Every step is kept with its actor and Laravel's clock
  in the append-only `v4_flag_audits` (no command reads it; the review list does not name the flagger either, so flagging stays anonymous) and
  appended to the artifact's event log (`v4.flagged`, `v4.lowered`,
  `v4.deleted`); the history names the reviewer's decisions but logs a
  flag as the platform's step, so viewers of the artifact do not learn
  who flagged. Enforcement is central: `references::resolve` drops
  hidden numbers before a type's resolver runs, so badges, the references
  page, links and histories of every type hide a flagged artifact; list
  and detail queries of a type call `v4_flags::hidden`. Org units: a
  flag hides the unit and its whole subtree (`org::hidden_by_flag`) for
  everyone without the review key: the unit answers like one that does
  not exist at every command, REST and MCP alike, in status and error
  text, and no answer names its id or name (`org::Sight`,
  `org::require_unit`; `tests/hidden_org_units.rs` classifies every
  command field that can hold a unit, team or space and probes each).
  * **[D] 2026-12-20 (#600, PR 754)**, overridable: the space of a hidden
    team is hidden with it (404, left out of lists), and so are the
    records in it, for other readers such as named parties; before, the
    space stayed visible with the team name `null`, but the space's name
    usually repeats the team's. A hidden `parent_id` answers 422 like an
    unknown one. The submitter's own submission stays visible to them.
    Hints that something hidden exists (409 answers, GitHub paths) are
    #755.
  * Review role = permission key `core.v4.review`, root-only; a reviewer
    holds it on the root unit (`roles:bootstrap` gives it to the
    administration).
  * Flagging needs sight of the artifact (else 404, the same as hidden);
    a second flag: 404 for non-reviewers (they no longer see it), 409 for
    the reviewer. The root unit cannot be flagged (422): it would hide
    the whole organisation.
  * Lowering offers only classes the zone admits and not above the
    type's class (`FlagState::lower_choices`); the chosen class is
    recorded in the event. A per-artifact class column is the type's
    part, once a type stores one [U].
  * "Delete" keeps a tombstone row: hidden for everyone, reviewer
    included. Removing the artifact's own data is the type's part (hook
    per artifact type, follow-up) [U].
  * The review list shows the badge only if the reviewer sees the
    artifact under its normal rules; else the ID and "Inhalt für Sie
    nicht sichtbar" [D] (narrow variant, decided by Claude under
    delegation 2026-12-09; the owner may widen it).
  * Web: button "möglicherweise V4" (`resources/js/v4/FlagButton.tsx`,
    two clicks, no browser dialog, UI registry controls) appears on every
    page that passes `v4Reference` to `shell/Page`: the references page
    now, each bundle's artifact pages later. The
    review page is `/v4-flags` (no navigation entry yet).
  * REST and MCP: `v4.flags.index`, `v4.flags.store`, `v4.flags.delete`,
    `v4.flags.lower` (`/api/v4-flags`).

# Design [D]

Decided by Claude under the owner's delegation (16:49 UTC); overridable.

1. **Two deployments of one code base:** zone N (normal) and zone V3
   (shielded). Each has its own PostgreSQL, its own queue, its own file
   store, its own search index, its own secrets.
2. **Build separation:** V3 bundles are compiled only into the V3 build
   (cargo feature `zone-v3`). The N binary does not contain their code,
   DocTypes or migrations. A CI check fails if the N build's dependency tree
   contains a V3 crate.
3. **One-way data flow:** V3 reads from N through N's normal API with a
   read-only service account. N never calls V3 and holds no V3 address or
   credential. V3 data never leaves the V3 zone.
4. **Network:** V3 runs in its own network segment; ingress only from the
   allowed IP ranges (SEC-03); egress only to the N API and to the zone's
   own SMTP relay; N's network cannot reach V3.
5. **Sign-in:** the same identity provider for both, so the switch needs no
   new login; V3 additionally checks the IP range and its own role
   assignment, and asks for a second factor once per session.
6. **Smooth switch (SEC-04):** the same shell, navigation and look in both;
   N shows a static menu entry "Personalbereich" to users who hold the role
   flag in N; V3 pages embed N artifacts (work items, teams) read from N;
   links from V3 back to N open N directly.
7. **What stays in each zone:**

| Data | Zone | Reason |
|---|---|---|
| personnel, skills (ratings per person), training (per person), absences, working time, capacity details (KAP-07) | V3 | personal data of staff [D]; SEC-05 may extend it |
| capacity commitment "zugesagt / nicht zugesagt" (KAP-06), WIP limit per team (KAP-03) | produced in V3, released to N | see release path below |
| everything else, including facilities and the phone directory | N | class V2 by default, V1 only where declared [D]; not personnel files; the phone directory holds work numbers only (V2) |
| data of class V4 | none | refused (SEC-06) |

8. **Release path V3 → N: classified views (SEC-09)** - the only way data
   leaves V3.
   * A *classified view* is a definition, like a PostgreSQL view: source
     DocTypes in V3, selected fields, filters, aggregations, and a declared
     output class V2 or V1.
   * The engine checks the definition deterministically: every output field
     is either of class V2/V1 already or the result of an aggregation over
     a group of at least 5 people [D, against re-identification]; free
     text of V3 fields is never an output; a V1 view may not draw from a
     V2-only output without its own check.
   * A view goes live only after approval by the release role with four
     eyes (two different people) [D]; any change to the definition needs a
     new approval. The approved definition is versioned.
   * The view runs inside V3. Its results are pushed to N through N's normal
     API by a technical account; N stores them as ordinary V2/V1 records.
     There is no other export.
   * **Lineage:** every derived record in N carries the view ID and version
     and the run time, never the IDs of the V3 source records. Inside V3 a
     lineage table maps each run to its source records, so V3 can answer
     "where did this go", and N can answer "where did this come from" up to
     the view, without learning the persons.
   * Examples: "Kapazität zugesagt" per team (KAP-06), WIP limit per team
     (KAP-03), training hours per department, skills coverage per team.
9. **Inside V3, per bundle:**
   * AI and MCP: no external LLM (uniGPT is outside the zone); MCP of V3 is
     reachable only from inside the zone; off by default.
     The rule protects real V3 data: an agent may drive a V3 test
     environment that holds only synthetic data [D].
   * Mail: V3 sends only through its own relay, only to addresses of the
     organisation, only templates without free personal fields [D].
   * GitLab: V3 does not write to GitLab.
   * Search, exports, attachments, logs: stay in V3; logs carry IDs, not
     contents.
   * DocTypes: V3 has its own DocType engine instance; a DocType cannot be
     moved between zones by configuration, only by a code change.

# Built (#16)

Decided by Claude under the owner's delegation; overridable.

* **Zone from the build [D]:** the application's cargo feature `zone-v3`
  makes the V3 build; `app::zones::ZONE` is `Zone::V3` there and `Zone::N`
  otherwise. No setting chooses the zone, so a wrong environment cannot
  turn an N build into V3 or back. Spaces (`spaces::zone()`) and references
  (`references::ZONE`) still read their own constant `N` and move to
  `zones::ZONE` with #160 [U].
* **V3 crates [D]:** a V3-only bundle says `[package.metadata.ulb] zone =
  "v3"` in its manifest and is an optional dependency of the application
  that only `zone-v3` enables. `cargo xtask zone-deps` (CI job "Rust lint
  and tests") walks the normal dependencies of the application in `cargo
  metadata` with default features and fails on any V3 crate (with the way
  to it), on `zone-v3` switched on by another workspace crate, and on an
  unknown zone value. Dev and build dependencies do not count.
* **Settings, one zone each [D]** (`ulb_core::zone::check_settings`, start
  stops on any problem):

| Variable | Zone | Required | Meaning |
|---|---|---|---|
| `ZONE_V3_ALLOWED_IPS` | V3 | yes | networks admitted, CIDR or single addresses, separated by commas or spaces; `/0` and host bits after the prefix are refused |
| `ZONE_N_URL` | V3 | yes | browser address of zone N: the link back, and N's API unless `ZONE_N_API_URL` is set |
| `ZONE_N_API_URL` | V3 | no | address at which V3's server reaches N's API, when it differs from the browser address (#213); default `ZONE_N_URL` |
| `ZONE_N_API_TOKEN_FILE` | V3 | yes | file with V3's read-only token for N's API (`zone:reader-token` in N); must be readable and hold a token at the start (#159) |
| `ZONE_V3_URL` | N | no | browser address of zone V3 for the menu entry |

  A variable of the other zone stops the start, so N holds no V3 network,
  credential or N-API token, and one environment file cannot serve both
  zones. Addresses must be `https://` (plain `http://` only for
  localhost) without user, query or fragment.
* **[V] N's API at its own address (#213):** `ZONE_N_API_URL` may also
  use plain `http://` on a private IP address literal (IPv4 RFC 1918,
  IPv6 `fc00::/7`), never on a name: it is a server-to-server address
  inside the operator's network, such as the gateway of the V3 network
  in Compose (`http://172.30.231.1:8000`), while the browser link
  `ZONE_N_URL` stays as strict as before (`ulb_core::zone::is_internal_url`,
  tests in `crates/core/src/zone_tests.rs`). V3 connects to
  `ZONE_N_API_URL` but sends the `Host` of `ZONE_N_URL`
  (`ulb_core::zone::reader::host_header`): zone N in production trusts
  only the host of its `APP_URL` and answers `400` otherwise (found by
  the first CI run of the Compose smoke), so N needs no V3 setting. The operator command
  `zone:n-api <path>` in zone V3 reads one path with the token and prints
  the answer; the CI job "Docker image" uses it in the Compose smoke
  (zone N issues the token, V3 reads `/api/org/kinds`).
* **`ZONE_V3_URL` in zone N [D]:** the acceptance criterion says "N holds no
  V3 address". The menu entry (SEC-04) needs the browser to know where V3
  is, so N holds this one address as text for a link; N's server never
  connects to it and has no route there (Z5). This reading is a deviation
  for the owner to confirm.
* **Read-only account of zone V3 on N's API [D]** (#159, ahead of the
  general API tokens #89): an operator runs `zone:reader-token <email>` in
  zone N; it creates an account of kind `technical` if missing (refuses a
  person's account), replaces an earlier token and prints the new one
  alone on stdout (`... > n_api_token` makes V3's file). N stores only the
  SHA-256 hash (`zone_reader_tokens`, class V2). Kind `technical` never
  signs in (a session is signed out) and is read-only:
  `registry::execute` refuses every command other than `GET` with `403`,
  for REST and MCP alike, and MCP lists only its `GET` tools. A request
  with `Authorization: Bearer` authenticates by this token only
  (`registry::reader::api_caller`, zone N; zone V3 takes no bearer token).
  What the account may read comes from its roles like any account's; it
  has none at first. Zone V3 reads with `zones::n_api::get(path, query)`:
  only `GET`, only plain paths below `/api/` of `ZONE_N_API_URL` (else `ZONE_N_URL`; no `..`, `//`,
  `%`, query or fragment in the path), token read from the file at each
  call, no redirect followed, a failure or redirect of N is `502`. Path and
  query reach N's logs, so they carry only keys of N's own data, never V3
  data (review of #159). The N-side code lives in
  `src/registry/reader.rs`, not in `src/zones/`, because that folder is
  mutated in the V3 build. Tests: `crates/core/src/zone_reader_tests.rs`,
  `tests/zone_reader.rs` (N), `tests/zones_v3.rs` (V3).
* **Network filter [D]:** global middleware `zones::zone_networks`, first
  of all: in V3 every request whose client address is outside
  `ZONE_V3_ALLOWED_IPS` gets `403`, the sign-in page included. Only `/up`
  answers everyone (no data; the orchestrator probes it from the host).
* **Second factor [D]:** a time-based one-time password (RFC 6238: SHA-1,
  6 digits, 30 s, one step of drift each way; tested against the RFC
  vectors), because the identity provider's own MFA cannot be checked from
  the platform and local accounts have none. Asked once per session after
  sign-in (`zones::second_factor` in the `web` group; pages redirect to
  `/zone/second-factor`, `/api` and `/mcp` answer `403`). The pass is
  stored in the session with the person's ID and the session ID is renewed;
  sign-out ends it. A code works once (the last used step is stored).
  Failed codes: 5 a minute and 20 an hour per person.
* **Admission by role [D] (#158):** the root-only permission key
  `zones.v3.enter` (`ulb_core::zone::ENTER_V3`) admits. Zone V3 checks it
  in its own role assignments on every request (`zones::second_factor`),
  so a revoked role ends access at the next request, even with a factor
  passed earlier in the session. The scope of the assignment does not
  matter (admission is a property of the person; the data seen in V3
  stays with the other keys and their scopes), but the role must be owned
  by the root and the person must still reach the scope
  (`ulb_core::zone::may_enter_v3`). Root-only, so the role "Leitung" of a
  unit (`org:join --manages`) never carries it; `roles:bootstrap` gives it
  to the first administrator, who passes the factor and assigns it to
  others. Without the key, pages go to the factor page, which offers only
  sign-out and does not say whether an enrolment exists; its form answers
  `403` before looking at a code; `/api` and `/mcp` answer `403`.
* **Enrolment [D]:** an operator runs `zone:second-factor <email>` in zone
  V3, which prints the secret and the `otpauth://` address once and
  replaces an earlier secret; it warns when the person lacks
  `zones.v3.enter`. Enrolment alone no longer admits (#158). The secret is
  stored encrypted with the application key (`zone_second_factors`, class
  V3; the table stays empty in zone N).
* **Band and menu entry [D]:** shared props `zone` (`"n"`/`"v3"`) and
  `zoneLink`. The band is the component `ZoneBand`, used by the shell, the
  sign-in page, the second-factor page and the error page (#122). In zone N
  `zoneLink` is `ZONE_V3_URL` only for holders of `zones.v3.enter` in N's
  own role assignments (#158; the account kind no longer decides), and the
  check runs only when `ZONE_V3_URL` is set; in zone V3 it is `ZONE_N_URL`
  for every signed-in person. The link is a full page load.
* **Tests:** rules in `crates/core/src/zone_tests.rs`; zone N in
  `tests/zones.rs`; zone V3 in `tests/zones_v3.rs` (shared admission
  helpers in `tests/admission/`), compiled only by the V3
  build (`cargo test --features zone-v3 --test zones_v3`). Coverage merges
  both runs; mutation runs `src/zones/` in the V3 build ([CI](/ops/ci.md)).
* **Every page shows the band [D] (#122):** `tests/pages/mod.rs` walks the
  route table: every `GET` route, with or without the Inertia middleware
  (parameters filled with `1`) plus a missing path, visited as guest, signed in, and
  signed in with the second factor passed. Every HTML answer must be an
  Inertia page with `zone` = `"v3"` (`every_page_shows_the_band`) or `"n"`
  in the N build (`no_page_shows_the_band`); a new page route is covered
  without touching the test. The frontend half is
  `resources/js/shell/ZoneBand.test.ts`; the browser run is
  `e2e/tests/zone-band.v3.ts` in the CI job E2E, against the V3 build.
  Exception to "specs take `test` from `./fixtures`"
  ([testing](/ops/testing.md)): `*.v3.ts` import it from
  `@playwright/test`, create their own account and get the key
  `zones.v3.enter` with `db:seed organisation` + `roles:bootstrap` (#158),
  pass the second factor in the test (`e2e/tests/totp.ts`); the shared N session never passes it.
  Only the Playwright project `v3` (`ZONE=v3`) runs them.
* **Limit [U]:** the error page gets the shared props only when they
  resolve; if the share itself fails (database down), the error page of a
  V3 build shows no band. The zone is a build constant the frontend cannot
  know otherwise; accepted for now. The framework route
  `/_workflow/resume` (laravel-rust, outside the web group) answers a
  broken signature with the framework's plain 403 page, without band; it
  is the one entry of `NOT_PAGES` in `tests/pages/mod.rs`.
* **Open [U]:** V3's read-only account and token on N's API (#159, after
  #89); the V3 image, compose and Helm layout with its own network, the smoke test "N cannot
  reach V3" (Z5), trusted proxies (Z11) and spaces/references reading
  `zones::ZONE` (#160).

# Red-team: "barely notice" against "no leak by operating error"

| # | Leak path | Answer |
|---|---|---|
| Z1 | Users do not notice they are in V3 and copy or forward data into N (chat, ticket, mail) | Not preventable by software. A permanent zone band in V3 (colour and the word "V3") is shown; the user notices *where* they are, not a *barrier*. This deviates from "merkt es im Grunde nicht" on purpose [D] |
| Z2 | An N page renders V3 data because a link resolver fetches it | N has no route to V3; badges for V3 IDs do not exist in N |
| Z3 | A misconfigured feature switch turns a V3 bundle on in N | The code is not in the N binary (build separation) |
| Z4 | Shared database or backup | Separate servers and backups; restore tests per zone |
| Z5 | Operator error in firewall rules | Default deny in both directions; a smoke test from N's network must fail to reach V3 |
| Z6 | The AI driver or an agent with N credentials | Test and agent credentials are per zone; V3 test data is synthetic |
| Z7 | Small-team aggregates re-identify a person | Classified views aggregate only over groups of 5 or more [D]; checked when the view is saved and on every run (a group that shrinks below 5 is suppressed) |
| Z9 | A classified view is defined carelessly and publishes personal fields | Deterministic check of the definition, four-eyes approval, versioned definitions, re-approval on change |
| Z10 | Several V2 views combined re-identify a person (difference attack) | [U] not fully solvable; views over the same source must use the same groups, and the approval shows the other live views on that source |
| Z8 | Screenshots, printing, photos | Out of reach of software; covered by policy, not by the platform |
| Z11 | Behind a reverse proxy, every request carries the proxy's address; an operator lists the proxy in `ZONE_V3_ALLOWED_IPS` and so admits everyone | [U] the deployment must set Laravel's trusted proxies to exactly the proxy (promise of the sign-in work, I12) before V3 runs behind one; no check yet |
| Z12 | A second-factor pass of one person carries over when another person signs in on the same browser session | The pass stores the person's ID and counts only for that ID; the session ID is renewed on pass and on sign-out (`the_pass_of_one_person_does_not_count_for_another`) |
| Z13 | Guessing six digits | 5 failures a minute, 20 an hour per person; three accepted steps give about 6 in 10^5 per hour (`guessing_is_limited_to_five_codes_a_minute`) |
| Z14 | A copied N environment file starts a V3 build open to all, or an N build holds V3 secrets | Each zone variable belongs to one zone; a foreign one, a missing required one or `/0` stops the start (`zone_n_holds_no_setting_of_zone_v3`, `zone_v3_does_not_start_open_to_every_address`) |
| Z15 | A V3 bundle linked into the N build by a careless dependency | `cargo xtask zone-deps` in CI fails with the dependency path |

# V3 beyond personnel data (SEC-08) [D]

Research data and "other internals" can appear in any free text or file, so
V3 is not limited to the personnel bundles:

* **Bundles that can hold V3 content:** wiki, files, chat, tickets,
  requirements, work items, approvals, flows - every bundle with free text
  or attachments.
* **Zone is a property of the deployment, not of the bundle:** the V3 build
  contains the V3-only bundles **plus** the collaboration bundles (spaces,
  wiki, files, chat, work items, tickets, requirements, workflows,
  automation). The N build never contains the V3-only bundles.
* **Spaces carry a class:** a space (Raum) is V1, V2 or V3; a V3 space
  exists only in zone V3, and everything in it is V3. A project on
  research data gets a V3 space.
* **GitLab in V3:** zone V3 does not write to the GitLab of zone N. Work
  items of V3 spaces are stored by the platform in V3, or in a separate
  GitLab inside the V3 zone if one exists. This is an exception to GRD-01
  and Q1 for V3 data only.
* **Nextcloud in V3:** the same rule: a V3 file store inside the zone.
* **Mail (EWS, Q7):** a V3 space has no mail intake from Exchange unless the
  mailbox itself is V3; tickets with V3 content start in a V3 space.
* **Wrong space:** content put into an N space that turns out to be V3 is
  handled like a "möglicherweise V4" flag: hidden at once, a review role
  moves it to V3 (by copy into V3 and deletion in N) and the action is
  audited.

# Consequences for the rest of the bundle

* Bundles personnel, skills, training and capacity are V3-only bundles;
  the collaboration bundles run in both zones (SEC-08).
  Capacity reads work-item throughput from N through the API.
* Board (KAP-03) and approvals in N receive only released values.
* Q11 and C16 change: personnel data is not "in the platform" but in the
  V3 zone.
