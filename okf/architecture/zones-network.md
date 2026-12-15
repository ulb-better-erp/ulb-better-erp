---
type: Architecture
title: Zone network, image and trusted proxies
description: How zone V3 is separated in the network (own image, database, secrets, network), how both zones trust exactly their reverse proxy, and the checks for it (#160).
tags: [architecture, security, v3, zones, network, proxy]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T09:30:00Z }
sources:
  - id: owner
    resource: zones.md
    title: SEC-02 and SEC-03 in /architecture/zones.md
---

Part of [two zones](/architecture/zones.md); this page holds the network
side built with #160, so the main page and this work do not edit the same
lines. Where the two disagree, this page is newer: it answers Z5 and Z11 of
the main page's red-team and replaces its open point "V3 image, network,
trusted proxies, spaces and references reading `zones::ZONE`" (spaces and
references read `zones::ZONE` since #160).

# Setting

| Variable | Zone | Required | Meaning |
|---|---|---|---|
| `TRUSTED_PROXIES` | both | no | addresses of the reverse proxies whose `X-Forwarded-For` counts; single addresses only |

# Built (#160)

Decided by Claude under the owner's delegation; overridable.

* **Trusted proxies [D]:** `TRUSTED_PROXIES` in both zones lists exactly
  the reverse proxies, as single addresses (`ulb_core::zone::parse_proxies`):
  a network, `*`, an unspecified address or `address:port` stops the
  start, because every client in a trusted network could forge its
  address. Not set means no proxy is trusted; the app then always sets the
  framework's list, also empty, which also switches off the framework's
  "trust every caller" on Laravel Cloud. The client is the nearest
  `X-Forwarded-For` entry that is not a trusted proxy (the framework's
  rule), so entries a client puts before the proxy's count for nothing.
  The address serves the V3 network filter and the sign-in limits
  (`login:ip:*`, I3).
* **A proxy never lies in `ZONE_V3_ALLOWED_IPS` [D]:** a request without
  `X-Forwarded-For` counts as the proxy's own, so a proxy that drops the
  header would admit everyone if it were admitted. Such a setting stops
  the start; the allowed networks name the clients, not the proxy.
* **Compose [D]:** both zones run behind a Caddy proxy at a fixed address,
  zone V3 as profile `v3` with its own image (`FEATURES=zone-v3`),
  database, secrets volume and network; details and the checks
  `cargo xtask compose-zones` and the V3 smoke in
  [image and Compose](/ops/docker.md).
* **Egress [U]:** zone V3's network is a normal bridge, so V3 containers
  can reach the internet (the identity provider needs it); "egress only to
  N's API and the zone's relay" (design point 4) needs a firewall or the
  Helm network policies, not Compose.
* **Tests:** `tests/proxies.rs` (zone N: a forged header from a client
  does not escape the sign-in limit, behind the proxy each client has its
  own counter, entries before the proxy's count for nothing, without
  trusted proxies the header is ignored, `*` and networks stop the start);
  `tests/proxies_v3.rs` (a forged header from outside does not open the
  networks, behind the proxy the client the proxy saw counts, a request
  without the header is refused, a proxy inside the networks stops the
  start); the V3 build runs it in CI coverage and the V3 mutation job next
  to `tests/zones_v3.rs`; rules in `crates/core/src/zone_tests.rs`.


# Red-team answers

| # | Leak path | Answer |
|---|---|---|
| Z5 | Operator error in firewall rules | CI's zone V3 smoke probes V3 from N's network by name, address and host port and fails on any answer, with a control probe from inside V3; `cargo xtask compose-zones` refuses shared networks, volumes, secrets and images |
| Z11 | Behind a reverse proxy every request carries the proxy's address; the proxy in `ZONE_V3_ALLOWED_IPS` admits everyone | `TRUSTED_PROXIES` holds exactly the proxy addresses, never a network or `*`; a proxy inside `ZONE_V3_ALLOWED_IPS` stops the start; forged-header tests in both zones and in the Compose smoke |
| Z16 | Docker gives the proxy's fixed address to another container, which becomes the trusted proxy | Proxy addresses lie outside the network's `ip_range`; `compose-zones` checks it |
| Z17 | Zone V3 published beyond loopback while its gateway is admitted: Docker relays every client from the gateway | `compose-zones` refuses the bind while the gateway is admitted |
