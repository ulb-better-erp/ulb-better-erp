---
type: log-entry
date: 2026-12-16T20:45
kind: Fix
---

Docker Hub failed every CI pull from about 20:15 UTC (`429` on
`auth.docker.io`, `authentication required`), so every pull request failed.
All images now name a registry other than Docker Hub: `mirror.gcr.io` for
Docker Hub images (same digests), `ghcr.io` for hadolint, gitleaks and
sockudo. `tests/image_sources.rs` keeps Docker Hub references out of the
workflows, the `Dockerfile` and the Compose files
([image sources](/ops/docker.md)).
