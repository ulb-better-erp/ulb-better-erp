---
type: Requirement
title: "PIPE-15 Neuer Import: Rohdaten per Wizard nach Bronze"
description: "Requirement PIPE-15 (bi-platform) from a conversation of 2026-12-18: a wizard creates a source (REST API, upload, OAI-PMH, SFTP) with a sample fetch and a schedule; raw data lands in bronze through Airflow."
tags: [requirements, pipe, bi, import, bronze, wizard, airflow]
generated: { by: claude-code/opus-5.5, at: 2026-12-18T10:20:00Z }
x-ulb-issue: 766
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

# PIPE-15 Neuer Import: Rohdaten per Wizard nach Bronze

The owner's words ([owner]):

> wichtig ist, dass man leicht rohdaten importiert bekommt via airflow mit sicheren secrets manaagement! alles via UI für entwickler. dann wird das aufbereitet via ui, am besten mit einem UI wo man xml, yaml, json und unstrukturierte daten auf ein vordefiniertes tabellen struktur von ducklake gemappt wird. am besten so schön clicky bunty. rechts steht die struktur, in die man mappen muss (das muss vorher gemacht werden, wie die daten in ducklake silver layer abgelegt werden sollen) und dan klickt der user auf das feld rechts und kann dann links auf den wert klicken und das system selbst sucht den xpath oder jq path und versucht dann anhand einiger datensätze das aufzuzeigen, ob das richtig funktioniert. wenn nicht, gibts einen knopf "geht nicht" und "ist super" und bei geht nicht, sucht es eine alternative pfad, damit es irgendwann korrekt ist für alle datensätze. und so klickt man sich dann eben für jedes feld durch. somit braucht kein entwickler wirklch programmatisch aktiv werden. und alles ist mit einem wizard verbunden. "neuer import" oder "neue verarbeitung" für silver layer "neue analyse" für gold layer und semantic layer muss da auch irgendwie drauf passen mit der beschreibung, was was bedeutet. wie machen wir das?

## Criteria

- **PIPE-15.1** The wizard "Neuer Import" asks for the source type, its
  address, a secret (PIPE-16), the catalog service the data belongs to
  and a schedule, and fetches a sample before saving
- **PIPE-15.2** Source types of the first slice: HTTP/REST with JSON, XML
  or YAML answers and page-by-page fetching (next link, offset, cursor),
  file upload (JSON, XML, YAML, CSV, text) and OAI-PMH; SFTP follows in a
  later slice
- **PIPE-15.3** The wizard saves a normal pipeline version with an
  `@extract` node; the code view and the IDE import show the same file
  (PIPE-04, PIPE-07)
- **PIPE-15.4** Every fetched record lands unchanged in bronze (`doc` as
  `json`, raw text for XML and text) with source, fetch time and run id
- **PIPE-15.5** The data class of the source is the class of its catalog
  service; a source above the author's clearance or above the cleared
  class of its connection (DAC, #369) is refused

## Decisions

* **[V]** A new node kind `@extract(source=…, secret=…, services=[…])`
  next to `@source` (own REST API); the format stays one file.
* **[V]** The sample fetch runs in the server with the same code Airflow
  runs, limited to 20 records and 10 s; it stores nothing in bronze.
* **[V]** OAI-PMH because it is the library's usual harvesting protocol.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-18 09:36 UTC (BI platform and chat are the focus of
release 1), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the owner's standing
delegation and can be revised ([concept]).
