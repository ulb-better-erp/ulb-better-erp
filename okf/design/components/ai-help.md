---
type: Design
title: AiHelp
description: One line on an artefact's page naming the AI models that may help with it, or why none may (CLS-03.9).
tags: [ui, components, references, classes, ai]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-22T14:00:00Z }
---

# `AiHelp` (`resources/js/references/AiHelp.tsx`)

One line of text under the class of a requirement, a ticket or a wiki
page: which AI models may get this artefact as context (CLS-03.9). The
server sends the list; the client never derives it from the class.

| State | Text | Check |
|---|---|---|
| models cleared for the class | "KI darf hier helfen: claude, …" | `AiHelp.test.tsx` |
| models, none cleared that high | "keine KI freigegeben: REQ-12 ist V2, die höchste Freigabe eines Modells ist V1" | `AiHelp.test.tsx` |
| no model at all | "keine KI freigegeben: REQ-12 ist V2, kein Modell angebunden" | `AiHelp.test.tsx` |

A model behind the MCP door counts with the lower of its own clearance and
the door's. Plain text, no colour: the class badge already carries the
warning look. `data-ai-help` is `true` while a model may help.
