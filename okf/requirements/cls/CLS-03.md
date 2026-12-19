---
type: Requirement
title: "CLS-03 KI-Freigabe nach Kontextklasse und Modell"
description: "Requirement CLS-03 (ai-agent), conversation 2026-12-17: an AI may use a context only if its highest class is within the model's clearance and the person may read all of it."
tags: [requirements, cls, ai, confidentiality, mcp, llm]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 708
x-ulb-origin: conversation
x-ulb-system: ai-agent
x-ulb-aspects: open
sources:
  - id: owner-sm
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 12:13 UTC
    title: "was ist für service management noch wichtig? ..."
  - id: owner-go
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 12:16 UTC
    title: "ja pack sie mit ein. schaue nach lücken, widersprüchen etc. ..."
  - id: concept
    resource: https://claude.ai/artifact/49tPZEMBYZG835V3gAa9F9
    title: "Konzept Docs as Code und Service-Lebenszyklus (Claude Doc, 2026-12-17)"
---

# CLS-03 KI-Freigabe nach Kontextklasse und Modell

The owner's words in the concept conversation of 2026-12-17 ([concept]):

> wichtig hierbei ist, dass code vertraulichkeitsklasse v1 haben kann, aber die daten die man bei den anforderungen erwähnt v3. dieses außeinanderdröseln ist wichtig, ob mir ein ki agent helfen darf oder nciht. bei v1 im code ja in gitlab repo, aber eben in erp nicht etc.

The owner then asked (14:46 UTC) to build the concept carefully into the
platform, changing existing requirements where needed, with Jira- and
Confluence-like functions, good requirements management and issues.

**Story:** **Als** Technikerin oder Techniker **möchte ich** wissen, wo mir eine KI helfen darf: im Repo bei V1-Code ja, bei einer V3-Anforderung im ERP nicht, **damit** KI-Hilfe sicher und ohne Rätselraten nutzbar ist.

## Criteria

- **CLS-03.1** Each LLM provider connection (`llm-<name>`, #369) has a clearance class; a context may go to a model only if the highest class of all its artefacts (CLS-01, CLS-02) is at most that clearance
- **CLS-03.2** Every MCP client registers with its model; its token carries the model's clearance; the effective right is the minimum of the person's rights and the clearance; an artefact above it answers with title and "nicht freigegeben für dieses Modell" only
- **CLS-03.3** In the ERP an AI action on an artefact above every configured clearance is disabled with the reason (artefact, class, model)
- **CLS-03.4** Every AI output carries the highest class of its inputs and may only be written where that class is allowed (repository docs class, chat space class)
- **CLS-03.5** A page "Welche KI darf was" shows the matrix of models and clearances and is part of the class report (DOC-05)
- **CLS-03.6** Every refused or allowed AI call is logged with classes and model

## Decisions

* **[V]** Generalises BI-16 (no privilege escalation by the LLM) and the class barrier of DOC-02.4 to every AI use of the platform.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
