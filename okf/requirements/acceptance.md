---
type: Requirements Acceptance
title: Acceptance criteria and release scope
description: Every requirement split into testable criteria, its scope for release 1, and the rule that each criterion of the release names a test.
tags: [requirements, release, tests, acceptance, ci]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-14T23:00:00Z }
sources:
  - id: owner-2125
    resource: project thread, 2026-12-14 21:25 UTC
    title: "kannst du tests für die anforderungen und dessen listen erstellen? sodass du dir sicher bist, dass der erste release fertg ist mit den gewünschten features?"
  - id: owner-scope
    resource: project thread, 2026-12-14 21:38 UTC
    title: '"Welche Anforderungen gehören zum ersten Release?" answered "Gesamte Anforderungsdatei"'
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08
---

# Rule

The [trace](/requirements/trace.md) proves that every requirement reached an
issue or a page; it does not prove that anything works. This page splits
every requirement into criteria (`WI-07.1`) a test can check, and gives each
row its scope for release 1 in the last column:

* `test`: in release 1, and at least one test names it;
* `gap #n`: in release 1, not tested yet; the feature or its test is
  missing and issue `#n` builds it (also on a whole requirement nothing
  of which is built yet);
* `later #n`: deferred to a later release (none since the owner's
  decision below);
* `replaced ...` or `not product ...`: a whole requirement the owner
  replaced, or one about the concept phase.

**A criterion is one checkable sentence [E]** (owner 2026-12-18, instead
of Gherkin: "Gegeben/Wenn/Dann ist sehr viel Aufwand pro Anforderung"):
each row says who does what and what then holds, as one sentence (actor,
action, expected result). A row with two results is two rows. Claude
applies this when it splits a requirement and in reviews.

