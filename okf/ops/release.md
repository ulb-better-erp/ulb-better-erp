---
type: Process
title: Release
description: How a release is made - release pull request from the changelog fragments, CalVer, tag, image on ghcr.io, GitHub release with SBOM and Trivy report, the release app and its rulesets.
tags: [release, changelog, calver, github-app, rulesets, ghcr]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T22:30:00Z }
sources:
  - id: issue
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/112
    title: Issue #112 "Delivery - release app and release workflow like the reference"
  - id: reference
    resource: https://github.com/nova-imperium-game/nova-imperium/blob/aef2f4dd/okf/ops/branching-release.md
    title: nova-imperium, branching and release (read 2026-12-08)
---

# Flow [D]

1. **Release pull request.** Someone with the owner's word starts the
   workflow "Release" by hand on `main` (`workflow_dispatch`). It refuses
   any other branch, a commit whose "CI Gate" is not green and a release
   scope with a row that is not `test` (`cargo xtask release-scope`,
   [acceptance](/requirements/acceptance.md), owner 2026-12-18), and skips
   when `RELEASE_APP_ID` of the environment `release` is empty. As the
   release app it runs `cargo xtask release-prepare`: next version,
   `VERSION`, the new section on top of `CHANGELOG.md`, the consumed
   fragments of `changes/` removed, `cargo xtask check-changes` still green.
   It pushes `release/<version>`, opens the pull request and turns on
   auto-merge: the merge queue lands it like any other pull request (the
   release app has no bypass on `main`). Started again while that pull
   request is still open (fragments landed on `main` meanwhile, or a fix
   for the release pull request's checks), it replaces `release/<version>`
   with a fresh prepare from `main` and reuses the open pull request.
   Two jobs ([token jobs](#token-jobs-d)): `prepare` runs cargo and hands
   the release commit over as a git bundle; `pull-request` checks the
   bundle (one commit, only `VERSION`, `CHANGELOG.md` and `changes/`,
   `VERSION` equal to the version), then makes the token and pushes.
2. **Publish.** The green CI push run of a commit on `main` that changed
   `VERSION` starts the second job: image `ghcr.io/ulb-better-erp/ulb-better-erp:<version>`
   and `:latest`, CycloneDX SBOM and Trivy report (JSON) of that image,
   then as the release app the tag `<version>` on exactly that commit and
   the GitHub release with the changelog section as notes, the image
   reference and both reports attached. An existing tag is never moved.
   Three jobs: `release-app` only reads the release app's slug; `publish` builds the image, SBOM, report and notes (and decides
   the version in the release gate); `release` makes the token and only tags
   and creates the release.

3. **Release gate (issue #592).** Before the image, `cargo xtask
   release-gate` must pass, else the publish job fails: `VERSION` is CalVer
   and nothing else; the merged pull request of the commit came from
   `release/<VERSION>` in this repository and was opened by the release
   app (`release::RELEASE_APP_LOGIN`, `ube-release-app[bot]`, as on release
   pull request 385); the app that `RELEASE_APP_ID` names (its slug, from a
   token that the job `release-app` mints with nothing but `metadata: read`
   and no build code) is that same app; the
   release commit changes only `VERSION`, `CHANGELOG.md` and `changes/`;
   and a green complete mutation run covers it (mutation.yml on the
   parent, or the release pull request's own mutation jobs). The author is
   the pull request's opener from the API, never the actor who merged or
   re-ran something.

# Token jobs [D]

Issue #593: the release app token is never made in a job that runs build
code. A `build.rs` or proc-macro of a dependency (patch and minor updates
merge automatically) runs as the runner user and could keep hooks,
`$GITHUB_ENV` entries or processes that read the token or the private key
later. So:

* the token is made in a job of its own (`pull-request`, `release`, and
  `release-app` for the slug alone) that
  runs only `git`, `gh` and shell; cargo, npm and docker build run in
  `prepare` and `publish`, which hold no token;
* the token has only the permissions of its job: `contents` and
  `pull-requests` write for the release pull request, `contents` write for
  tag and release (`permission-*` inputs);
* nothing is persisted in `.git/config`; the push passes the credential
  through `GIT_CONFIG_*` of that one step;
* the release commit comes from the build job as data and is checked before
  the token exists (`git diff --no-renames`, so a rename cannot hide a
  change).

`cargo xtask workflow-tokens` (CI job "Fragments and OKF log") enforces
this for every workflow, not only this one: each
`actions/create-github-app-token` step sets a non-empty `permission-*`
input; no step of that job runs a build tool or build action (cargo, npm,
make, docker build, scripts, `./` actions, and so on); checkout neither gets
the token nor persists credentials; the token goes into a script only
through `env:`; no job output carries it. Tests:
`crates/xtask/src/workflow_tokens_tests.rs`, and
`every_publishing_step_waits_for_the_release_gate` in
`crates/xtask/tests/workflows.rs` for the job split.

# Version [D]

* CalVer `YY.M.MICRO` without `v`, as the reference; MICRO starts at 1 in
  each month (the reference owner's rule of 2026-12-05). Tags that are not
  versions are ignored. Logic and tests: `crates/xtask/src/release.rs`.
* Changelog in German, newest first, under `# Änderungen`; sections
  Neu, Geändert, Behoben in this order; one item per fragment, sorted by
  file name.
* Every item carries its reason as an indented line `  Warum: ...` from the
  fragment field `warum` (CHG-01, [changelog](/architecture/changelog.md));
  `cargo xtask check-changes` refuses a fragment without it and a
  `CHANGELOG.md` entry without the line.

# Release app and rulesets [D]

* Organisation app on `ulb-better-erp`, installed only on this repository;
  `vars.RELEASE_APP_ID` and `secrets.RELEASE_APP_PRIVATE_KEY` live only in
  the environment `release` (deployment branches `main`, `hotfix/**`); set
  by the owner 2026-12-08.
* Rulesets as import files in `.github/rulesets/` (the owner imports them;
  they hold the numeric ID of the release app, 6120753, which is not a
  secret; given by the owner 2026-12-09):
  * `tags.json`: creating, updating, moving or deleting any tag only by the
    release app;
  * `hotfix-create.json`: creating a `hotfix/**` branch only by the release
    app or a repository admin;
  * `release-create.json`: creating or updating a `release/**` branch only
    by the release app, no admin bypass (issue #592);
  * `hotfix.json`: changes to `hotfix/**` only through a pull request with
    a green "CI Gate", no deletion, no force push, no bypass;
  * `main.json`: unchanged, no bypass for anyone.
* `cargo xtask rulesets` (CI job "Fragments and OKF log") fails on a broken
  file, a bypass on `main` or an actor ID that is neither a number nor the
  placeholder `REPLACE_WITH_RELEASE_APP_ID`. CI passes the repository
  variable `RELEASE_APP_ID` in; with it set, the placeholder and any other
  app than the release app fail, so the files cannot drift from the app.
  Without the variable (fork, local run) the placeholder only warns.

# Checks in CI

* Every pull request: `cargo xtask release-prepare --dry-run` prints the
  section the next release would get (passes without fragments).
* Every pull request and every merge-queue entry: `cargo xtask
  version-change` refuses a change of `VERSION` or `CHANGELOG.md` unless
  the head branch is `release/<VERSION>` of this repository and the
  release app opened the pull request. In the queue, head branch, author
  and the pull request's own files are read live from the API (a group's
  base..HEAD would also hold the entries ahead of it).
* A pull request that changes `VERSION` (the release pull request), also
  in the merge queue: `cargo xtask release-scope` fails while a row of the
  release scope is not `test`, so a gap that lands after the prepare
  blocks the merge instead of a half-published release.
* Tests: `crates/xtask/src/release.rs`, `commands/release_gate.rs`,
  `commands/version_change.rs`; the workflow shape (gate before every
  publishing step, identity token, queue check, creation rulesets for
  `release/**` and `hotfix/**`) in `crates/xtask/tests/workflows.rs`.

# Open

* **[U]** Hotfix releases from `hotfix/**` (tag from the hotfix branch,
  merge back into `main`) are not built; the rulesets already protect the
  branches.
* **[U]** Image signing with cosign, `linux/arm64` image.
