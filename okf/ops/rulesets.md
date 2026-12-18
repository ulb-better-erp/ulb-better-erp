---
type: Policy
title: Repository rulesets
description: The GitHub rulesets of nova-imperium as documented there, and the set proposed for ulb-better-erp; the owner applies them in the repository settings.
tags: [ops, github, rulesets, branch-protection, merge-queue]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:40:00Z }
sources:
  - id: ref
    resource: https://github.com/nova-imperium-game/nova-imperium/blob/aef2f4dd/okf/ops/branching-release.md
    title: nova-imperium okf/ops/branching-release.md (rulesets, merge queue, release environment)
---

The owner asked to look at the rulesets of nova-imperium and take them over,
adapt them or propose fitting ones (2026-12-08 17:18 UTC [E]). The rulesets
themselves could not be read through the API from this session (403); the
list below comes from the reference project's documentation [ref], not from
the live settings [U].

# Rulesets of nova-imperium [ref]

| Ruleset | Target | Rules |
|---|---|---|
| main | `main` | pull request required; required checks "CI Gate" and CodeQL; branch up to date before merging (O9); linear history; merge queue: squash, group size 1, build concurrency 5, all entries must pass, check timeout 360 min; no force push, no deletion |
| hotfix | `hotfix/**` | no deletion; pull request with 0 approvals; "CI Gate" up to date; no force push; no bypass |
| hotfix-anlegen | `hotfix/**` | restrict creations; bypass: repository admin and the release App |
| environment `release` | `main`, `hotfix/**` | holds the release App key; no required reviewers |

# Proposed for ulb-better-erp [D]

Decided by Claude under the owner's delegation (16:49 UTC); overridable.

| Ruleset | Target | Rules | Change against nova-imperium |
|---|---|---|---|
| main | `main` | pull request required, 0 approvals (the owner does not review PRs in the reference loop); required check "CI Gate" (the CodeQL rule was dropped on 2026-12-18); linear history; merge queue squash, group size 1, concurrency 5, all entries pass, timeout 360 min; no force push, no deletion; signed commits not required | "up to date before merging" **off**: the merge queue tests each PR against the current `main` already, and the reference project measured long reruns from the up-to-date rule (#431, up to 170 min per run) |
| hotfix | `hotfix/**` | as nova-imperium | none |
| hotfix-anlegen | `hotfix/**` | as nova-imperium | none |
| tags | `refs/tags/*` | restrict creation, update and deletion; bypass: the release App | new: tags are releases (CalVer) and drive image publishing |
| zone-v3 code | `crates/bundles/*` marked V3 | no extra ruleset; CODEOWNERS for V3 bundle crates and `okf/architecture/zones.md`, review by a code owner required | new: changes to V3 code paths need a second look (SEC-02) [D] |
| environment `release` | `main`, `hotfix/**` | as nova-imperium | none |

Owner tasks (only an admin can do them): create the rulesets above, switch on
"Allow auto-merge", install the release App, create the environment
`release`.
