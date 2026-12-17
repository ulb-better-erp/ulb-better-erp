---
type: log-entry
date: 2026-12-17T22:10
kind: Decision
issues: [592]
---

Release only from the release app's own pull request (#592, rest after
PR 637; code in PR 719). Decided under the owner's delegation: the
expected author is the bot login `ube-release-app[bot]` as a constant in
xtask (seen on release pull request 385; the API sets no
`performed_via_github_app` on pull requests, so the login is the only
reliable mark), cross-checked in the publish job against the slug of the
app that `RELEASE_APP_ID` names; a new ruleset `release-create.json`
lets only the release app create or update `release/**`, without the
admin bypass that `hotfix-create.json` has; the version check also runs
in the merge queue, on the pull request's own files. Owner task: import
`.github/rulesets/release-create.json`.
