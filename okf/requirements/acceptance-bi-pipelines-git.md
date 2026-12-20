---
type: Requirements Acceptance
title: Acceptance criteria of pipelines in a GitLab repository
description: PIPE-13 split into testable criteria (Git sync, #424); a page of its own so the BI pipeline lanes do not grow one shared list.
tags: [requirements, release, tests, acceptance, bi, pipelines, gitlab]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-20T03:30:00Z }
---

# Rows

The rule and the scopes are those of the [main page](/requirements/acceptance.md);
`cargo xtask requirement-tests` reads every page of type
`Requirements Acceptance` as one table. The other PIPE rows are on
[BI pipelines acceptance](/requirements/acceptance-bi-pipelines.md), the
requirements on [BI pipelines](/requirements/bi-pipelines.md).

| Criterion | What is checked | Release 1 |
|---|---|---|
| PIPE-13.1 | A push to the default branch imports the changed pipeline files as the pusher's versions | test |
| PIPE-13.2 | Saving a Git-linked pipeline opens a merge request instead of a version | test |
| PIPE-13.3 | A file pushed in non-canonical form is imported in canonical form | test |
| PIPE-13.4 | A push by an account without the author key, the clearance or a linked account imports nothing and notifies | test |
