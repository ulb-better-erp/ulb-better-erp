---
type: Requirement
title: "CHT-04 Bezug zum offenen Artefakt"
description: "Requirement CHT-04 (chat) of the requirements file of 2026-12-08, word for word, with its acceptance criteria."
tags: [requirements, cht, chat]
generated: { by: claude-code/opus-5.5, at: 2026-12-17T00:00:00Z }
x-ulb-issue: 470
x-ulb-origin: source-2026-12-08
x-ulb-system: chat
x-ulb-aspects: 3cebffda646bb4e7
sources:
  - id: source
    resource: /requirements/source-2026-12-08.md
    title: Requirements file of 2026-12-08 (verbatim, German)
---

# CHT-04 Bezug zum offenen Artefakt

The owner's text, word for word from the [source](/requirements/source-2026-12-08.md).
Its "Status" line is the state of the owner's decision, not the state of
the work: that is only the `status:` label of issue #470.

**Als** Nutzerin **möchte ich**, dass bei einem offenen Work Item oder Ticket der Bezug automatisch im Eingabefeld steht, einstellbar. Ich will schnell zwischen Raum und Threads wechseln und zum angezeigten Artefakt einen neuen Chat starten können.
- Begründung: „wie bauen wir es ein, dass jemand was schreiben kann mit bezug auf dem aktuellen angezeigten artefakt? also dass man nicht lange irgendwas klicken muss?“ (R4B). Automatisch: „ja (einstellbar)“ (R7A).
- Quelle: R4B, R7A, R7B.
- Status: entschieden.

## Criteria

- **CHT-04.1** An artifact's page prefills its reference, and the prefill can be switched off
- **CHT-04.2** Switch between space chat and the artifact's thread
- **CHT-04.3** Start a chat on the shown artifact from the space chat
