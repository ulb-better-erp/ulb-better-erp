---
type: log-entry
date: 2026-12-19T15:00
kind: Feature
issues: [376]
---

Pipeline versions are deployed by a second person (#376 part 2, PIPE-10.2,
P5): own key `bi_platform.pipelines.deploy`, append-only deployments, the
deployed pipelines checked as one graph without telling anything about
hidden pipelines (P2, P8, P9), and the list the DAG factory reads. Three
review rounds by an Opus subagent found the upstream clearance, the
message oracle and the older-version gap; each has its test.
