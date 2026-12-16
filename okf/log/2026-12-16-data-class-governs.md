---
type: log-entry
date: 2026-12-16T17:30
kind: Code
issues: [368, 366]
---

The data class of a service governs (DAC-S2): the catalog's confidentiality
field type accepts `governs: data` (at most one field; bundled:
`confidentiality_data`), and connections and BI read the class only through
`software_catalog::data_class::data_class`, V2 without an entry or a value.
A change of the data class is announced in the storing transaction to every
`DataClassListener`; the suspension of links (#369) registers there
([data access](/architecture/data-access.md)).
