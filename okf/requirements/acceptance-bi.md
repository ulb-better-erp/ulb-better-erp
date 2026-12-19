---
type: Requirements Acceptance
title: Acceptance criteria of the BI platform
description: The BI requirements from BI-07.2 on split into testable criteria with their release scope; kept apart from the main acceptance page so feature lanes do not edit one shared list.
tags: [requirements, release, tests, acceptance, bi]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-19T11:30:00Z }
---

# Rows

The rule and the scopes are those of the [main page](/requirements/acceptance.md);
`cargo xtask requirement-tests` reads every page of type
`Requirements Acceptance` as one table. The native BI platform keeps its
rows here, because the main page had become a list most pull requests
edited (shared-files check, okf/architecture/patterns.md). The
requirements are on [BI platform](/requirements/bi-platform.md); BI-01 to
BI-07.1 stay on the main page.

| Criterion | What is checked | Release 1 |
|---|---|---|
| BI-07.2 | Dashboards render natively in the platform; each tile from its query through the same gate as the commands | gap #414 |
| BI-08.1 | Dashboards built by text chat on the gold layer: the model proposes a spec the validator accepts; saving is the person's click | gap #416 |
| BI-09.1 | Models of the semantic layer are shown only with their visible dataset, never with table, column or SQL | test |
| BI-09.2 | Builder and chat work only on the semantic layer | gap #414 |
| BI-10.1 | A dashboard spec is checked against its schema and rules; every refusal names path and fix | gap #413 |
| BI-11.1 | The admin configures several OpenAI-compatible providers; each answers through its endpoint with its key file | gap #415 |
| BI-12.1 | Manual builder without LLM: it writes the same spec, checked by the same validator | gap #414 |
| BI-13.1 | Every save appends a version that is never changed; history, diff and restore as a new version | gap #413 |
| BI-13.2 | Certified dashboards are reviewed files in the repository: every file validates, a certified dashboard refuses save, a copy is editable | gap #417 |
| BI-14.1 | A dashboard and each version are shown only with its space and every model any version names; else 404 | gap #413 |
| BI-15.1 | A provider starts cleared for V1 and a call over budget is refused before it is sent | gap #415 |
| BI-15.2 | The LLM sees only datasets the person may see, rows only up to the provider's class; every turn audited | gap #416 |
| BI-16.1 | Every chat tool call answers as the same command on REST and MCP for the person | gap #416 |
