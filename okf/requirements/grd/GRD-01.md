---
type: Requirement
title: "GRD-01 GitLab als Datenplattform"
description: "Requirement GRD-01 (core) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, grd, core]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 435
x-ulb-origin: source-2026-12-08
x-ulb-system: core
x-ulb-aspects: 516cada54756ef78
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# GRD-01 GitLab als Datenplattform

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #435.

**Als** Abteilungsleitung **möchte ich**, dass die Plattform GitLab als Datenplattform nutzt und so viele Informationen wie möglich dort ablegt, **damit** wir Daten nicht doppelt pflegen müssen.
- Begründung: „um so nicht doppelt Daten warten zu müssen“; „Am besten hat das System so viele Infos wie möglich in GitLab“.
- Quelle: Chat (Einstieg, Recherche-Auftrag).
- Status: entschieden.

## Criteria

- **GRD-01.1** A work item made in the platform is stored as an issue in GitLab, not twice
- **GRD-01.2** A wiki page written in the platform is stored in the team's GitLab wiki
- **GRD-01.3** Service descriptions are read from catalog-info.yaml files in GitLab
