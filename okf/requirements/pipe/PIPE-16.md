---
type: Requirement
title: "PIPE-16 Secrets für Importe sicher per UI verwalten"
description: "Requirement PIPE-16 (bi-platform) from a conversation of 2026-12-18: secrets are write-only in the UI, encrypted at rest, never in files, logs or LLM requests; Airflow gets them only at run time."
tags: [requirements, pipe, bi, secrets, security, import, airflow]
generated: { by: claude-code/opus-5.5, at: 2026-12-18T10:20:00Z }
x-ulb-issue: 767
x-ulb-origin: conversation
x-ulb-system: bi-platform
x-ulb-aspects: 6af0e1a1dd59f1f3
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

# PIPE-16 Secrets für Importe sicher per UI verwalten

The owner's words ([owner]):

> wichtig ist, dass man leicht rohdaten importiert bekommt via airflow mit sicheren secrets manaagement! alles via UI für entwickler. dann wird das aufbereitet via ui, am besten mit einem UI wo man xml, yaml, json und unstrukturierte daten auf ein vordefiniertes tabellen struktur von ducklake gemappt wird. am besten so schön clicky bunty. rechts steht die struktur, in die man mappen muss (das muss vorher gemacht werden, wie die daten in ducklake silver layer abgelegt werden sollen) und dan klickt der user auf das feld rechts und kann dann links auf den wert klicken und das system selbst sucht den xpath oder jq path und versucht dann anhand einiger datensätze das aufzuzeigen, ob das richtig funktioniert. wenn nicht, gibts einen knopf "geht nicht" und "ist super" und bei geht nicht, sucht es eine alternative pfad, damit es irgendwann korrekt ist für alle datensätze. und so klickt man sich dann eben für jedes feld durch. somit braucht kein entwickler wirklch programmatisch aktiv werden. und alles ist mit einem wizard verbunden. "neuer import" oder "neue verarbeitung" für silver layer "neue analyse" für gold layer und semantic layer muss da auch irgendwie drauf passen mit der beschreibung, was was bedeutet. wie machen wir das?

## Criteria

- **PIPE-16.1** A developer with the author right creates, replaces and
  deletes a named secret in the UI; after saving, no page, command, API
  answer, export or MCP tool returns its value
- **PIPE-16.2** Values are encrypted at rest with a key the app reads from
  a secret file (`NAME_FILE`); the database alone reveals nothing
- **PIPE-16.3** A pipeline file names a secret only by its name; import,
  export, versions, diffs, logs, error messages and LLM requests never
  carry a value (a test scans them for a planted value)
- **PIPE-16.4** Airflow receives a value only at run time of a deployed
  version that names the secret, over the app's API with its own token;
  every handout is audited (who, which run, when)
- **PIPE-16.5** A secret has the data class of the sources that use it;
  only persons cleared for that class may use or replace it

## Decisions

* **[V]** Airflow reads secrets through a custom secrets backend that
  asks our API (no copy in Airflow's metadata database).
* **[V]** Replacing a value needs no new pipeline version; deleting a
  secret that a deployed version names is refused.

Origin: a conversation with the owner. In release 1 by the owner's
decision of 2026-12-18 09:36 UTC (BI platform and chat are the focus of
release 1), so it is part of the main task and its issue carries no
`gespräch`. Decisions marked [V] were taken under the owner's standing
delegation and can be revised ([concept]).
