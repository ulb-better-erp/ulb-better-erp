---
type: Requirement
title: "CLS-02 Vertraulichkeitsklasse je Artefakt im ERP"
description: "Requirement CLS-02 (core), conversation 2026-12-17: requirements, tickets, wiki pages and articles carry their own class, default from the service, only raised."
tags: [requirements, cls, confidentiality, artefacts]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T13:00:00Z }
x-ulb-issue: 707
x-ulb-origin: conversation
x-ulb-system: core
x-ulb-aspects: 21b8d88aeb8cdf5d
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

# CLS-02 Vertraulichkeitsklasse je Artefakt im ERP

The owner's words in the concept conversation of 2026-12-17 ([concept]):

> wichtig hierbei ist, dass code vertraulichkeitsklasse v1 haben kann, aber die daten die man bei den anforderungen erwähnt v3. dieses außeinanderdröseln ist wichtig, ob mir ein ki agent helfen darf oder nciht. bei v1 im code ja in gitlab repo, aber eben in erp nicht etc.

The owner then asked (14:46 UTC) to build the concept carefully into the
platform, changing existing requirements where needed, with Jira- and
Confluence-like functions, good requirements management and issues.

**Story:** **Als** Product Owner **möchte ich**, dass jedes Artefakt im ERP (Anforderung, Ticket, Wiki-Seite, Wissensartikel) seine eigene Klasse hat, **damit** eine Anforderung, die V3-Daten nur beschreibt, nicht automatisch V3 ist, eine mit echten V3-Daten aber schon.

## Criteria

The owner's five points, one criterion per aspect (split 2026-12-20).

- **CLS-02.1** A requirement carries a class V1, V2 or V3; a new one takes the docs class of the service it names, or V2 without a service
- **CLS-02.2** A ticket carries a class V1, V2 or V3; a new one takes the docs class of the service it names, or V2 without a service
- **CLS-02.3** A wiki page carries a class V1 or V2 (it lives in GitLab, which is cleared up to V2); a new one takes the docs class of the service it names, or V2 without a service; V3 is refused
- **CLS-02.4** A knowledge article carries a class V1, V2 or V3; a new one takes the docs class of the service it names, or V2 without a service
- **CLS-02.5** A chat space carries the class of its space; a new space without one is V2
- **CLS-02.6** A person who may edit an artefact raises its class at once, without approval
- **CLS-02.7** Lowering an artefact's class below its default takes effect only after a second person with the key approves it, and the request names a reason
- **CLS-02.8** Saving an artefact whose text holds a personal data pattern (a name from the directory, a matriculation number, a mail address, a birth date, an IBAN) proposes V3; the class changes only when a person accepts
- **CLS-02.9** A person whose clearance does not reach an artefact's class gets the answer of a missing artefact (404) on its page, over REST and over MCP
- **CLS-02.10** Search and the command palette leave out artefacts above the reader's clearance
- **CLS-02.11** The MCP door leaves out every artefact above the class it is cleared for, even for a person cleared higher: one answers like a missing artefact (404), lists leave it out
- **CLS-02.12** An export leaves out artefacts above the reader's clearance
- **CLS-02.13** Every artefact page shows the artefact's class as a badge
- **CLS-02.14** Every artefact list shows each row's class as a badge

## Decisions