**A test carries its criterion as a tag [E]** (owner 2026-12-18: tags in
the test name instead of comment markers; "die Tests müssen ja grün oder
rot sein"). The tag holds the criterion and the fingerprint of its
wording:

* Playwright, in the title: `test('the division reads the report
  @KPI-04.2:f509', ...)`;
* Rust, at the end of the function name: `fn
  division_reads_the_report_req_kpi_04_2_f509()` (rustc refuses `__` in
  a snake-case name, so `_req_` separates).

Not every test has a tag; a test has at most one, so each aspect has a test
of its own that goes red alone. `cargo xtask requirement-tests tracked.txt
--tags` prints the current tag of every criterion.

**A changed criterion invalidates its tests [E]** (owner 2026-12-18:
Gherkin's advantage, "er würde den Test invalidieren, wenn okf geändert
wurde"). The fingerprint is four hex digits of the FNV-1a hash of the
row's wording (the cells between ID and scope, blanks collapsed). When
the wording changes, every tag of the old wording is stale: the check
fails and names the new tag, and the test is read against the new
sentence before it is tagged again.

**Only end-to-end and feature tests prove a criterion [E]** (owner
2026-12-18: "das wären e2e tests oder? das sind keine unit tests"). Tags
stand on a Playwright test under `e2e/`, a feature test under `tests/`
that drives the whole application through its doors (REST, MCP, pages,
console), or a crate's integration test under `crates/<crate>/tests/`
(the load test against the application). A tag on a unit test (a crate's
`src/`, a Vitest file) fails. Whether a test really checks what the
criterion asks is judged by reading it, when the tag is set and in
reviews. Criteria that only unit tests had named on 2026-12-18, and those
that shared their only test with a sibling criterion when the tags came,
are `gap #783` until a test of their own carries their tag.

**Only a test that ran green proves its criterion.** Two checks:

* `cargo xtask requirement-tests tracked.txt` (CI job "Fragments and OKF
  log") reads the sources. It fails when a defined requirement has no row,
  a `test` row has no tagged test, a `gap` or `later` row has one (the row
  moves to `test`, so the gaps only shrink), a tag names no criterion,
  carries a stale fingerprint or stands on no running test (`#[ignore]`, a
  helper), a test carries two tags, a unit test carries one, or a `//
  req:` comment marker is left. With `--closed closed-issues.txt` it also
  fails a `gap` or `later` row whose issue is closed. With `--log
  main-subjects.txt` (`git log --format=%s`, in the CI) it fails a whole
  requirement that is still one `gap #n` row although issue `#n` already
  has a squash-merged pull request: building a requirement splits it into
  its aspects. It warns about the `gap` criteria of such an issue (found
  2026-12-18: the OKR code of #98 and #99 had merged while STR-01 to
  STR-10 stayed gaps).
* `cargo xtask requirement-results` (CI job "Requirement results", after
  the jobs "Rust lint and tests" and "E2E (Playwright)") reads the reports
  of the run: the libtest output of the Rust tests and the Playwright JSON
  reports of the N and V3 runs. A `test` row needs a test with its current
  tag that ran green; a red tagged test fails; a skipped test proves
  nothing.

**Duplicate candidates are warned about [E]** (owner 2026-12-18: "kriegt
man das irgendwie raus, dass zwei tests dasselbe testen?"). A test
written twice, because the first lost its tag, would pass unnoticed.
Every end-to-end test records the pages and calls it makes to the
application (`e2e/tests/fixtures.ts`, method and path with ids as `:n`).
`requirement-results` warns about a tagged test and another test with
nearly the same sequence: at least four steps each and nine tenths of
their step pairs shared (two untagged tests, such as the walks over every
page, are no candidates). The warning is a candidate, not a failure: a
GitHub annotation on the run, also on `main`, where the nightly review
reads it, looks at both tests and merges them or adds the missing tag. Finding duplicates through the
mutants a test kills comes after release 1 (#789).

**Each aspect its own criterion and its own test [E]** (owner 2026-12-18:
"wenn die Anforderungen verschiedene Aspekte haben, sollten das eben auch
verschiedene Tests prüfen"). A requirement is split into one criterion row
per aspect of the owner's text; the split is judged by reading the text
(Claude does this when a requirement is built and in reviews; a missing
aspect gets its own `gap` row with the requirement's issue). A new
requirement file without a row fails at once ("no row for ...").

**The judged split is recorded [D]** (#779). Every requirement file
carries `x-ulb-aspects`: `open` while its row here is whole, then the
fingerprint (16 hex digits, FNV-1a) of its text before `## Criteria`
together with the ID and wording fingerprint of each criterion row. The
reviewer sets it after checking that each aspect is a criterion of its
own; `cargo xtask requirement-tests` prints the value to set. When the
text or a criterion's wording changes, the value is stale and the check
fails until someone judges the split again, so a new aspect of a changed
requirement cannot slip past. `open` on a split requirement, a value on a
whole one and a missing field fail too (`crate::requirement_aspects`).
First stamps 2026-12-19: 86 split requirements, reviewed on 2026-12-18
by two threads; 102 are `open`.

On success it prints the coverage, the metric of this page: per requirement group
and in total, the tested criteria with their share and the requirement IDs
tested fully, partly or not at all; `--gaps` adds the open gaps per issue.
`crate::requirement_coverage` holds these rules and their tests.
`extension-points.txt` and `cargo xtask extension-points` catch the class
of gap that was found first: a hook one bundle offers that no other bundle
ever fills (the mail intake of tickets, #389).

# Scope of release 1 **[E]**

The owner decided on 2026-12-14 ([owner-scope]) that release 1 holds the
whole requirements file: every product requirement is in scope, none is
deferred. A requirement of a bundle that is not built yet is one row
`gap #n` with the issue that builds it; it is split into criteria when
its slice is built. Only the replaced requirements (GRD-02, GRD-05) and
the concept phase (VOR) are out. Release 1 is complete when this page has
no `gap` left.

**A release goes only when its scope is tested [E]** (owner 2026-12-18,
"klingt sehr gut"): `cargo xtask release-scope tracked.txt` fails while a
row of the release scope is not `test` and lists the open rows per issue.
The release workflow runs it before it prepares a release pull request,
and the CI runs it on that pull request (it changes `VERSION`), also in
the merge queue, so a gap that lands in between blocks the merge. So every gap gets a tagged test at the
latest then, also one whose test was written without its tag. Previews of
`main` (the `:main` image) are no release and are not held back.

A criterion says what is checked, in English; the requirement itself, in
German, is in the [source](/requirements/source-2026-12-08.md) or on the
page that defines its ID.

# Criteria

| Criterion | What is checked | Release 1 |
|---|---|---|
| GRD-01.1 | A work item made in the platform is stored as an issue in GitLab, not twice | test |
| GRD-01.2 | A wiki page written in the platform is stored in the team's GitLab wiki | test |
| GRD-01.3 | Service descriptions are read from catalog-info.yaml files in GitLab | test |
| GRD-02 | Anreicherung mit SQLite | replaced by PostgreSQL, owner (open points Q2) |
| GRD-03.1 | The GitLab connection reports version and edition; an edition without Ultimate is degraded | test |
| GRD-04.1 | Documentation lives in the GitLab wiki of the space | gap #783 |
| GRD-04.2 | Documents are stored in Nextcloud | gap #390 |
| GRD-05 | Eigenentwicklung in TypeScript | replaced by Laravel for Rust, owner (open points Q5) |
| GRD-06.1 | A space bundles work items, desk, wiki, files and chat | test |
| GRD-06.2 | A board with merged cells like Businessmap | gap #27 |
| GRD-07.1 | A change made in GitLab shows in the platform | test |
| GRD-07.2 | Workflows run automations (hooks) on their transitions | test |
| GRD-08.1 | A team that works only in GitLab sees its issue changes in the platform | test |
| GRD-08.2 | A merge request that names a work item in GitLab is linked to it | test |
| GRD-09.1 | A work item without code still lives as an issue in a GitLab project of its team | test |
| GRD-10.1 | GitLab groups map to department, team and projects | test |
| GRD-11.1 | A service is owned by exactly one team | gap #783 |
| GRD-12 | Kosten bleiben außen vor (a constraint on personnel and capacity) | gap #58 |
| GRD-13 | Kein Asset-Management (a constraint on facilities) | gap #68 |
| GRD-14.1 | Every command is offered over MCP with the same answers as REST | test |
| GRD-14.2 | An AI client drives the web client over MCP and sees the effect | test |
| GRD-14.3 | uniGPT is connected for MCP and AI in the user interface | gap #85 |
| GRD-15.1 | A platform user's change goes to GitLab with the platform's account; the history names the person | test |
| BRD-05.1 | Each team has one space, its services are sections in it | test |
| BRD-05.2 | Wiki, files and chat belong to the space | gap #783 |
| BRD-06.1 | Several work items are made from one ticket, for several spaces or one | gap #51 |
| BRD-06.2 | Several work items from one ticket in the same space carry different priorities or lanes | gap #51 |
| WI-01.1 | A click on a card shows the short info, "Groß öffnen" the full page | test |
| WI-02.1 | The chat column is never covered by a work item | test |
| WI-03.1 | IDs in a text become badges of the artifacts the reader sees | test |
| WI-03.2 | A click on a badge shows its short info, "Groß öffnen" changes the page | test |
| WI-04.1 | Changes from GitLab are kept with GitLab's time stamp | test |
| WI-04.2 | The history of a work item tells who changed what and when | test |
| WI-04.3 | The full page shows the history and the flow per column | test |
| WI-05.1 | Work items are linked with the GitLab kinds blocks, is blocked by, relates to | test |
| WI-05.2 | A blocked card shows the hint until its blocker is done | test |
| WI-06.1 | A work item made from a ticket links to the ticket and back | gap #51 |
| WI-07.1 | A work item keeps a checklist | test |
| WI-07.2 | A ticket keeps a checklist for its team; the requester does not see it | test |
| WI-07.3 | Other suitable artifacts (requirements, measures, service drafts) keep a checklist too | gap #391 |
| WI-08.1 | Each user chooses how a card opens: short info, docked below or full page; the choice is remembered | test |
| WI-09.1 | Work across teams becomes one measure with one work item per team | test |
| WI-10.1 | A team edits work items in the platform and the change goes to GitLab | gap #783 |
| WI-10.2 | A work item shows its merge requests, pipelines and environments | test |
| WI-11.1 | The full page shows thread, details, GitLab and files side by side | test |
| CHT-01.1 | Each space has its own chat in the platform | test |
| CHT-01.2 | The chat is the platform's own; the checks refuse Matrix, tuwunel and Mattermost in the stack | gap #467 |
| CHT-02.1 | The chat column is on the right, always visible and can be collapsed | gap #783 |
| CHT-03.1 | A thread per artifact, only on an artifact the writer sees | test |
| CHT-03.2 | Threads show in the space chat as blocks that expand | test |
| CHT-03.3 | A thread block in the space chat leads to its artifact with one click | gap #469 |
| CHT-04.1 | An artifact's page prefills its reference, and the prefill can be switched off | gap #783 |
| CHT-04.2 | Switch between space chat and thread, and start a chat on the shown artifact | test |
| CHT-05.1 | Actions with / | test |
| CHT-05.2 | References with # | gap #783 |
| CHT-05.3 | Mentions with @ notify the person | test |
| CHT-06.1 | A work item and a wiki page are linked, shown on both sides | test |
| CHT-06.2 | Files of each side show on the other, one level deep | test |
| CHT-07.1 | Files are a list sorted by name, newest or largest | test |
| CHT-07.2 | Each file carries a badge of its origin | test |
| CHT-07.3 | Details show on hover | test |
| CHT-08.1 | The wiki lives with the team's space, in the team's GitLab group | test |
| ANF-02 | Nachverfolgung bis in die Umgebungen | gap #289 |
| ANF-03 | Fortschritt ohne Vollautomatisierung | gap #289 |
| ANF-04.1 | Approvals are given by roles that are defined at run time | test |
| ANF-05.1 | Approval rules bind to a document type, a space or both | test |
| ANF-06.1 | RACI and DACI name the parts; only the approving part gates | test |
| ANF-08.1 | The approvals show in a panel right of the document | test |
| ANF-09 | Nichts nachbauen, was GitLab zeigt | gap #291 |
| ANF-10 | Verknüpfung mit Penpot | gap #79 |
| STK-01 | Rückmeldung zum Stand und zur Umgebung | gap #289 |
| STK-02 | Schlanke, eigene Sicht | gap #76 |
| STK-03 | Funktionsumfang der Stakeholder-Sicht | gap #322 |
| STK-04 | Stand in Klartext-Stufen | gap #289 |
| STK-05 | Product Owner bekommt dieselbe schlanke Sicht | gap #76 |
| SVC-01.1 | Five phases of service engineering with a decision point between each two | gap #783 |
| SVC-01.2 | A draft lacking any field mandatory at a decision point is refused with that field named | test |
| SVC-01.3 | An edit never empties a field a decision point the draft passed needed | test |
| SVC-01.4 | A draft moves through the phases on the platform | test |
| SVC-02.1 | The core data set 2.4 is a field table; the API uses its labels (contract pinned) | gap #783 |
| SVC-02.2 | A new draft needs name and short description; only a manager of a service-owning unit creates and edits | test |
| SVC-02.3 | The API record holds every label, with Service-ID and status from the platform, on REST and MCP | test |
| SVC-02.4 | The form generated from the field table sends every field and clears empty ones | gap #783 |
| SVC-02.5 | Integrations read public entries through the API with a token | gap #89 |
| SVC-03.1 | Every phase before the last has the sub-columns "in Arbeit" and "bereit"; "bereit" raises its decision point | gap #783 |
| SVC-03.2 | Only a draft holding every field its decision point needs is marked ready, by a manager, and stays filled while ready | test |
| SVC-03.3 | A ready draft goes back to work and its approvals so far are withdrawn | test |
| SVC-03.4 | The register is a board of the phases and their sub-columns; a ready draft shows its approvals | test |
| SVC-04.1 | An approved ready draft goes to the next phase, back in work | gap #783 |
| SVC-04.2 | The last approval at the decision point, by someone who did not write the draft, moves it on; the next point starts without approvals | gap #783 |
| SVC-05 | Terminplanung für Entscheidungspunkte | gap #105 |
| SVC-06.1 | The status of the data set follows from the phase of the draft | gap #783 |
| SVC-06.2 | The service register is fed from the drafts | test |
| SVC-07 | Ressourcenplanung am Serviceentwurf | gap #61 |
| SVC-08.1 | The core data set has one German label and help text per field, no second language | gap #783 |
| SVC-09.1 | The register lists the library's internal services in the core data set | gap #783 |
| SVC-10.1 | Visibility privat, lokal, öffentlich decides who reads; nobody outside the library | gap #783 |
| SVC-10.2 | Register, page and API answer by visibility; hidden and missing alike | test |
| SVC-11.1 | A health metric is on target only on the good side of its target, and says so in words | gap #783 |
| SVC-11.2 | Only holders of service_catalog.health on the unit that looks after the service see its metrics; recording needs that key and service_catalog.manage | test |
| SVC-11.3 | No other read of the catalog (register, record, page, search) carries a metric | test |
| SVC-11.4 | The page writes values and targets the German way | gap #783 |
| SVC-11.5 | The page shows the metrics only when asked for (screen sharing on purpose) | test |
| TKT-01.1 | Tickets live in the platform's own store | test |
| TKT-01.2 | Status changes give automatic feedback to the requester | test |
| TKT-01.3 | A ticket leads to work items (project management) | gap #51 |
| TKT-02.1 | A request written in the portal reaches the team | test |
| TKT-02.2 | A request by mail becomes a ticket, a reply joins its ticket | gap #389 |
| TKT-03.1 | The team answers in the ticket in the platform, the requester reads it | gap #783 |
| TKT-04.1 | Every bundle has a load scenario and a run fails outside its thresholds | test |
| TKT-05.1 | Text blocks with placeholders are filled in for a ticket | test |
| TKT-05.2 | Internal notes never reach the requester | test |
| TKT-05.3 | The team sets a deadline by hand, which wins over the SLA's | test |
| TKT-05.5 | The team sets the status by hand | test |
| TKT-06.1 | A transition is configured with a feedback text that is mailed to the requester | test |
| TKT-06.2 | The same feedback when another bundle moves the document | test |
| TKT-09.1 | One ticket gives work items for several teams | gap #51 |
| TKT-10.1 | The team pulls the next free ticket | test |
| TKT-10.2 | The department head pushes a ticket to another team | test |
| TKT-10.3 | A person assigns themselves, nobody takes it over | test |
| TKT-10.4 | An AI agent suggests and learns from corrections | gap #87 |
| TKT-11.1 | A request with the university login | test |
| TKT-11.2 | A request by mail without a login | gap #389 |
| TKT-12 | Notfall: Work Item direkt aus der Notfallkarte | gap #53 |
| AUT-01 | Automatisierungen im Workflow | gap #81 |
| AUT-02 | Workflows in GitLab CI auslösen | gap #83 |
| AUT-03 | KI-Agent mit Bestätigung | gap #86 |
| AUT-04 | Werkzeuge nachrüstbar | gap #81 |
| AUT-05 | Genehmigte Prozesse laufen deterministisch | gap #222 |
| AUT-06 | Abläufe als Code in JavaScript | gap #81 |
| AUT-07 | Isolierte Ausführung, Daten nur über Werkzeuge | gap #81 |
| AUT-08 | Code einsehbar, aber nicht im Vordergrund | gap #81 |
| AUT-09 | Freigabe von Werkzeugen und Abläufen über eine Rolle per MR | gap #83 |
| AUT-10 | Bei Abweichung anhalten und fragen | gap #82 |
| AUT-11 | Umkehrbarkeit je Werkzeug | gap #82 |
| AUT-12 | Nicht umkehrbare Schritte am Anfang bestätigen | gap #82 |
| STR-02.1 | The organisation chart is data with any levels; everyone signed in reads it | test |
| STR-07 | Agil statt Wasserfall: Kanban und OKR unter einem Dach | gap #62 |
| FLV-01 | Prozess nach Flight Levels | gap #101 |
| FLV-02 | Flow Items als Kategorien | gap #101 |
| FLV-03 | Ebenen grafisch zusammen darstellen | gap #101 |
| FLV-04 | Flusskarte als Hauptansicht | gap #101 |
| FLV-05 | Linien zeigen, worin eingezahlt wird | gap #101 |
| FLV-06 | Nach unten wachsen, nicht zur Seite | gap #101 |
| FLV-07 | Wie FL2-Aufgaben in FL3 aufgehen | gap #102 |
| FLV-08 | Zwei Darstellungen umschaltbar | gap #102 |
| FLV-09 | Gruppierung nach Abteilung konfigurierbar | gap #102 |
| FLV-10 | Dezernatssicht ohne Epics, Freigabe möglich | gap #102 |
| FLV-11 | Maßnahmen-Boards selbst anlegen und auflösen | gap #102 |
| FLV-12 | Methodenwahl: Flight Levels statt Alternativen | gap #100 |
| KAD-01 | Kanban-Termine einfach planen | gap #104 |
| KAD-02 | Plattform bereitet vor und kündigt an, Einladung durch uns | gap #104 |
| KAD-03 | Termine zusammenlegen | gap #104 |
| KAD-04 | Klarer Arbeitsfluss für Termine | gap #104 |
| KAD-05 | Kalenderansicht, auch für Team-Events | gap #105 |
| KAD-06 | Canvas nur für Reviews, Planung als Formular | gap #104 |
| KAD-07 | Moderation als Rolle, Teilnehmende ergänzen | gap #104 |
| KAD-08 | Ankündigung im Raum und per Mail | gap #104 |
| KAD-09 | Abschätzung und Hinweise aus anderen Teams | gap #105 |
| KAD-10 | Welche Kanban-Formate es braucht | gap #104 |
| KAP-01 | Kapazitätsplanung mit Teilzeit und freien Tagen | gap #60 |
| KAP-02 | Abwesenheiten von Hand nachpflegen | gap #58 |
| KAP-03 | WIP-Grenzen passen sich an | gap #61 |
| KAP-04 | Prognose mit Wahrscheinlichkeit | gap #62 |
| KAP-05 | Puffer legt die AL fest | gap #60 |
| KAP-06 | „Kapazität zugesagt“ statt „reicht“ | gap #61 |
| KAP-07 | Kapazitätsdetails nur für die zuständige AL | gap #60 |
| KPI-01.1 | The four DORA keys of a service come from GitLab's production deployments, the merge requests they shipped and the incidents of its linked projects, as GitLab defines them | test |
| KPI-01.2 | Each key reads in plain words (a cadence, a duration in minutes, hours or days) with the count it rests on; a key without data says so | test |
| KPI-01.3 | Service metrics beyond DORA (availability, response time) are shown beside them | test |
| KPI-02.1 | A service's metrics show only to holders of the view key on its owning team (the department head by default) who are cleared for its data class; others get 404 alike for hidden and missing | test |
| KPI-02.2 | GitLab's own analytics cannot show the numbers past the release: exposing GitLab roles are listed to the department head | gap #288 |
| KPI-03.1 | Availability and response time of a service come from Grafana's API through the operator's queries, with only the service's plain name put in; a failed read keeps the last values and says why | test |
| KPI-04.1 | Reports cover half years and years; the department head reads them any time, the division by half year, the directorate only by year | gap #783 |
| KPI-04.2 | The division and the directorate read a report only after the department head released it | test |
| KPI-05.1 | Only the head of the unit itself releases its report; nobody above or below can release or force it | test |
| CRM-01 | Organisationen als Stakeholder der Services | gap #95 |
| CRM-02 | Mit dem Servicekatalog verbunden | gap #96 |
| CRM-03 | Schnell zu Tickets und Dokumenten | gap #96 |
| CRM-04 | Absprachen erfassen und am Ticket abrufen | gap #96 |
| CRM-05 | Schnell ausfüllbar, wenige Pflichtfelder | gap #95 |
| CRM-06 | Kontaktdaten erst von Hand, dann aus dem Verzeichnis | gap #95 |
| CRM-07 | Interne Ansprechpersonen ohne Doppelpflege | gap #96 |
| CRM-08 | Klare Auflistung, wer einen Dienst nutzt | gap #96 |
| CRM-09 | Arten der Beziehung, Matrix optional | gap #95 |
| CRM-10 | CRM als Kanban-Format | gap #104 |
| RCH-01.1 | Roles are created, renamed and deleted at run time | test |
| RCH-01.2 | Roles are assigned to persons within the own scope | test |
| RCH-02.1 | The division sees no persons of the teams below | test |
| RCH-02.2 | The division sees no load of the teams | gap #60 |
| RCH-03.1 | Stakeholders sign in to the platform without a GitLab account | test |
| UX-01.1 | Every page is reachable by a click | test |
| UX-01.2 | Scenario runs stay within the usability budgets | test |
| UX-02.1 | Light by default, ignores the system mode, a switch to dark persists | test |
| UX-03.1 | The search is in the top bar, "Mir zugewiesen" is the first entry | test |
| UX-04.1 | Refusals read as German sentences, never as codes or details of the server | test |
| UX-05.1 | Artifacts link each other and the link shows on both sides | test |
| UX-06.1 | All texts are German and the page language is German | test |
| VOR-01 | Design-Runden mit drei Varianten | not product (concept phase) |
| VOR-02 | Review-Website mit Dashboard, ohne Neuladen | not product (concept phase) |
| VOR-03 | Klickbarer Prototyp | not product (concept phase) |
| VOR-04 | Recherche auf Wunsch | not product (concept phase) |
| ERP-01 | ERP scope | gap #55 |
| ERP-02 | ERP scope | gap #58 |
| ERP-03 | ERP scope | gap #66 |
| ERP-04 | ERP scope | gap #64 |
| ERP-05 | ERP scope | gap #68 |
| ERP-06 | ERP scope | gap #70 |
| ERP-07 | ERP scope | gap #55 |
| ORG-01.1 | Institutes see only their own members and data | test |
| ORG-01.2 | Data is edited centrally and decentrally | test |
| GEN-01.1 | A load test with many users passes its thresholds | test |
| GEN-01.2 | Levels of the organisation are data, any names work | test |
| CAT-01.1 | The docs of a service show from its GitLab repository with their navigation | test |
| CAT-01.2 | A site built elsewhere is linked out | test |
| CAT-02.1 | Backstage's descriptor format is accepted as specified | gap #783 |
| CAT-02.2 | Entities are read from catalog-info.yaml in GitLab repositories | gap #783 |
| CAT-03.1 | A service described in the UI becomes one merge request in its GitLab repository | test |
| CAT-04.1 | Extra information (owning team, stakeholders) comes from a DocType definition | test |
| CAT-04.2 | Three confidentiality classes: data, code, documentation | test |
| CAT-05.1 | An entity shows its relations from both ends | test |
| CAT-05.2 | A dependency graph of systems, components, APIs and resources | gap #341 |
| BI-01 | Superset shows BI data | replaced by native dashboards BI-07, owner 2026-12-16 ([BI platform](/requirements/bi-platform.md)) |
| BI-02.1 | pg_ducklake runs as the warehouse of the BI stack | gap #783 |
| BI-03.1 | Medallion layers bronze, silver, gold with the first pipeline | gap #376 |
| BI-04.1 | Airflow runs as the processing service of the BI stack | gap #783 |
| BI-05.1 | Airflow's processing view in the platform | gap #378 |
| BI-06.1 | What a viewer sees is decided by the data class of the source services | test |
| BI-07.1 | No Superset in the BI stack; the checks refuse it | gap #783 |
| BI-07.2 | Dashboards render natively in the platform | gap #414 |
| BI-08 | Dashboards built by chat on the gold layer | gap #416 |
| BI-10 | Schema-validated dashboard spec | gap #413 |
| BI-11 | LLM providers configured by the admin, OpenAI-compatible | gap #415 |
| BI-12 | Manual builder without LLM | gap #414 |
| BI-13 | Versioned and certified dashboards | gap #413 |
| BI-14 | Sharing per space with the data-class gate | gap #413 |
| BI-15 | LLM sees only allowed data; audit; budgets | gap #416 |
