---
type: Requirements Acceptance
title: Acceptance criteria of the BI platform
description: The BI requirements from BI-07.2 on split into testable criteria with their release scope; kept apart from the main acceptance page so feature lanes do not edit one shared list.
tags: [requirements, release, tests, acceptance, bi]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-18T23:15:00Z }
---

# Rows

The rule and the scopes are those of the [main page](/requirements/acceptance.md);
`cargo xtask requirement-tests` reads every page of type
`Requirements Acceptance` as one table. The native BI platform keeps its
rows here, because the main page had become a list most pull requests
edited (shared-files check, okf/architecture/patterns.md). The
requirements are on [BI platform](/requirements/bi-platform.md).

| Criterion | What is checked | Release 1 |
|---|---|---|
| BI-09.1 | Models of the semantic layer are shown only with their visible dataset, never with table, column or SQL | test |
| BI-09.2 | Builder and chat work only on the semantic layer | gap #414 |
