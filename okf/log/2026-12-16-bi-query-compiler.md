---
type: log-entry
date: 2026-12-16T19:30
kind: Feature
issues: [412, 373]
---

Query compiler of bi-platform: command `bi_platform.query` (POST
/api/bi/query, REST and MCP) takes measures, dimensions, time grain and
range, and `in`/`not_in` filters of one semantic model. The crate checks
the input (422 names path and rule) and compiles SQL whose only
identifiers come from the model and whose values are bound parameters;
it returns the rows as one JSON value. The statement runs on the
warehouse with the read role of the model's schema (`bi_read_v1` for
`gold_v1`, `bi_read_v2` for `gold_v2`), URL from a secret file
(`ULB_BI_READ_V1_URL_FILE`, `ULB_BI_READ_V2_URL_FILE`), in its own
transaction with a 20 s statement timeout (504); without a configured role
503. The model passes the dataset gate first, so a hidden model answers
404 before any rule. Every non-write command of the bundle must now be
listed as gated, whatever its HTTP method
([BI platform](/architecture/bi-platform.md)).
