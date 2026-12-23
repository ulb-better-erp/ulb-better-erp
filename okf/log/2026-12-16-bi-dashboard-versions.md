---
type: log-entry
date: 2026-12-16T20:30
kind: Feature
issues: [413, 373]
---

Dashboards of bi-platform: the spec `ulb-dashboard/1` is checked by the
crate (`spec::validate`, every refusal with path and fix, table test over
`fixtures/specs/`) and served as JSON Schema (`bi_platform.spec.schema`).
Dashboards live in a space; `bi_platform.dashboards.edit` on its team
saves. Versions are append-only (trigger plus runtime role without
`UPDATE`/`DELETE`); history, diff by tile id, restore as a new version,
`base` for stale saves (409). A dashboard and every version are shown only
with its space and every model any version names (404 otherwise, B1).
Finding: `v4_flag_audits` had the append-only trigger but the runtime role
still held `UPDATE`/`DELETE`; the runtime-role test now derives
append-only tables from the trigger name, and a migration revokes them
([BI platform](/architecture/bi-platform.md),
[database roles](/ops/database-roles.md)).
