---
type: log-entry
date: 2026-12-23T01:35
kind: Decision and code
issues: [989, 992, 993]
---

A security audit of main in six phases (sign-in and rights, AI, BI,
inputs, operations, chains) filed #989 and #992 to #1010. PR 990 closes
the three it could close alone. Pipeline SQL is no template any more:
Airflow rendered checked text as Jinja, so the factory's operator has no
templated field and `{{`, `{%`, `{#` are refused everywhere
([page](/architecture/bi-pipelines.md), P14). A unit is flagged as
possibly V4 only by who may manage it ([page](/architecture/core.md),
C17). A table that names a role declares where its power is anchored, and
giving the role needs the right there
([page](/architecture/roles.md), R13). Decided without the owner [V]:
read releases only read in tickets and chat (#996), agent control files
run every check (#1005). Reviewed by Fable. #994 follows after PR 985.
