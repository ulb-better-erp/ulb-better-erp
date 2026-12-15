---
type: Requirements
title: BI platform of 2026-12-13
description: The owner's request for Superset as BI display, pg_ducklake with a medallion layer as BI platform, and Airflow for processing with its UI integrated.
tags: [requirements, bi, superset, airflow, ducklake, medallion, data-access]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-13T18:00:00Z }
sources:
  - id: owner
    resource: owner message in the project thread
    title: Message of the owner in the project, 2026-12-13 17:40 UTC
  - id: owner-dac
    resource: owner message in the project thread
    title: Message of the owner in the project, 2026-12-13 17:34 UTC (data access by confidentiality class)
  - id: ducklake
    resource: https://pgducklake.select/blog/releasing-v1/
    title: pg_ducklake 1.0 release notes (read 2026-12-13)
  - id: superset-embed
    resource: https://superset.apache.org/user-docs/using-superset/embedding
    title: Apache Superset, embedding dashboards (read 2026-12-13)
  - id: airflow-auth
    resource: https://airflow.apache.org/docs/apache-airflow/3.4.0/core-concepts/auth-manager/index.html
    title: Apache Airflow 3.4, auth manager (read 2026-12-13)
---

# Requirements

Source of every **[E]**: [owner], 2026-12-13 17:40 UTC, quoted in German.
The owner's whole message: "Superset integrieren dafür? Und als bi
Plattform pg_ducklake mit Medaillon layer und airflow für die Daten
Verarbeitung mit Integration der verarbeitungdoberfläche von airflow."
"dafür" refers to the BI display that the data confidentiality class
gates ([owner-dac], [data access](/architecture/data-access.md)).

| ID | Requirement | Marker | Open part |
|---|---|---|---|
| BI-01 | Apache Superset shows BI data: "Superset integrieren dafür?" (asked as a question; the recommendation was given in the thread) | [E] | - |
| BI-02 | pg_ducklake is the BI platform: "als bi Plattform pg_ducklake" | [E] | Maturity: pipelines must also run on plain Postgres [V] |
| BI-03 | Medallion layers: "mit Medaillon layer" | [E] | Layers bronze, silver, gold [V] |
| BI-04 | Apache Airflow processes the data: "airflow für die Daten Verarbeitung" | [E] | - |
| BI-05 | Airflow's processing UI is integrated: "mit Integration der verarbeitungdoberfläche von airflow" | [E] | How: own view or iframe, owner question Q-BI-1 |
| BI-06 | What a viewer sees is decided by the data class of the source services (DAC-02, [owner-dac]) | [E] | Rules: [data access](/architecture/data-access.md) |

# Fit check (2026-12-13) [V]

| Topic | Finding |
|---|---|
| Licences | Superset and Airflow Apache 2.0, pg_ducklake MIT ([ducklake]); all allowed by `deny.toml`'s spirit, but they are separate images, not linked code |
| Image | Our image stays FROM scratch; the three run as their own compose services from official images, pinned by digest |
| Sign-in | Our platform is an OIDC client, not a provider. Viewers never sign in to Superset: our server mints a guest token ([superset-embed]). Authors sign in to Superset with the same upstream OIDC provider |
| Rights | Guest tokens carry the dashboards and row-level-security clauses our server decided; Superset keeps no role list of our users |
| CSP | Only `frame-src` gains the configured Superset origin; the SDK is bundled by Vite, no inline script |
| Airflow sign-in | Airflow 3 delegates to an auth manager; a custom one can be written ([airflow-auth]); the REST API takes a JWT |
| pg_ducklake | Version 1.0 since June 2026, one vendor, Postgres 14 to 18; Superset and Airflow see a normal Postgres |
