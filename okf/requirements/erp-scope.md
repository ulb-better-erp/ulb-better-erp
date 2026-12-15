---
type: Requirements
title: ERP scope of 2026-12-08
description: The owner's widening of the SAP alternative (DocTypes like ERPNext, personnel, training, skills, rooms and buildings, telephony) and the answers to Q1 to Q3, as requirements with their open parts.
tags: [requirements, erp, doctypes, hr, facilities, telephony]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:30:00Z }
sources:
  - id: owner
    resource: owner message in the project thread
    title: Message of the owner in the project, 2026-12-08 16:37 UTC
  - id: frappe-customize
    resource: https://docs.frappe.io/framework/user/en/basics/doctypes/customize
    title: Frappe framework, customizing DocTypes
  - id: frappe-fields
    resource: https://docs.frappe.io/framework-git/doctypes/fields
    title: Frappe framework, DocType field types
  - id: frappe-skill-map
    resource: https://docs.frappe.io/hr/employee_skill_map
    title: Frappe HR, Employee Skill Map
---

# Requirements

Source of every **[E]** below: [owner], 2026-12-08, quoted in German.

| ID | Requirement | Marker | Open part |
|---|---|---|---|
| ERP-01 | The SAP alternative is as easy to configure as ERPNext: "So einfach konfigurierbar möchte ich die SAP alternative haben." | [E] | - |
| ERP-02 | Personnel management ("personal management"). | [E] | Scope [U]: master data, contracts, working time, absences? No payroll or costs (GRD-12) [V] |
| ERP-03 | Training ("Fortbildung"). | [E] | [U] requests and approval, events, attendance, feedback (ERPNext has Training Program, Event, Feedback, Result) |
| ERP-04 | Skills management. | [E] | [U] like ERPNext's Employee Skill Map: skills per designation, rating per person, gaps linked to training [^frappe-skill-map] |
| ERP-05 | Room and building management ("Raum und Gebäude Management"). | [E] | [U] conflict with GRD-13 "kein Asset-Management", see C14 |
| ERP-06 | Telephony ("telefon"). | [E] | [U] meaning, see Q10 |
| ERP-07 | All of ERP-01 to ERP-06 can be adapted by the department itself through DocTypes, as in ERPNext: "All diese Dinge möchte ich via doctypes selbst leicht anpassen können wie in Erpnext." | [E] | Which other modules also run on DocTypes: Q8 |

| ORG-01 | The library manages its internal processes with the system, and also its institutes, as a two-tier library system: "Wir als Bibliothek wollen mit dem System unsere internen Abläufe verwalten und auch unsere Institute, da wir ein zweischichtiges sind." (owner, 2026-12-08 16:39 UTC) | [E] | Model answered at 16:40 [E]: institutes have their own users; data is edited centrally and decentrally. Isolation between institutes [U] |

| GEN-01 | Ideally usable by very large and by mid-sized companies, not only by the library: "Im besten Fall kann die Software für riesige Firmen eingesetzt werden aber auch in Mittelstand Unternehmen." (owner, 2026-12-08 16:44 UTC) | [E] | See C18 |

# Answers to earlier questions

| ID | Answer | Marker |
|---|---|---|
| Q1 | "Gitlab dient als Speicher für work items. Ist aber auch durch Entscheidungen und Aktionen auf unserer Plattform bearbeitet werden." GitLab is the store; the platform writes to it through its own decisions and actions. | [E] |
| Q2 | "PostgreSQL ist super." | [E] |
| Q3 | "Die Plattform spricht selbst Exchange und smtp." No mail server in between. | [E]; direction open, Q7 |
| Q6 | Superseded by ERP-01 to ERP-07: the "SAP" part is larger than capacity planning. | [E] |
| Q4 | "Also 2k user gleichzeitig sind denkbar." | [E] |

# What a DocType is in ERPNext

From the Frappe documentation, read 2026-12-08:

* Fields define the schema of a DocType; field types include data, number,
  date, Link, Dynamic Link, Table (child table), Select, Attach and
  layout-only breaks [^frappe-fields].
* Customize Form changes labels, defaults, flags such as Track Changes, and
  adds Custom Fields without changing the underlying DocType: Custom Field
  and Property Setter are records of their own that override the standard
  definition [^frappe-customize].
* **[U]** Not read in the docs today, from general knowledge of Frappe: each
  DocType is one database table; forms, list views, reports and a REST API
  are generated from the metadata; permissions are per role with read,
  write, create, submit and field levels; workflows and versioning attach
  to any DocType; custom DocTypes can be created in the browser.

[^frappe-skill-map]: Frappe HR, Employee Skill Map.
[^frappe-fields]: Frappe framework, field types.
[^frappe-customize]: Frappe framework, customize.
