---
type: Requirement
title: "PIPE-17 Zielstrukturen für Silver vorab im UI festlegen"
description: "Requirement PIPE-17 (bi-platform) from a conversation of 2026-12-18: silver target tables are defined in the UI first (fields, types, keys, descriptions), versioned, created in DuckLake on deploy."
tags: [requirements, pipe, bi, silver, schema, ducklake, wizard]
generated: { by: claude-code/opus-5.5, at: 2026-12-18T10:20:00Z }
x-ulb-issue: 768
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

# PIPE-17 Zielstrukturen für Silver vorab im UI festlegen

The owner's words ([owner]):

> wichtig ist, dass man leicht rohdaten importiert bekommt via airflow mit sicheren secrets manaagement! alles via UI für entwickler. dann wird das aufbereitet via ui, am besten mit einem UI wo man xml, yaml, json und unstrukturierte daten auf ein vordefiniertes tabellen struktur von ducklake gemappt wird. am besten so schön clicky bunty. rechts steht die struktur, in die man mappen muss (das muss vorher gemacht werden, wie die daten in ducklake silver layer abgelegt werden sollen) und dan klickt der user auf das feld rechts und kann dann links auf den wert klicken und das system selbst sucht den xpath oder jq path und versucht dann anhand einiger datensätze das aufzuzeigen, ob das richtig funktioniert. wenn nicht, gibts einen knopf "geht nicht" und "ist super" und bei geht nicht, sucht es eine alternative pfad, damit es irgendwann korrekt ist für alle datensätze. und so klickt man sich dann eben für jedes feld durch. somit braucht kein entwickler wirklch programmatisch aktiv werden. und alles ist mit einem wizard verbunden. "neuer import" oder "neue verarbeitung" für silver layer "neue analyse" für gold layer und semantic layer muss da auch irgendwie drauf passen mit der beschreibung, was was bedeutet. wie machen wir das?

## Criteria

- **PIPE-17.1** A developer defines a target structure in the UI: table
  name, fields with type (text, number, decimal, date, timestamp,
  boolean, list of text), required flag, key fields and a German
  description per table and field
- **PIPE-17.2** Target structures are versioned like pipelines (history,
  diff); a change that drops or narrows a field of a deployed structure
  needs a new version of the table, never an in-place change
- **PIPE-17.3** On deploy the DuckLake table in `silver` is created or
  extended to match the structure
- **PIPE-17.4** The same structure is readable and writable as a file
  (IDE round trip), like the pipeline format

## Decisions

* **[V]** Target structures live in the pipeline file as `@table`
  declarations so one file holds structure and mapping.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-18 09:36 UTC (BI platform and chat are the focus of
release 1), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the owner's standing
delegation and can be revised ([concept]).
