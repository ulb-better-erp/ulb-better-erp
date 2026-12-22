---
type: Requirement
title: "CLS-03 KI-Freigabe nach Kontextklasse und Modell"
description: "Requirement CLS-03 (ai-agent), conversation 2026-12-17: an AI may use a context only if its highest class is within the model's clearance and the person may read all of it."
tags: [requirements, cls, ai, confidentiality, mcp, llm]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 708
x-ulb-origin: conversation
x-ulb-system: ai-agent
x-ulb-aspects: d1c065a0a73e1e07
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

The owner's six points, one criterion per aspect (split 2026-12-21; the
old number in brackets).

- **CLS-03.1** (.1) Each LLM provider connection (`llm-<name>`, #369) has a clearance class V1 to V3, V1 until two holders of the key raise it; every model of the provider has that clearance
- **CLS-03.2** (.1) The platform sends a context to a model only if the highest class of all its artefacts, datasets and services is at most the model's clearance; nothing of an artefact above it is sent
- **CLS-03.3** (.1) The platform puts an artefact into an AI context only if the asking person may read it
- **CLS-03.4** (.2) A person registers an MCP client with a name and one model of the admin's list and gets a token, shown once; the person revokes it
- **CLS-03.5** (.2) A call with a client token is answered up to the clearance of the client's model and never above the clearance of the MCP door
- **CLS-03.6** (.2) An MCP call with a bearer token that is no registered client (nor the zone reader token) is refused (401); only a person's own session from the platform's pages calls without one
- **CLS-03.7** (.2) Over MCP an artefact the person may not read answers 404, whatever the model
- **CLS-03.8** (.2) Over MCP an artefact the person may read but the model is not cleared for answers with its reference, title, class and "nicht freigegeben für dieses Modell", nothing else; lists leave it out
- **CLS-03.9** (.3) Every artefact page shows which models may help with it, or "keine KI freigegeben" with artefact, class and the highest configured clearance
- **CLS-03.10** (.3) An AI action on an artefact above every clearance it can use is disabled and names the reason (artefact, class, model); called anyway it answers 403 with the same reason
- **CLS-03.11** (.4) Every AI output carries the highest class of the inputs the model was given
- **CLS-03.12** (.4) An AI output is written to a chat space only if the space's class admits the output's class; else it is refused with the reason
- **CLS-03.13** (.4) An AI output is written to a repository only if the repository's docs class admits the output's class
- **CLS-03.14** (.5) A page "Welche KI darf was" shows every model (provider models and MCP client models) with its clearance as a matrix against the classes
- **CLS-03.15** (.5) The class report (DOC-05) contains that matrix
- **CLS-03.16** (.6) Every allowed AI call is logged with person, door, model, the model's clearance and the highest class of the context
- **CLS-03.17** (.6) Every refused AI call is logged the same way, with the reason
- **CLS-03.18** (.6) Whoever holds the connection clearing key on the root reads the log of AI calls; a person reads their own entries

## Decisions

* **[V]** Generalises BI-16 (no privilege escalation by the LLM) and the class barrier of DOC-02.4 to every AI use of the platform.
* **[V]** 2026-12-21: one gate in the core (`src/outbox/connections/ai_calls.rs`, next to the connection clearances), used by the MCP door, the BI chat and the chat agent, so it works with the ai-agent bundle switched off. A model has no class of its own: it has the clearance of its connection, raised by four eyes as every connection (#369). A model that must be cleared lower is configured as its own provider.
* **[V]** 2026-12-21: MCP client models are connection kinds too (`mcp-<slug>`, a list the connection clearing key keeps), starting at V1 like `llm-<name>`; they run at the client's vendor, not under the platform's provider key. A person registers a client per token (self-service, shown once, revocable); the token acts with the person's rights under the minimum of the model's clearance and the door's (`mcp-client`), which stays the one switch that closes the door. The stated model is the person's statement; the platform binds the token to it, shows it and logs it. Personal tokens of #89 build on the same table.
* **[V]** 2026-12-21, revised 2026-12-22: every AI client calls with a registered client token; a bearer token that is neither a client token nor the zone reader token (#159, technical account, reads only, keeps the door's clearance) is refused (401). A call with the person's session comes from the platform's own pages (the door checks the origin) and keeps the door's clearance: it is the person, not an AI client. Zone V3 issues no client tokens (it admits no external model).
* **[V]** 2026-12-21: the person's right comes first: an artefact they may not read answers 404 (CLS-02.9). Only when they may read it and the model may not does the answer name reference, title and class with "nicht freigegeben für dieses Modell" (403), as the owner's text says; lists, search and the palette keep leaving it out (CLS-02.10/.11).
* **[V]** 2026-12-21: the AI actions in the ERP today are the BI chat and, once built, the chat agent (#760, #825). The BI chat keeps sending column names and a count to a provider not cleared for the rows (BI-15.2): that is the dataset's description, not its rows; the context class logged is the class of what was sent. The agent's part of CLS-03.10 and CLS-03.11 is built and tested with the agent's rows (CHT-09); CLS-03.12 comes with the agent's messages (#825), CLS-03.13 with the docs agent (DOC-02.4, #673), CLS-03.15 with the class report (#676).
* **[V]** 2026-12-21: the log of AI calls is a core append-only table (person, door, client, connection kind, model, clearance, context class, outcome, reason, command, references by id only), one row per MCP tool call and per provider call. The page "Welche KI darf was" is for every signed-in account; it holds configuration, no persons.
* **[V]** Slices: 1 = gate, log, matrix page, BI chat (.1-.3, .11, .14, .16-.18); 2 = MCP clients with a model (.4-.8); 3 = where an AI may help (.9, .10). The AI action on an artefact today is the chat agent answering in its thread, so CLS-03.10 is built with the agent (#760); the MCP door answers such an artefact as CLS-03.8 says.
* **[V]** 2026-12-22: in zone N every answer without a class of its own carries V2 (the door's rule, CLS-02.11), so a client whose model is cleared for V1 only gets no intranet answer: a list is refused as a whole, a single artefact the person reads answers 403 naming it. The 403 names the artefact only when the same read answers without the model's gate and it was the only one held for the model; otherwise it is the bare refusal, and a 404 the person gets anyway stays 404. Every client call the door or the model refuses (403) is logged as refused; a call that finds nothing (404) or invalid input (422) is not an AI call and is not logged. A client token counts at the MCP door only (401 elsewhere) and only for its own person.
* **[V]** 2026-12-22 (final review): the AI call log keeps reference and class of a refused artefact, never its title (the log is append-only and its readers need not see the artefact); a client model taken off the list loses its clearance, so listed again it starts at V1; an AI client never acts with the clearing key (no raise, no vote as second person, no model list changes); the artefact page offers a client model only where its token is answered (zone N: from V2, capped by the door).
* **[V]** 2026-12-22: the chat agent asks the central providers through the same gate and log (door `agent`); its conversation and its tools' answers carry no class of their own, so the context is V2, the highest class zone N holds, and a provider cleared for V1 only gets nothing from the agent.
* **[U]** 2026-12-22: the session way to `/mcp` (cookie, also without an `Origin` header) stays open and runs without the model's gate and without the AI call log, so the model check and the log rest on the client using its own token. Closing it needs the client token to be the only way for an AI through the door (#89).

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
