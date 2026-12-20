---
type: Requirements Acceptance
title: Acceptance criteria of the BI pipelines
description: The PIPE requirements split into testable criteria with their release scope; kept apart from the main acceptance page so feature lanes do not edit one shared list.
tags: [requirements, release, tests, acceptance, bi, pipelines]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-16T19:00:00Z }
---

# Rows

The rule and the scopes are those of the [main page](/requirements/acceptance.md);
`cargo xtask requirement-tests` reads every page of type
`Requirements Acceptance` as one table. A feature area keeps its rows on
its own page like this one, because the main page had become a list most
pull requests edited (shared-files check, okf/architecture/patterns.md).
The requirements are on [BI pipelines](/requirements/bi-pipelines.md).

| Criterion | What is checked | Release 1 |
|---|---|---|
| PIPE-01 | Developers build Airflow pipelines inside the platform (node editor page) | gap #422 |
| PIPE-02.1 | A pipeline's nodes and edges are the functions and parameters of one Python file | gap #783 |
| PIPE-02.2 | Nodes are built visually in the platform | gap #422 |
| PIPE-03.1 | A file written in an IDE is read as it was written, or refused with line and reason | gap #783 |
| PIPE-03.2 | A file is imported into the platform on every door | test |
| PIPE-03.3 | A file is imported, versioned and exported on REST and MCP alike | test |
| PIPE-04.1 | Code and nodes are two views of one file: write then read gives the pipeline back | gap #783 |
| PIPE-05.1 | Airflow runs every deployed pipeline through one DAG factory | gap #376 |
| PIPE-06.1 | The warehouse has the layers bronze, silver and gold; each data class reads gold only through its own reader | gap #376 |
| PIPE-06.2 | A pipeline written as code fills a layer | test |
| PIPE-06.3 | A pipeline built with nodes fills a layer | gap #422 |
| PIPE-07.1 | The platform writes one canonical form a formatter leaves unchanged | gap #783 |
| PIPE-08.1 | Reading a file runs nothing | gap #783 |
| PIPE-09.1 | A gold table lands in the schema of its computed class | gap #783 |
| PIPE-09.2 | Authoring needs its right and the clearance of every source | test |
| PIPE-09.3 | A pipeline is shown only to who may see every source of every version; hidden answers like missing | test |
| PIPE-10.1 | Every save is a new version with history, diff and restore | test |
| PIPE-10.2 | A version reaches Airflow only after a second person deploys it | test |
| PIPE-10.3 | A saved version is never changed or deleted | test |
| PIPE-11 | Python nodes run isolated | gap #423 |
| PIPE-12 | The editor works by keyboard and screen reader | gap #422 |
| PIPE-13 | Pipelines in a GitLab repository | gap #424 |
| PIPE-14.1 | The local runner fills the demo gold table from fixtures on plain PostgreSQL | test |
| PIPE-15 | Neuer Import: Rohdaten per Wizard nach Bronze (whole requirement, split into criteria when its slice is built) | gap #766 |
| PIPE-16.1 | An author creates, replaces and deletes a named secret in the UI; no answer returns its value (UI page and commands) | gap #767 |
| PIPE-16.2 | Values are encrypted at rest with the application key from a secret file | gap #767 |
| PIPE-16.3 | Files, versions, logs, errors and LLM requests never carry a value (a test scans them for a planted value) | gap #767 |
| PIPE-16.4 | Airflow receives a value only at run time of a deployed version that names it, audited | gap #767 |
| PIPE-16.5 | Only persons cleared for a secret's class see, use or replace it | gap #767 |
| PIPE-17 | Zielstrukturen für Silver vorab im UI festlegen (whole requirement, split into criteria when its slice is built) | gap #768 |
| PIPE-18 | Klick-Mapping: Wert anklicken, Pfad wird gefunden (whole requirement, split into criteria when its slice is built) | gap #769 |
| PIPE-19 | „Geht nicht“ und „Ist super“: Pfad wird verbessert bis er passt (whole requirement, split into criteria when its slice is built) | gap #770 |
| PIPE-20 | Wizards Neue Verarbeitung und Neue Analyse mit Semantic Layer (whole requirement, split into criteria when its slice is built) | gap #771 |
