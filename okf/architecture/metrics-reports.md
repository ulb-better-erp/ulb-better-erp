---
type: Architecture
title: Metrics and reports
description: "Bundle metrics-reports (#106; #107, #108; KPI-01..05) - DORA metrics per service from GitLab in plain words, who sees them, reports released by the department head; rights and abuse potential."
tags: [architecture, bundle, metrics, dora, reports, gitlab]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-15T17:00:00Z }
sources:
  - id: issue-107
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/107
    title: "metrics-reports: DORA and service metrics"
  - id: issue-108
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/108
    title: "metrics-reports: Reports with release by the department head"
  - id: gitlab-dora
    resource: https://docs.gitlab.com/user/analytics/dora_metrics/
    title: GitLab, DORA metrics (definitions of the four keys)
  - id: gitlab-deployments
    resource: https://docs.gitlab.com/api/deployments
    title: GitLab REST API, deployments (finished_after needs order_by=finished_at or status=success; read 2026-12-15)
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| KPI-01 | DORA and service metrics, easy to read | `ulb_bundle_metrics_reports::dora` (the four keys, `Cadence`, `Span`), page `/service-metrics`, `metrics_reports.show` |
| KPI-02 | Metrics first only for the department head | key `metrics_reports.view` on the owning team; `metrics_reports::visible` |
| KPI-03 | Grafana's analyses through its API | `ulb_bundle_metrics_reports::grafana`, job `metrics_reports.grafana`, tiles "Service" on `/service-metrics` |
| KPI-04, KPI-05 | Report rhythm, release only by the department head | `/service-metrics/reports`, `metrics_reports.reports.*`, `ulb_bundle_metrics_reports::reports` |

# Design [V]

Proposed by Claude under the owner's delegation; overridable.

* **Service:** a System of the [software catalog](/architecture/software-catalog.md)
  with an owning team in its catalog metadata (CAT-04). A System without
  one is no service: nobody would be responsible or see it. Its GitLab
  projects are the ones the System and its components name with
  Backstage's annotation `gitlab.com/project-slug`. The bundle therefore
  needs `software-catalog` at run time (`BundleEntry::depends_on`) besides
  `gitlab-sync` and `approvals`; the build order of
  [bundles](/architecture/bundles.md) is unchanged, the catalog's store is
  merged already.
* **Only projects of linked teams:** a path is read only if it is a project
  of a team linked to GitLab ([gitlab-sync](/architecture/gitlab-sync.md));
  a catalog file that names another department's project gets nothing
  read, and the page lists the path as not read.
* **The four keys as GitLab defines them** ([gitlab-dora]), so the numbers
  match what a team sees in GitLab: successful deployments to production
  (tier `production`, or the name without a tier) in the last 90 days;
  lead time = median from merge to that deployment over the merge
  requests it shipped; change failure rate = incidents opened per
  deployment (at most 100 %); time to restore = median time an incident
  was open, over incidents closed in the window. A key without data is
  `null`, never 0.
* **Plain words (KPI-01):** a frequency is a cadence (daily, about n per
  week, per month, rarely), a duration minutes, hours or days with one
  decimal; each value says the count it rests on. The words are decided
  in the crate, the page only translates them.
* **Reading:** hourly job `metrics_reports.read` (connection `gitlab`,
  V2), per project from where the last read ended; the first read goes
  back 400 days (for the yearly report, KPI-04), from midnight UTC. At
  most 200 deployments per project and run; older rows are deleted.
  Stored: deployment times and merge times, incident open and close
  times; no titles, no persons.
