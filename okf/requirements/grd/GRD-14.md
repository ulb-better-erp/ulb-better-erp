---
type: Requirement
title: "GRD-14 MCP-Schnittstelle für KI mit uniGPT"
description: "Requirement GRD-14 (core) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, grd, core]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 448
x-ulb-origin: source-2026-12-08
x-ulb-system: core
x-ulb-aspects: 78b110090d617633
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# GRD-14 MCP-Schnittstelle für KI mit uniGPT

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #448.

**Als** Nutzerin **möchte ich**, dass die Plattform eine MCP-Schnittstelle für KI anbietet und uniGPT der Uni Münster angebunden wird, für MCP und für KI in der Oberfläche.
- Begründung: „Plattform hat MCP für ki“; „für mcp und in tooling ai wird unigpt uni muenster angebunden“.
- Quelle: Chat.
- Status: entschieden. Einschätzung Claude: Ob die uniGPT-API zuverlässig Tool Calling kann, ist ungeprüft.

## Criteria

- **GRD-14.1** Every command is offered over MCP with the same answers as REST
- **GRD-14.2** An AI client drives the web client over MCP and sees the effect
- **GRD-14.3** uniGPT is connected for MCP and AI in the user interface
