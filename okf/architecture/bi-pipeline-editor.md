---
type: Architecture
title: Node editor for BI pipelines
description: Design of the pipeline editor (#422) - one draft shown as canvas, list and code, the command that checks a draft without saving, saving on a base version, where the editor is reached, and abuse potential.
tags: [architecture, bi, pipelines, node-editor, accessibility]
status: draft
generated: { by: claude-code/opus-5.6, at: "2026-12-23T10:30:00Z" }
sources:
  - id: req
    resource: /requirements/bi-pipelines.md
    title: Requirements PIPE-01, PIPE-02, PIPE-04, PIPE-06, PIPE-07, PIPE-12
  - id: format
    resource: bi-pipelines.md
    title: BI pipelines as nodes and as Python code (format, rights, versions, deploy)
  - id: wcag-dragging
    resource: https://www.w3.org/TR/WCAG22/#dragging-movements
    title: "WCAG 2.2, 2.5.7 Dragging Movements: a drag also works with a single pointer without dragging"
---

# Scope

How a developer builds a pipeline inside the platform (PIPE-01, PIPE-02,
PIPE-12).[^req] The format, the rights, the versions and the deploy are
those of [BI pipelines](bi-pipelines.md);[^format] this page only adds
the editor and what it needs from the server. Every decision was taken by
Claude under the owner's delegation; the owner can revise it.

# One draft, three views

* **[V]** The editor holds one draft in the browser: either the spec
  (`ulb-pipeline/1` as JSON) or, in the code view, the text of the file.
  Canvas and list edit the spec with the same functions
  (`resources/js/bi/pipeline.ts`); there is no second model for the
  canvas and no stored coordinate.
* **[V]** Only the server reads and writes the format. Changing between
  the spec views and the code view sends the draft to
  `bi_platform.pipelines.draft` and shows what comes back. A draft with
  problems keeps the view that is open and lists each problem with its
  line (code) or its node (canvas, list), so nothing is lost or silently
  repaired (PIPE-07).
* **[V]** **Canvas:** our own SVG with the three columns bronze, silver
  and gold in file order and one curve per edge. Dragging from a node's
  port to another node connects them; dragging a node up or down moves it
  in its column; pressing a node opens its fields below the canvas.
  Connecting and moving need no drag: the fields and the list do the
  same (WCAG 2.5.7).[^wcag-dragging]
* **[V]** **List:** the nodes by layer, each with move up, move down,
  delete and the same fields as below the canvas: name, description,
  inputs, and the API path and services of a source, the query of an SQL
  node or the code of a Python node. Every action of the canvas is here
  (PIPE-12).
* **[V]** **Code:** the file as text.
* **[V]** A phone starts in the list and has no canvas button: three
  columns do not fit.
* **[V]** Renaming a node renames it in the inputs of its readers and in
  the `{name}` of their queries. Deleting a node removes it from the
  inputs of its readers; their queries stay as written, and the check
  names what is left, because only the author knows the right query.
* **[V]** A new SQL node reads the node that is open, if there is one, and
  starts with `SELECT *` from it, so the draft stays valid while it grows.
* **[V]** An input that names no node of the file comes from another
  deployed pipeline. The editor shows it and lets the author type one;
  whether it exists is decided at the deploy, as before.

# Commands

* **[V]** `bi_platform.pipelines.draft` (`POST /api/bi/pipeline-draft`)
  takes exactly one of `file` and `spec` and answers
  `{ file, spec, problems }` without saving. With problems, `file` and
  `spec` are `null`. It needs `bi_platform.pipelines.author` (and
  `.python` for a Python node) and the clearance for every source
  service, exactly as an import. It never looks up whether the key
  exists, so it tells nobody about a hidden pipeline.
* **[V]** `bi_platform.pipelines.import` takes an optional `base`: the
  version the author started from, `0` for a new pipeline. When the
  latest version is another one, the answer is `409` and nothing is
  saved. Without it two people editing at once would each hide the
  other's change behind a newer version, and a "new" pipeline with a used
  key would become a version of somebody else's. The comparison is part of
  the statement that stores the version. Git, console and IDE imports
  leave `base` out and behave as before.
* **[V]** Saving sends the file, so a pipeline built with nodes is stored
  the same way as one written in an IDE. A Git-linked pipeline is not
  saved here: the button proposes a merge request
  (`bi_platform.pipelines.propose`).

# Pages

* **[V]** `/bi/pipelines/{key}` shows the latest version; a person who
  may see but not author gets the same views without any action that
  changes something. Hidden and missing answer the same `404`.
* **[V]** `/bi/new-pipeline` starts an empty pipeline and needs the author
  key. The path is outside `/bi/pipelines/` because every word there can
  be a key.
* **[V]** The pipelines a person may see are listed on `/bi` below the
  dashboards, with "Neue Pipeline" for authors. No page of its own: a
  person who holds none of the keys sees nothing of it.
* **[V]** The fields of a source offer the catalog services within the
  author's clearance. When the binding of #604 is merged, the API path
  becomes a choice of the declared sources.

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| E1 | The draft check becomes a way around the import's rights: an account without the author key, the Python key or the clearance learns or prepares something it may not save | The same checks as an import, on REST and MCP | Open, #422 |
| E2 | The editor offers services above the author's clearance | The list is filtered by the gate every BI read uses | Open, #422 |
| E3 | The draft check tells whether a key exists | It never looks the key up | Open, #422 |
| E4 | Two authors save at once and one change disappears behind the other, or a new pipeline continues somebody else's | `base` is compared in the storing statement; `409` | Open, #422 |
| E5 | A spec sent as JSON holds what no file can hold (control characters, a layer that does not fit the name, 100000 nodes) | The spec passes the rules of a file and the written file is read back; the size limit counts for both | Open, #422 |
| E6 | Text of a pipeline (title, SQL, description) runs as markup in the editor | React text and form fields only; no HTML is built from it | Open, #422 |
