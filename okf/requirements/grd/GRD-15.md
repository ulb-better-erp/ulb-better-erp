---
type: Requirement
title: "GRD-15 Anmeldung über GitLab-Accounts"
description: "Requirement GRD-15 (core) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, grd, core]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 449
x-ulb-origin: source-2026-12-08
x-ulb-system: core
x-ulb-aspects: 236865de0c92c8de
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# GRD-15 Anmeldung über GitLab-Accounts

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #449.

**Als** Stakeholder **habe ich** einen eigenen GitLab-Account. Die Plattform kann ihn per PAT oder OAuth2 nutzen.
- Begründung: „jeder stakeholder hat einen account in gitlab, also PAT oder oauth2 sind möglich“.
- Quelle: Chat.
- Status: **geändert**. Später entschieden: Stakeholder arbeiten nur über die Plattform und bekommen keine Rechte in GitLab-Gruppen (siehe RCH-03). Einschätzung Claude: Damit schreibt die Plattform Eingaben von Stakeholdern mit einem technischen Konto nach GitLab. Wer etwas geschrieben hat, steht dann nur im Protokoll der Plattform.

---

## Criteria

- **GRD-15.1** A platform user's change goes to GitLab with the platform's account; the history names the person
