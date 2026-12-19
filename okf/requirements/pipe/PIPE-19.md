---
type: Requirement
title: "PIPE-19 „Geht nicht“ und „Ist super“: Pfad wird verbessert bis er passt"
description: "Requirement PIPE-19 (bi-platform) from a conversation of 2026-12-18: 'geht nicht' yields the next candidate path ranked by fit on samples; 'ist super' accepts it; goal is a path that fits every sample."
tags: [requirements, pipe, bi, mapping, wizard, silver]
generated: { by: claude-code/opus-5.5, at: 2026-12-18T10:20:00Z }
x-ulb-issue: 770
x-ulb-origin: conversation
x-ulb-system: bi-platform
x-ulb-aspects: open
sources:
  - id: owner
    resource: project chat, 2026-12-18 10:02 UTC
    title: "wichtig ist, dass man leicht rohdaten importiert bekommt via airflow mit sicheren secrets manaagement ..."
  - id: owner-focus
    resource: project chat, 2026-12-18 09:36 UTC
    title: "setze einen fokus auf die BI plattform funktionalität und den chat ... auf jedenfall im release 1"
  - id: concept
    resource: project thread "Build visual and code Airflow pipeline editor", 2026-12-18 10:15 UTC
    title: "Konzept: Wizards Import, Verarbeitung, Analyse; Secrets; Klick-Mapping"
---

# PIPE-19 „Geht nicht“ und „Ist super“: Pfad wird verbessert bis er passt

The owner's words ([owner]):

> wichtig ist, dass man leicht rohdaten importiert bekommt via airflow mit sicheren secrets manaagement! alles via UI für entwickler. dann wird das aufbereitet via ui, am besten mit einem UI wo man xml, yaml, json und unstrukturierte daten auf ein vordefiniertes tabellen struktur von ducklake gemappt wird. am besten so schön clicky bunty. rechts steht die struktur, in die man mappen muss (das muss vorher gemacht werden, wie die daten in ducklake silver layer abgelegt werden sollen) und dan klickt der user auf das feld rechts und kann dann links auf den wert klicken und das system selbst sucht den xpath oder jq path und versucht dann anhand einiger datensätze das aufzuzeigen, ob das richtig funktioniert. wenn nicht, gibts einen knopf "geht nicht" und "ist super" und bei geht nicht, sucht es eine alternative pfad, damit es irgendwann korrekt ist für alle datensätze. und so klickt man sich dann eben für jedes feld durch. somit braucht kein entwickler wirklch programmatisch aktiv werden. und alles ist mit einem wizard verbunden. "neuer import" oder "neue verarbeitung" für silver layer "neue analyse" für gold layer und semantic layer muss da auch irgendwie drauf passen mit der beschreibung, was was bedeutet. wie machen wir das?

## Criteria

- **PIPE-19.1** "Geht nicht" discards the proposal and shows the next
  candidate; candidates are ranked by how many samples they fit, then by
  how general they are
- **PIPE-19.2** On a record where the value is wrong or missing, the
  developer can click the right value; that record becomes a
  counterexample every later candidate must satisfy
- **PIPE-19.3** "Ist super" accepts the path; a path that does not fit
  every sample needs a confirmation that names the records it misses
- **PIPE-19.4** When no candidate fits, the page says so and offers to edit
  the path by hand
- **PIPE-19.5** The same click sequence on the same samples always yields
  the same candidates (test with fixtures)

## Decisions

* **[V]** Candidate generator: absolute path, path by element or key
  names only, anchored by an attribute or a sibling label, by position;
  for text: left and right anchor words, then a type pattern.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-18 09:36 UTC (BI platform and chat are the focus of
release 1), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the owner's standing
delegation and can be revised ([concept]).
