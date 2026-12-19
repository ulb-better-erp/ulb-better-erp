---
type: Requirement
title: "GRD-09 GitLab bleibt Datenspeicher auch ohne Code"
description: "Requirement GRD-09 (core) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, grd, core]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 443
x-ulb-origin: source-2026-12-08
x-ulb-system: core
x-ulb-aspects: 62e882d5fc540c51
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# GRD-09 GitLab bleibt Datenspeicher auch ohne Code

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #443.

**Als** Service-Team **möchte ich**, dass Work Items ohne Bezug zu Quellcode ebenfalls in GitLab gespeichert werden.
- Begründung: „wenn sie als service team aggieren, muss es nicht unbedingt immer das work item mit source code verknüpft werden, aber gitlab weiterhin als datenspeicher verwendet werden“.
- Quelle: R14a.
- Status: entschieden.

## Criteria

- **GRD-09.1** A work item without code still lives as an issue in a GitLab project of its team
