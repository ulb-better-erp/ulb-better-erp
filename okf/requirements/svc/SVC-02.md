---
type: Requirement
title: "SVC-02 Kerndatensatz Service befüllen und per API bereitstellen"
description: "Requirement SVC-02 (service-catalog) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, svc, service-catalog]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 492
x-ulb-origin: source-2026-12-08
x-ulb-system: service-catalog
x-ulb-aspects: a7a944cb74585ee9
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# SVC-02 Kerndatensatz Service befüllen und per API bereitstellen

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #492.

**Als** Service-Verantwortliche **möchte ich** den Kerndatensatz Service in der Plattform befüllen und per API verfügbar machen.
- Begründung: „der servicekatalog befüllt den kerndatensatz service. das sollten wir auch befüllen und via api verfügbar machen.“
- Quelle: Chat.
- Status: entschieden.

## Criteria

- **SVC-02.1** The core data set 2.4 is a field table; the API uses its labels (contract pinned)
- **SVC-02.2** A new draft needs name and short description; only a manager of a service-owning unit creates and edits
- **SVC-02.3** The API record holds every label, with Service-ID and status from the platform, on REST and MCP
- **SVC-02.4** The form generated from the field table sends every field and clears empty ones
- **SVC-02.5** Integrations read public entries through the API with a token
