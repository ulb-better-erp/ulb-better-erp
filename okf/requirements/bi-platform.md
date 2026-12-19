---
type: Requirements
title: BI platform of 2026-12-13 and 2026-12-16
description: The owner's BI requests - pg_ducklake medallion, Airflow with its UI integrated, and since 2026-12-16 native dashboards built by chat instead of Superset.
tags: [requirements, bi, llm, dashboards, airflow, ducklake, medallion, data-access]
status: draft
generated: { by: claude-code/opus-5.5, at: "2026-12-16T17:00:00Z" }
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
  - id: owner-native
    resource: owner message in the project thread
    title: Message of the owner in the project, 2026-12-16 15:57 UTC (native dashboards by chat instead of Superset)
  - id: owner-llm
    resource: owner message in the project thread
    title: Message of the owner in the project, 2026-12-16 15:59 UTC (LLM providers configured by the admin)
  - id: owner-rights
    resource: owner message in the project thread
    title: Message of the owner in the project, 2026-12-16 16:21 UTC (no privilege escalation through the LLM)
  - id: basedash
    resource: https://www.basedash.com/data-sources
    title: Basedash, data sources and AI features (link of the owner, read 2026-12-16)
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
| BI-01 | Apache Superset shows BI data: "Superset integrieren dafür?" (asked as a question; the recommendation was given in the thread). Replaced by BI-07 on 2026-12-16 ([owner-native]) | [E] | replaced |
| BI-02 | pg_ducklake is the BI platform: "als bi Plattform pg_ducklake" | [E] | Maturity: pipelines must also run on plain Postgres [V] |
| BI-03 | Medallion layers: "mit Medaillon layer" | [E] | Layers bronze, silver, gold [V] |
| BI-04 | Apache Airflow processes the data: "airflow für die Daten Verarbeitung" | [E] | - |
| BI-05 | Airflow's processing UI is integrated: "mit Integration der verarbeitungdoberfläche von airflow" | [E] | Own view plus link (Q-BI-1, owner 2026-12-13 18:29 UTC) |
| BI-06 | What a viewer sees is decided by the data class of the source services (DAC-02, [owner-dac]) | [E] | Rules: [data access](/architecture/data-access.md) |

# Native dashboards (2026-12-16)

Source: [owner-native], 2026-12-16 15:57 UTC, with the link [basedash]:
"wäre das nicht eine bessere alternative als superset als BI Platform? ich
finde den ansatz toll, dass man auf den goldenem layer dann via sprachchat
seine dashboards erarbeiten kann. ... gerne wird es nativ integriert und
wir machen es selbst. gerne nutzt du frameworks nach, damit ein llm diese
dashboards leicht konfigurieren kann wie es basedash macht. ... aber das
mit ducklake bleibt." And [owner-llm], 15:59 UTC: "das verwendete llm
provider und modell wird zentral vom admin konfiguriert, auch mehrere
möglich und immer via openai-compatible endpoints."

BI-09..BI-15 are requirements this request brings, derived by Claude and
decided under the owner's delegation of 2026-12-16 14:29 UTC (decide on
earlier decisions, the owner may revise); see
[design](/architecture/bi-platform.md).

| ID | Requirement | Marker | Open part |
|---|---|---|---|
| BI-07 | Dashboards are native in the platform and built by ourselves; no Superset: "gerne wird es nativ integriert und wir machen es selbst" | [E] | - |
| BI-08 | A person builds dashboards on the gold layer by language chat with an LLM: "via sprachchat seine dashboards erarbeiten" | [E] | Spoken input later; text chat first [V] |
| BI-09 | A semantic layer (measures, dimensions, descriptions) over gold is what the LLM and the builder work on; the LLM never writes SQL. Logic (joins, cleaning, history, derived figures) lives only in the gold SQL; a measure is one plain aggregate of one column (owner question 2026-12-16 16:27 UTC) | [V] | - |
| BI-10 | Dashboards are a declarative, schema-validated spec an LLM configures easily: "frameworks ..., damit ein llm diese dashboards leicht konfigurieren kann" | [E] | Format `ulb-dashboard/1`, chart block after Vega-Lite's encodings [V] |
| BI-11 | LLM providers and models are configured centrally by the admin, several possible, always OpenAI-compatible endpoints ([owner-llm]) | [E] | - |
| BI-12 | Dashboards can be built and read without any LLM (manual builder on the same spec) | [V] | - |
| BI-13 | Dashboards are versioned (history, diff, restore); curated ones live as reviewed files in the repository | [V] | - |
| BI-14 | Dashboards are shared per space; a viewer who may not see every tile's data gets `404` (BI-06) | [V] | - |
| BI-15 | The LLM sees only datasets the person may see; result rows go to a provider only up to its cleared class; every chat turn, tool call and query is audited; token budgets per person and provider | [V] | - |
| BI-16 | No privilege escalation through the LLM: every tool call runs as the requesting person, with the same checks as the same command on REST or MCP ([owner-rights], 16:21 UTC: "das llm darf auch nur auf die sachen zugreifen dürfen, worauf der user auch hat. also das man keine privileg eskalation machen kann via llm.") | [E] | - |

# Fit check (2026-12-13) [V]

Written for Superset (BI-01, replaced); the rows on pg_ducklake, images
and Airflow still hold.

| Topic | Finding |
|---|---|
| Licences | Superset and Airflow Apache 2.0, pg_ducklake MIT ([ducklake]); all allowed by `deny.toml`'s spirit, but they are separate images, not linked code |
| Image | Our image stays FROM scratch; the three run as their own compose services from official images, pinned by digest |
| Sign-in | Our platform is an OIDC client, not a provider. Viewers never sign in to Superset: our server mints a guest token ([superset-embed]). Authors sign in to Superset with the same upstream OIDC provider |
| Rights | Guest tokens carry the dashboards and row-level-security clauses our server decided; Superset keeps no role list of our users |
| CSP | Only `frame-src` gains the configured Superset origin; the SDK is bundled by Vite, no inline script |
| Airflow sign-in | Airflow 3 delegates to an auth manager; a custom one can be written ([airflow-auth]); the REST API takes a JWT |
| pg_ducklake | Version 1.0 since June 2026, one vendor, Postgres 14 to 18; Superset and Airflow see a normal Postgres |