* **Who sees (KPI-02, DAC-02):** holders of `metrics_reports.view` on the
  owning team (the role "Leitung" holds every key, so the department head
  sees by default; the team lead too, as the prototype said "Sichtbar für
  Team und Abteilungsleitung"), who are also cleared for the service's
  data class (`ulb_core::zone::data_access::may_view`). Everyone else gets
  `404` alike for a hidden and a missing service; the list leaves hidden
  services out without a count.

* **Reports (KPI-04, KPI-05, #108):** a report covers the services of one
  unit: those owned by a team directly below it (the department of the
  team; a service owned by the root falls to the root's report). Its head
  releases it for a begun half year (`2027-H1`) or year (`2027`), once per
  period; the release freezes the services the head sees with their
  metrics as of that day (DORA over the last 90 days, Grafana's last
  values), as JSON in `metrics_reports`. Who reads goes by the nearest
  grant of `metrics_reports.reports` (the role "Leitung" holds it) on the
  report's unit or above: on the unit itself (the head) every period, on
  the unit directly above (the division) released half years and years,
  further up (the directorate) released years only; before the release the
  division and, for the year, the directorate see "Noch nicht
  freigegeben". Each frozen service keeps its owner and data class, and a
  reader sees it only if cleared for that class (`data_access::may_view`).
  The release needs `metrics_reports.release` granted on the unit itself:
  a grant on a unit above covers the unit for everything else, but not
  for this, so nobody above can force a release (KPI-05: "sonst
  verschwindet das Vertrauen"). The head sees the live metrics at any time
  on `/service-metrics`. The team's statement before a release is #290.

* **Grafana (KPI-03), recommended option of the owner's decision card
  (open):** availability and response time per service through Grafana's
  API, from the Prometheus data source Grafana already reads (Prometheus,
  `check_mk` and Loki stay behind Grafana). The operator sets one query per
  metric with `$service` (`GRAFANA_AVAILABILITY_QUERY`,
  `GRAFANA_RESPONSE_TIME_QUERY`, besides `GRAFANA_URL`,
  `GRAFANA_TOKEN_FILE`, `GRAFANA_DATASOURCE_UID`); the platform puts in the
  System's name only when it is a plain catalog name. Teams write no
  query, so no catalog file reads another department's numbers. Hourly job
  `metrics_reports.grafana` on the connection `grafana` (V2), which, like
  every new kind, starts cleared for V1: nothing is read until it is
  cleared for V2 ([data access](/architecture/data-access.md)). A failed
  read keeps the last values and says why. The System's annotation
  `grafana/overview-dashboard` (Backstage's Grafana plugin) becomes the
  link "In Grafana öffnen" when it is an `https` address.

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| M1 | Someone without the key reads a team's metrics, on either door | Key on the owning team checked in the command; REST and MCP alike | `only_holders_of_the_view_key_on_the_owning_team_see_a_service` |
| M2 | Metrics of a service above the viewer's clearance (V3 data in zone N) | Data class checked with `may_view` on top of the key | `only_holders_of_the_view_key_on_the_owning_team_see_a_service` |
| M3 | Probing which services exist | Hidden and missing answer the same `404`; the list has no count | `only_holders_of_the_view_key_on_the_owning_team_see_a_service`, `the_page_shows_the_first_service_and_refuses_a_hidden_one` |
| M4 | A catalog file makes the platform read another department's project | Only projects of linked teams are read | `a_read_takes_the_production_deliveries_of_the_services_linked_projects` |
| M5 | A hostile GitLab makes a read endless | Lists through gitlab-sync's paging limit; at most 200 deployments per project and run | `more_than_the_limit_waits_for_the_next_run_oldest_first` |
| M6 | Persons leak through the metrics | Only times are stored; commands declare `ShowsNoPersons` | `a_read_takes_the_production_deliveries_of_the_services_linked_projects` |
| M8 | A catalog name breaks out of the operator's query and reads other numbers from Grafana | Only plain names (a-z, 0-9, `-`) go in; teams write no query | `only_a_plain_catalog_name_goes_into_a_query` |
| M9 | Grafana's token leaks or is carried elsewhere | Token only in the header, never in `Debug`; no redirect followed; `https` in production | `settings_are_all_or_none_and_queries_name_the_service_once` |
| M7 | The division sees a team's metrics before the release | Reports only after the head's release; levels above read released reports only, at their rhythm; `404` alike for unknown and unseen reports | `each_level_reads_released_reports_at_its_rhythm`, `each_level_sees_reports_at_its_own_rhythm` |
| M10 | Someone above forces a release, on either door | The release key must be granted on the unit itself; a grant above is refused (`403`) on REST and MCP alike | `only_the_department_head_releases_and_nobody_above_can_force_it`, `only_the_head_of_the_unit_itself_releases` |
| M11 | A released report shows a service of a class the reader is not cleared for | The data class is frozen per service and checked at every read | `each_level_reads_released_reports_at_its_rhythm` |
| M12 | A report is rewritten after the release, or released twice | One per unit and period under the organisation lock (`409`); no command changes or deletes a report | `only_the_department_head_releases_and_nobody_above_can_force_it` |

# Demo data

`demo:seed` gives the demo Systems Katalogsuche (Team 1.1.1) and the viewer
(Team 1.1.2) their owning teams and 90 days of deliveries of the demo
projects 9101 and 9102 (about two deployments a week, and a few incidents,
for the catalogue; about three a month for the viewer). The lead of
Abteilung 1.1 (anna.weber) sees both on `/service-metrics`. Abteilung 1.1
has released the report of the second half of last year: the lead of
Dezernat 1 reads it on `/service-metrics/reports`, the Direktion does not
(no yearly report yet).
