---
type: log-entry
date: 2026-12-14T08:30
kind: Decision and code
issues: []
---

The owner asked for Keycloak as the demo's identity provider, switchable
off or replaced in production. `compose.keycloak.yaml` adds Keycloak and a
realm generated from the demo accounts (`demo:keycloak-realm`), linked by
subject; production keeps the plain `OIDC_*` settings
([Keycloak demo](/ops/keycloak-demo.md)).
