---
type: log-entry
date: 2026-12-21T23:00
kind: Decision
issues: [708, 711]
---

CLS-03 (#708) is split into eighteen criteria, one per aspect. One gate in
the core decides for the MCP door, the BI chat and the chat agent: a model
has the clearance of its connection (`llm-<name>`, or `mcp-<slug>` for an
MCP client's model); a context goes to it only up to that class. A person
registers an MCP client with its model and gets a token; a bearer token
that names no client is refused. Above the model's clearance an artefact the
person may read answers with its title and "nicht freigegeben für dieses
Modell". Every AI call is logged with classes and model; a page "Welche KI
darf was" shows the matrix. Agent messages (#825), repositories (#673) and
the class report (#676) follow with their bundles.
