---
type: log-entry
date: 2026-12-19T00:30
kind: Decision
issues: [595]
---

Owner decision of 2026-12-18: "Images nur von GHCR" means the project's own
images are published only to `ghcr.io`. Third-party images stay at their
publisher; copying them into `ghcr.io/ulb-better-erp` is a security risk.
PR 718 had mirrored eleven third-party images there; PR 756 reverted it and
adds a test that allows nothing but the own image under that namespace
([image and Compose](/ops/docker.md)). The mirror packages are deleted by
hand. Issue #721 is closed.
