---
type: Requirement
title: "PIPE-20 Wizards Neue Verarbeitung und Neue Analyse mit Semantic Layer"
description: "Requirement PIPE-20 (bi-platform) from a conversation of 2026-12-18: wizards 'Neue Verarbeitung' (silver) and 'Neue Analyse' (gold plus semantic layer entries with descriptions) lead from raw data to evaluation."
tags: [requirements, pipe, bi, wizard, silver, gold, semantic-layer]
generated: { by: claude-code/opus-5.5, at: 2026-12-18T10:20:00Z }
x-ulb-issue: 771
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

# PIPE-20 Wizards Neue Verarbeitung und Neue Analyse mit Semantic Layer

The owner's words ([owner]):

> wichtig ist, dass man leicht rohdaten importiert bekommt via airflow mit sicheren secrets manaagement! alles via UI für entwickler. dann wird das aufbereitet via ui, am besten mit einem UI wo man xml, yaml, json und unstrukturierte daten auf ein vordefiniertes tabellen struktur von ducklake gemappt wird. am besten so schön clicky bunty. rechts steht die struktur, in die man mappen muss (das muss vorher gemacht werden, wie die daten in ducklake silver layer abgelegt werden sollen) und dan klickt der user auf das feld rechts und kann dann links auf den wert klicken und das system selbst sucht den xpath oder jq path und versucht dann anhand einiger datensätze das aufzuzeigen, ob das richtig funktioniert. wenn nicht, gibts einen knopf "geht nicht" und "ist super" und bei geht nicht, sucht es eine alternative pfad, damit es irgendwann korrekt ist für alle datensätze. und so klickt man sich dann eben für jedes feld durch. somit braucht kein entwickler wirklch programmatisch aktiv werden. und alles ist mit einem wizard verbunden. "neuer import" oder "neue verarbeitung" für silver layer "neue analyse" für gold layer und semantic layer muss da auch irgendwie drauf passen mit der beschreibung, was was bedeutet. wie machen wir das?

## Criteria

- **PIPE-20.1** A start page offers "Neuer Import", "Neue Verarbeitung"
  and "Neue Analyse"; each wizard shows its steps and can be left and
  resumed as a draft
- **PIPE-20.2** "Neue Verarbeitung" picks a bronze import, a target
  structure (PIPE-17) and leads through the mapping (PIPE-18, PIPE-19)
- **PIPE-20.3** "Neue Analyse" picks silver tables and builds a gold table
  by clicking (group by, measures such as count, sum and average,
  filters) without SQL
- **PIPE-20.4** It also writes the semantic layer entries of the gold
  table: each measure and dimension with a German description of what it
  means, which the chat and Explore use (BI-09, BI-17)
- **PIPE-20.5** Every wizard ends in a normal pipeline version, deployed
  by a second person (PIPE-10)

## Decisions

* **[V]** The semantic layer format stays the BI platform's (`bi/semantic`
  YAML, BI thread); the wizard writes a draft model that goes through the
  same review as a pipeline.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-18 09:36 UTC (BI platform and chat are the focus of
release 1), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the owner's standing
delegation and can be revised ([concept]).
