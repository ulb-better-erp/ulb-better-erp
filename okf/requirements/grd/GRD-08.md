---
type: Requirement
title: "GRD-08 Teams können nur in GitLab arbeiten"
description: "Requirement GRD-08 (core) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, grd, core]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 442
x-ulb-origin: source-2026-12-08
x-ulb-system: core
x-ulb-aspects: a5cecc5c5a852c85
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# GRD-08 Teams können nur in GitLab arbeiten

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #442.

**Als** Entwicklungsteam **möchte ich** ausschließlich in GitLab arbeiten können und meine Entwicklungen dort mit Work Items verknüpfen. Die Plattform brauche ich nur in der Zusammenarbeit mit Stakeholdern.
- Begründung: „im grunde sollen die teams die plattform nicht unbedingt nutzen müssen, nur in zusammenarbeit mit stakeholdern“.
- Quelle: R14a.
- Status: entschieden. Einschätzung Claude: Verbundene Zellen, Rang und WIP-Grenzen sieht dann nur, wer die Plattform nutzt.

## Criteria

- **GRD-08.1** A team that works only in GitLab sees its issue changes in the platform
- **GRD-08.2** A merge request that names a work item in GitLab is linked to it
