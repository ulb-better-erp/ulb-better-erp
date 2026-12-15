---
type: log-entry
date: 2026-12-15T17:00
kind: Feature
issues: [107]
---

Bundle `metrics-reports`, first part of #107 (KPI-01, KPI-02): the four
DORA keys per service from GitLab's production deployments, the merge
requests they shipped and the incidents, in plain words, on
`/service-metrics` and `metrics_reports.index`/`show`. A service is a
catalog System with an owning team; only projects of linked teams are
read. Visible to holders of `metrics_reports.view` on the owning team who
are cleared for the service's data class. Grafana (KPI-03) and the
release of reports (#108) follow. See
[metrics and reports](/architecture/metrics-reports.md).
