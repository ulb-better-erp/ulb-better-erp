---
type: Process
title: Keycloak as the demo's identity provider
description: How a demo instance signs in through Keycloak with its demo accounts (compose.keycloak.yaml), and why production never uses it.
tags: [ops, demo, keycloak, oidc, identity, compose]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-14T08:30:00Z }
sources:
  - id: owner
    resource: owner message in the project thread
    title: Owner message in the project, 2026-12-14 06:39 UTC ("Keycloak als oidc Provider für Demo Instanz? Und später kann das eben ausgeschaltet oder konfiguriert werden für Produktion?")
  - id: keycloak-hostname
    resource: https://www.keycloak.org/server/hostname
    title: Keycloak, configuring the hostname (v2), read 2026-12-14
---

# Decision

* **[E]** A demo instance may sign in through Keycloak; production switches
  it off or names another provider ([owner]).
* **[V]** Keycloak is an overlay only: `compose.keycloak.yaml` on top of the
  demo. Production (`compose.production.yaml`) never includes it; there the
  `OIDC_*` settings name the organisation's provider, which may be a
  Keycloak of its own ([production](/ops/production.md)). The platform
  speaks plain OpenID Connect (authorize, token, userinfo), nothing
  Keycloak-specific.

# Start

```sh
docker compose -f compose.yaml -f compose.keycloak.yaml --env-file demo.env up -d
docker compose -f compose.yaml -f compose.keycloak.yaml logs keycloak-realm   # demo password, shown once
```

The login page then offers "Mit dem Organisationskonto anmelden"; every
demo account signs in there with its address and the Keycloak demo
password. The quick switch and local passwords stay as before.

# How it works [V]

* `ulb demo:keycloak-realm --dir /run/ulb-keycloak` (service
  `keycloak-realm`, after `seed`) writes the realm `ulb-demo` from the
  local demo accounts: one confidential client `ulb-better-erp` whose only
  redirect is `APP_URL/auth/oidc/callback`, no self-registration, one user
  per account with a verified address. Client secret and demo password are
  created once in the volume `keycloak-import` and kept. It refuses outside
  `APP_ENV` demo, local and testing.
* Each account is linked to its Keycloak user by subject: the user id is
  fixed per account (`00000000-0000-4000-8000-<id in hex>`) and the command
  sets `users.provider`/`provider_id`. Never by address (I4 in
  [identity](/architecture/identity.md)); an account linked elsewhere keeps
  its link and is left out of the realm.
* Keycloak (`keycloak/keycloak:26.8.2`, `start-dev --import-realm`, path
  `/idp`) is reached by the browser through the proxy at
  `APP_URL/idp/...` (`docker/keycloak/proxy-n.Caddyfile`) and by the app
  inside the network at `http://keycloak:8080/idp/...`
  (`KC_HOSTNAME_BACKCHANNEL_DYNAMIC`). Plain `http://` to a host name
  without a dot (a Compose service) is allowed only in `APP_ENV` demo,
  local and testing; production still requires `https://` (I9).
* The realm lives in Keycloak's own store inside its container; `docker
  compose ... up -d --force-recreate keycloak-realm keycloak` imports it
  again, for example after new demo accounts.

# Checks

| Rule | Check |
|---|---|
| Realm: one confidential client, only the callback, verified users, fixed subjects | unit tests in `src/console/keycloak_realm.rs` |
| Linked by subject, never by address; other links kept; secrets kept | `tests/keycloak_realm.rs` |
| `http://` to a Compose service only in a demo | `a_demo_may_reach_a_compose_service_over_http_and_nothing_else`, `a_demo_reaches_its_provider_as_a_compose_service`, `production_never_reaches_a_provider_over_plain_http` |
| Memory limits and zones of the overlay | CI step "Every Compose service has a memory limit" (`compose-limits`, `compose-zones` on the merged files) |
| A demo account signs in through Keycloak in the running stack | CI step "Keycloak demo smoke" (`tests/keycloak/sign_in.py`) |
