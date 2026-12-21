---
type: Requirements Acceptance
title: Acceptance criteria of the AI clearance (CLS-03)
description: Release scope of CLS-03 (AI only up to the model's clearance, log of AI calls); part of the service lifecycle concept, in release 1 by the owner's decision of 2026-12-17.
tags: [requirements, release, acceptance, service-lifecycle, cls, ai]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-22T09:00:00Z }
sources:
  - id: owner
    resource: project thread "Design docs-as-code concept for GitLab projects", 2026-12-17 18:02 UTC
    title: "nicht nach release 1.... das soll die zentrale idee der software sein ... daher muss das im ersten release drin sein was hier als konzept drin ist"
---

# Scope **[E]**

CLS-03 belongs to the concept [docs as code and service
lifecycle](/architecture/service-lifecycle.md), which the owner put into
release 1 ([owner]). Its rows stand on their own page so that its slices
do not all edit [the concept's page](/requirements/acceptance-service-lifecycle.md),
which many pull requests share.

# Rows

| Criterion | What is checked | Release 1 |
|---|---|---|
| CLS-03.1 | Each LLM provider has a clearance, V1 until raised by two | gap #708 |
| CLS-03.2 | A context goes to a model only up to the model's clearance, by its highest class | gap #708 |
| CLS-03.3 | An artefact the person may not read enters no AI context | gap #708 |
| CLS-03.4 | A person registers an MCP client with its model and gets a token | gap #708 |
| CLS-03.5 | A client token carries its model's clearance, never above the door's | gap #708 |
| CLS-03.6 | An MCP bearer token that is no registered client is refused | gap #708 |
| CLS-03.7 | Over MCP an artefact the person may not read answers 404, whatever the model | gap #708 |
| CLS-03.8 | Above the model's clearance: title and "nicht freigegeben für dieses Modell" only | gap #708 |
| CLS-03.9 | The artefact page says which models may help, or why none | gap #708 |
| CLS-03.10 | An AI action above every clearance it can use is disabled with the reason | gap #760 |
| CLS-03.11 | An AI output carries the highest class of its inputs | gap #708 |
| CLS-03.12 | An AI output is not written into a chat space below its class | gap #825 |
| CLS-03.13 | An AI output is not written into a repository below its class | gap #673 |
| CLS-03.14 | The page "Welche KI darf was" shows the matrix of models and classes | gap #708 |
| CLS-03.15 | The matrix is part of the class report | gap #676 |
| CLS-03.16 | Every allowed AI call is logged with classes and model | gap #708 |
| CLS-03.17 | Every refused AI call is logged with classes, model and reason | gap #708 |
| CLS-03.18 | The key holder reads the AI call log, a person their own | gap #708 |