* **[E]** Owner 2026-12-17 12:57 UTC: code may be V1 while data mentioned in requirements is V3; separating this decides whether an AI agent may help.
* **[V]** 2026-12-20: an artefact names its service by a catalog reference (`component:default/opac`); none named means V2. The default is set when the artefact is created; a later change of the service's docs class does not move existing artefacts, a lower default is only the bound below which four eyes apply.
* **[V]** 2026-12-20: the clearance check is the data access rule of #366 (`may_view` with the class and the owning team of the artefact's space), the same as BI and metrics; the space's team stays the owner. A hidden artefact answers 404 like a missing one, as the V4 flag does.
* **[V]** 2026-12-20: chat messages have no class of their own; the space is the chat's artefact, its existing `spaces.class` is its class (CLS-02.5).
* **[V]** 2026-12-20: knowledge articles do not exist yet; CLS-02.4 is built with the knowledge base (KNW-01, #687). No export of artefacts exists yet; CLS-02.12 is built with the first one, the reports of DOC-05 (#676).
* **[V]** 2026-12-20: the personal data check (CLS-02.8) is deterministic pattern matching on save (no AI): it only proposes; a person decides. Lowering (CLS-02.7) uses the same request table pattern as CLS-01.7, with a reason column.
* **[V]** 2026-12-20, while building: a wiki page lives in the team's GitLab group wiki, and GitLab is a connection cleared up to V2, so a page holds nothing above V2; V3 knowledge belongs in knowledge articles, which stay in the platform (KNW). A V3 space (its chat and everything in it) needs the V3 clearance on its team, and a new artefact in it defaults to V3 (so a V3 space has no wiki pages). The requester of a ticket and the submitter of a requirement read their own whatever its class. A space raised to V3 makes everything already in it V3; a space with wiki pages is not raised to V3. Mail is cleared up to V2: a V3 artefact (or one in a V3 space) is answered in the platform only, without mail. Nobody stores or sets a class above their own clearance. Behind the MCP door the door's clearance is the ceiling for every artefact and space, whoever asks.
* **[V]** 2026-12-20, while building CLS-02.7: who may edit asks with a reason (at most 1000 characters); a second person who may edit approves the request they read (by its id); one request waits per artefact, decided ones stay as the record. A class set directly, and routing a ticket to another space, replace a waiting request. A V3 space keeps everything V3, so nothing in it is lowered. Only who may edit sees a waiting request, which names no person. Known residual: a request asked at the very moment its ticket is routed can survive the move; it still needs the new team's approval.
* **[V]** 2026-12-20, while building CLS-02.8: the check finds five kinds without any AI. A full name (two words or more) of an account in the directory, as whole words, case, umlaut spelling (`ü` = `ue`) and line breaks ignored, also as "Last, First" and with a genitive `s`. A whole number of 6 to 9 digits (five are a postal code) within 30 characters after "Matrikel", "Matr.", "Mat.-Nr" or "Mat.Nr". A mail address (letters beyond ASCII too; not a git remote `git@host:repo`, not an image name like `logo@2x.png`). A date `d.m.yyyy`, `d/m/yyyy`, `yyyy-mm-dd` or `3. April 1999` within 30 characters after "geb.", "geboren", "Geburtsdatum", "Geburtstag", "date of birth", "DOB" or "born". An IBAN of the SEPA countries and neighbours (42 listed) with or without spaces, non-breaking spaces or hyphens, whose check sum holds. Digits continuing a longer number never count. Known misses: a date without a keyword, names not in the directory, other spellings of a name. It runs on every save of a requirement (title and sections), a wiki page (title and text) and a ticket (subject and text, then each reply, team answer, workflow feedback and internal note, which add to what is proposed, in the same transaction as the entry). It stores the kinds found, never a value, on the artefact's class row and proposes V3 while the class is below V3; a save without findings takes the proposal back. Accepting is setting the class to V3, which ends the proposal. Dismissing names the kinds the person was shown (409 if the proposal names others by then); the class stays and those kinds propose nothing again (a new kind does). Where V3 is not admitted (zone N, a wiki page in GitLab) the notice asks to remove the data instead. A ticket's requester never sees the proposal, since the check also reads the team's internal notes. Pages pulled from GitLab are not checked (they are V2 by their place); the next save in the platform checks them.
* **[V]** Slices: 1 = class, default, gate, search, MCP, badges for requirements, tickets, wiki and chat spaces (.1-.3, .5, .6, .9-.11, .13, .14); 2 = four eyes for lowering (.7); 3 = personal data check (.8).

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-17 18:02 UTC (the concept is the central idea of the
platform), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the
owner's standing delegation and can be revised ([concept]).
