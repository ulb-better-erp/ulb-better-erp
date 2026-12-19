---
type: Requirement
title: "PIPE-18 Klick-Mapping: Wert anklicken, Pfad wird gefunden"
description: "Requirement PIPE-18 (bi-platform) from a conversation of 2026-12-18: click a target field, then a value in a sample record; the system derives an XPath, JSON path or text pattern and shows it on samples."
tags: [requirements, pipe, bi, mapping, xpath, json, wizard, silver]
generated: { by: claude-code/opus-5.5, at: 2026-12-18T10:20:00Z }
x-ulb-issue: 769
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

# PIPE-18 Klick-Mapping: Wert anklicken, Pfad wird gefunden

The owner's words ([owner]):

> wichtig ist, dass man leicht rohdaten importiert bekommt via airflow mit sicheren secrets manaagement! alles via UI für entwickler. dann wird das aufbereitet via ui, am besten mit einem UI wo man xml, yaml, json und unstrukturierte daten auf ein vordefiniertes tabellen struktur von ducklake gemappt wird. am besten so schön clicky bunty. rechts steht die struktur, in die man mappen muss (das muss vorher gemacht werden, wie die daten in ducklake silver layer abgelegt werden sollen) und dan klickt der user auf das feld rechts und kann dann links auf den wert klicken und das system selbst sucht den xpath oder jq path und versucht dann anhand einiger datensätze das aufzuzeigen, ob das richtig funktioniert. wenn nicht, gibts einen knopf "geht nicht" und "ist super" und bei geht nicht, sucht es eine alternative pfad, damit es irgendwann korrekt ist für alle datensätze. und so klickt man sich dann eben für jedes feld durch. somit braucht kein entwickler wirklch programmatisch aktiv werden. und alles ist mit einem wizard verbunden. "neuer import" oder "neue verarbeitung" für silver layer "neue analyse" für gold layer und semantic layer muss da auch irgendwie drauf passen mit der beschreibung, was was bedeutet. wie machen wir das?

## Criteria

- **PIPE-18.1** The mapping page shows the target structure on the right
  and one sample record on the left: XML as a tree, JSON and YAML as a
  tree, text as text; the developer can step through the samples
- **PIPE-18.2** Clicking a target field and then a value proposes a path:
  XPath for XML, a JSON path for JSON and YAML, for text a pattern made of
  the words around the value
- **PIPE-18.3** The proposal is shown on up to 20 sample records with the
  value found, "nichts gefunden" or a type error per record, and a count
  of records that fit
- **PIPE-18.4** Everything works by keyboard and screen reader (PIPE-12):
  the tree is a list with the same actions
- **PIPE-18.5** The finished mapping is saved as a node of the pipeline
  (`@map`) and runs in the warehouse without Python

## Decisions

* **[V]** Path search is deterministic and needs no LLM, so no data
  leaves the platform; an LLM suggestion for text is a later slice and
  only with a provider cleared for the data class (BI-15).
* **[V]** JSON paths use the SQL/JSON path syntax that the warehouse runs
  natively, instead of jq, which it cannot run.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-18 09:36 UTC (BI platform and chat are the focus of
release 1), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the owner's standing
delegation and can be revised ([concept]).
