---
type: Requirements
title: BI pipelines built as nodes or as Python code, 2026-12-16
description: The owner's request that developers build the Airflow pipelines of the medallion layers inside the platform, both in a visual node editor and as Python written in an IDE and imported, on the same pipeline.
tags: [requirements, bi, airflow, pipelines, node-editor, medallion]
status: draft
generated: { by: claude-code/opus-5.5, at: "2026-12-16T16:45:00Z" }
sources:
  - id: owner
    resource: owner message in the project thread
    title: Message of the owner in the project, 2026-12-16 16:30 UTC (pipelines by nodes and by code)
  - id: delegation
    resource: owner message in the project chat
    title: Owner, 2026-12-16 14:29 UTC - decide on earlier decisions and the recommendation, the owner may revise
---

# Requirements

Source of every **[E]**: the owner's message of 2026-12-16 16:30 UTC,
quoted in German.[^owner] The whole message: "kriegen wir das system so
aufgebaut, dass man leicht via visual programming wie in node eine python
code aufzubauen, damit man airflow proesse innerhalb des ERP systems als
entwckler bauen kann? aber so, dass es auch via ide geschrieben und
importiert werden kann. also das beides funktioniert: code schreiben und
via nodes. und damit wäre dann airflow die plattform das auzuführen, aber
entwickler können die layer mit nodes aber auch code befüllen."

Every **[V]** was derived by Claude and decided under the owner's
delegation;[^delegation] design and reasons in
[BI pipelines](/architecture/bi-pipelines.md). They extend BI-02..BI-06
of [BI platform](bi-platform.md).

| ID | Requirement | Marker | Open part |
|---|---|---|---|
| PIPE-01 | Developers build Airflow processes inside the platform: "damit man airflow prozesse innerhalb des ERP systems als entwickler bauen kann" | [E] | - |
| PIPE-02 | By visual programming with nodes that builds Python code: "via visual programming wie in node eine python code aufzubauen" | [E] | - |
| PIPE-03 | Also written in an IDE and imported: "dass es auch via ide geschrieben und importiert werden kann" | [E] | Import by upload, REST, MCP and console first; Git sync later (PIPE-13) [V] |
| PIPE-04 | Both work on the same pipeline: "also das beides funktioniert: code schreiben und via nodes" | [E] | - |
| PIPE-05 | Airflow executes the pipelines: "airflow die plattform das auszuführen" | [E] | - |
| PIPE-06 | Developers fill the medallion layers with nodes and with code: "entwickler können die layer mit nodes aber auch code befüllen" | [E] | Layers bronze, silver, gold (BI-03) |
| PIPE-07 | Code and nodes are two views of one file: switching never loses anything; the platform writes one canonical form that a formatter leaves unchanged | [V] | - |
| PIPE-08 | The platform never runs uploaded Python; it reads the file statically | [V] | - |
| PIPE-09 | Authoring needs its own right and the clearance for the data class of every source a pipeline reads; a gold table lands in the schema of its computed class (BI-06, DAC-02) | [V] | - |
| PIPE-10 | Every save is a new version (history, diff, restore); a version reaches Airflow only after a second person deploys it | [V] | - |
| PIPE-11 | Python nodes run isolated: rows in, rows out, no warehouse credentials, no network | [V] | - |
| PIPE-12 | The editor works by keyboard and screen reader: every action of the canvas exists in a list view | [V] | - |
| PIPE-13 | A pipeline can live in a GitLab repository: a push imports it, a deploy from the editor opens a merge request | [V] | Later slice |
| PIPE-14 | A developer runs a pipeline file locally against plain Postgres with the same Python package the IDE uses | [V] | Later slice |
