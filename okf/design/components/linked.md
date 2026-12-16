---
type: Design
title: Linked
description: List of entries linked to an artifact (badges), with the way to edit the links; on work items and tickets (WI-06).
tags: [ui, components, references, work-items, tickets]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-13T06:00:00Z }
---

# `Linked` (`resources/js/references/Linked.tsx`)

The entries linked to one artifact through the references links (#11), as
badges with their titles, followed by the link "Verknüpfungen mit Tickets
und anderen Einträgen bearbeiten" to the artifact's references page
(`/references/{id}`), where links are added and removed. Used in the links
panel of a work item's full page and on a ticket for its team, so a work
item made from a ticket and the ticket show each other (WI-06). The server
sends only entries the reader sees.

| State | Look | Check |
|---|---|---|
| no links | only the edit link (24 px target, `inline-flex py-1`) | E2E work items, design walk |
| links | `<ul>` named "Verknüpfte Einträge", one badge and title per entry | `work_item_measures.rs`, E2E work items |
