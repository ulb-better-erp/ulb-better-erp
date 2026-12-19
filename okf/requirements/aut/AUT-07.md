---
type: Requirement
title: "AUT-07 Isolierte Ausführung, Daten nur über Werkzeuge"
description: "Requirement AUT-07 (automation) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, aut, automation]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 520
x-ulb-origin: source-2026-12-08
x-ulb-system: automation
x-ulb-aspects: open
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# AUT-07 Isolierte Ausführung, Daten nur über Werkzeuge

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #520.

**Als** IT-Sicherheit **möchte ich**, dass Abläufe in Containern bzw. Workern oder Runnern (FaaS) laufen, nichts kaputt machen und nichts auf dem Server auslesen können. Daten werden nur über Werkzeugaufrufe gelesen oder geschrieben, auch Internetzugriff ist ein Werkzeugaufruf. Gemeint ist ein festes Gerüst (Harness), kein echter Agent.
- Begründung: „nur das, was freigegeben wird durch den ablauf kann ausgelesen werden, daten werden immer per tool abgerufen oder geschrieben. auch internet access sind tool calls. also ein richtiges harness für sowas, aber kein echtes agentic“.
- Quelle: R14b.
- Status: entschieden.

## Criteria

Not split into criteria yet; that happens when the requirement is built.
