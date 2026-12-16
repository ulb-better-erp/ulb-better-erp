---
type: log-entry
date: 2026-12-16T17:00
kind: Decision and code
issues: [373, 377, 411, 412, 413, 414, 415, 416, 417]
---

The owner replaced Superset by native dashboards that a person builds by
chat on the gold layer, inspired by Basedash (15:57 UTC), with LLM
providers configured centrally by the admin as OpenAI-compatible
endpoints (15:59 UTC); pg_ducklake and Airflow stay. Design [V] after
looking at Basedash, Metabase, Rill, Lightdash, Cube and VegaChat: the LLM
writes a schema-validated dashboard spec on a semantic layer, never SQL;
a provider is a connection of #369 that gets rows only up to its cleared
class. New requirements BI-07..BI-15, slices #411-#417; #377 now removes
Superset from the stack, and `cargo xtask bi-compose` refuses it from now
on ([BI platform](/architecture/bi-platform.md)).
