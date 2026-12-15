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
   any other branch and a commit whose "CI Gate" is not green, and skips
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
2. **Publish.** The green CI push run of a commit on `main` that changed
   `VERSION` starts the second job: image `ghcr.io/ulb-better-erp/ulb-better-erp:<version>`
   and `:latest`, CycloneDX SBOM and Trivy report (JSON) of that image,
   then as the release app the tag `<version>` on exactly that commit and
   the GitHub release with the changelog section as notes, the image
   reference and both reports attached. An existing tag is never moved.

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

# Open

* **[U]** Hotfix releases from `hotfix/**` (tag from the hotfix branch,
  merge back into `main`) are not built; the rulesets already protect the
  branches.
* **[U]** Image signing with cosign, `linux/arm64` image.
