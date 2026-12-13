---
type: Open Questions
title: Open points
description: The questions that block, each with options and the recommendation; the work proceeds on the recommendation until the owner answers.
tags: [open, owner]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:00:00Z }
---

# A. To decide by the owner

| ID | Topic | Options (recommended first) | Working state |
|---|---|---|---|
| Q1 | GitLab as store of work items (C2) | Decided [E] (owner, 2026-12-08): GitLab is the store; the platform edits through its decisions and actions | settled |
| Q2 | Database (C3) | Decided [E] (owner, 2026-12-08): PostgreSQL | settled |
| Q3 | "Wie Stalwart" (C4) | Decided [E] (owner, 2026-12-08): the platform speaks Exchange and SMTP itself; direction in Q7 | settled in part |
| Q4 | Load target (G3) | Decided [E] (owner, 2026-12-08 16:44): 2,000 concurrent users. Latency [D]: p95 read < 300 ms, write < 1 s, chat delivery < 1 s. Reason: TKT-04 "ohne Ladezeiten" needs a number the load test can fail on; these are common budgets for interactive web apps | settled |
| Q5 | Web client (C1) | Decided [E] (owner, 2026-12-08): Laravel for Rust for backend and client, beta accepted; client Inertia + React + TypeScript as its default [V] | settled |
| Q6 | "SAP" (S1) | Decided [E] (owner, 2026-12-08): configurable like ERPNext with DocTypes; personnel, training, skills, rooms and buildings, telephony ([ERP scope](/requirements/erp-scope.md)) | settled |
| Q7 | Exchange direction (C4) | [D] (a): the platform is a client of the organisation's Exchange behind one port, an EWS adapter first, a Microsoft Graph adapter second; SMTP out. Reason: TKT-11, KAD-08, SVC-05 need mail in, mail out and calendar entries, not an Outlook server; (b) would be a product of its own; Stalwart speaks EWS, so CI can test the adapter. Exchange runs on premises [E] (owner, 2026-12-08 17:18), so the EWS adapter comes first | settled |
| Q8 | Which bundles store data as DocTypes | [D] (a): bundles 23-28, customer-relations and the service core data set (SVC-02) on DocTypes; work items, board, chat, tickets typed, with custom fields through the overlay. Reason: ERP-07 asks DocTypes for "all diese Dinge" (the ERP part); CRM-05 and SVC-02 are forms of master data; the flow bundles need typed speed (TKT-04) and their store is GitLab (Q1) | settled |
| Q9 | Rooms and buildings vs GRD-13 (C14) | [D] (a): buildings, floors, rooms with capacity, equipment as text, booking; no inventory, no depreciation. Reason: keeps GRD-13 "Lass Asset raus" and serves KAD (rooms for cadences) and the phone directory; DocTypes let the department add fields later | settled |
| Q10 | "Telefon" (ERP-06) | [D] (a): a phone directory of numbers per person, room, team and organisation, with `tel:` click-to-call; a PBX port is left for later. Reason: CRM-01 and the emergency card (CRM-07, TKT-12) need numbers fast; nothing names a PBX, and no PBX can be assumed for "any company" (GEN-01) | settled |
| Q13 | Confidentiality classes (SEC-05..07) | Answered in part [E] (owner, 16:59 and 17:00): V1 open data, V2 intranet, V3 includes personnel data, V4 basically never processed. V3 also covers research data and other internals [E] (17:18); "other internals" undefined [U]. Working state [D]: V3 spaces in zone V3 for any bundle with free text or files ([Zones](/architecture/zones.md), SEC-08); V4 refused, "möglicherweise V4" flag | settled in part |
| Q12 | Institutes (C17) | Decided [E] (owner, 2026-12-08 16:40): "Beides. Eigene Nutzer arbeiten darin und zentral und dezentral werden die Daten bearbeitet." Visibility [D]: an institute sees only its own data; roles on a higher unit see everything below; sharing between institutes only by explicit grant. Reason: least privilege for personnel data (C16, RCH-02, KAP-07); central editing stays possible | settled |
| Q11 | ERPNext (C15) | [D] (a), amended after SEC-01..04: the platform's shielded V3 zone holds personnel data ([Zones](/architecture/zones.md)); an import port for ERPNext (and other HR systems) stays. Reason: ERP-01/02 ask for personnel management as an SAP alternative; GEN-01 rules out a hard ERPNext dependency; KAP-05 is served by the import | settled |
| Q14 | Live server in production (CHT-01 within 1 s, HA) | Decided [E] (owner, 2026-12-10, decision card): a self-hosted Pusher-compatible server that scales over Redis. Not taken: one `reverb:start` process per zone (no HA), own Server-Sent Events with PostgreSQL `LISTEN/NOTIFY` (more own code) | settled; server in Compose and deployment: follow-up issue |

# B. Taken from the requirements file, still open

The open questions of section 18 of the requirements file stay open; they
block single bundles, not the start. The ones that block the first slice:

| ID | Question | Blocks |
|---|---|---|
| R1 | One space per service or per team (BRD-05, CHT-08) | [D] a space per team, services as sections inside it. Reason: GRD-10 orders GitLab by organisation, GRD-11 gives each service one team, so the team space holds all its services |
| R2 | Merged cells horizontal, vertical or both (BRD-01) | [D] both. Reason: the owner rated designs with both (queue over columns, shared review over lanes) and chose neither; the model is a rectangle of cells, so both cost the same |
| R3 | Ticket backend: own, GitLab Service Desk or Zammad (TKT-01) | [D] own tickets in the platform. Reason: TKT-03 the service team works only in the platform, TKT-04 speed, Q3 the platform speaks mail itself; GitLab keeps the work items derived from tickets (Q1) |
