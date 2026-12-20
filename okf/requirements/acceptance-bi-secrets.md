---
type: Requirements Acceptance
title: Acceptance criteria of the secrets for BI imports
description: PIPE-16 (secrets of warehouse imports) split into testable criteria; its own page so the slices of PIPE-16 do not grow the shared page of the BI pipelines.
tags: [requirements, release, tests, acceptance, bi, pipelines, secrets]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-20T05:30:00Z }
---

# Rows

The rule and the scopes are those of the [main page](/requirements/acceptance.md);
`cargo xtask requirement-tests` reads every page of type
`Requirements Acceptance` as one table. The other PIPE criteria are on
[the BI pipelines page](/requirements/acceptance-bi-pipelines.md); the
requirement is [PIPE-16](/requirements/pipe/PIPE-16.md).

| Criterion | What is checked | Release 1 |
|---|---|---|
| PIPE-16.1 | An author creates, replaces and deletes a named secret in the UI; no answer returns its value (UI page and commands) | gap #767 |
| PIPE-16.2 | Values are encrypted at rest with the application key from a secret file | gap #767 |
| PIPE-16.3 | Files, versions, logs, errors and LLM requests never carry a value (a test scans them for a planted value) | gap #767 |
| PIPE-16.4 | Airflow receives a value only at run time of a deployed version that names it, audited | gap #767 |
| PIPE-16.5 | Only persons cleared for a secret's class see, use or replace it | gap #767 |
