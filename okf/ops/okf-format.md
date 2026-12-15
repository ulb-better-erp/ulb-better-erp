---
type: Policy
title: OKF format version and its check
description: The okf/ bundle follows OKF v0.3; cargo xtask okf-index parses every page's front matter as YAML and fails on anything the spec version does not allow.
tags: [okf, ci, conformance]
status: draft
generated: { by: claude-code/opus-5.5, at: "2026-12-15T08:30:00Z" }
sources:
  - id: spec
    resource: https://github.com/open-knowledge-format/open-knowledge-format/blob/dfef2d1/SPEC.md
    title: Open Knowledge Format v0.3 (checked at dfef2d1, 2026-12-15)
  - id: owner
    resource: owner message in the project thread
    title: Owner, 2026-12-15 07:37 UTC - OKF got an update, the old bundle format is outdated; do we follow it?
---

# Version

**[V]** (after the owner's note of 2026-12-15 that the old format is
outdated) The bundle follows the current OKF.[^owner] It declares `okf_version: "0.3"` in `okf/index.md`, with `title`,
`description` and `license` (§8.1 of the spec).[^spec] The version is
pinned once, in `OKF_VERSION` of `crates/xtask/src/okf_format.rs`; the
check fails when the root declares another one. Moving to a newer OKF
means: read its "Changes" section, change the constant and the rules, and
migrate the pages in the same pull request.

# What the check enforces

`cargo xtask okf-index` (CI job "Fragments and OKF log", step "OKF
directory indexes generated from the pages") runs `okf_format::check`
before it compares the indexes ([OKF index](okf-index.md)). For every
tracked `.md` file below `okf/`, outside dot-paths:

* Front matter parses as YAML 1.2 (`yaml-rust2`): duplicate keys and an
  unquoted `: ` inside a value fail. The old line reader of
  `crate::frontmatter` let both through.
* `index.md` and `log.md` below the root have no front matter; the root
  `index.md` has the bundle metadata above.
* Every other page has a non-empty `type` and only keys of the spec, `x-`
  keys, or keys declared in `EXTENSIONS` with their reason (today the log
  entries' `date`, `kind`, `issues`, `recurring`). **[V]** A new own key is
  named `x-ulb-<name>` or added there on purpose.
* `tags` is a list of strings; `status` is `draft`, `stable` or
  `deprecated`; `superseded_by` only with `deprecated`.
* `generated` and `verified` events name an actor (`<producer>/<version>`
  or `<scheme>:<id>`, `human:` for a person) and an RFC 3339 time with
  offset or a full date; the same for `stale_after`, `usage_window` and
  `sources[].last_modified`.
* Every `sources` entry has a `resource` (a URL, a path, or a descriptor
  with spaces such as "owner message in the project thread"), ids are
  unique, a `usage_count` has its `usage_window`.
* Path fields and body links that name a file of the bundle resolve: a
  value with a leading `/` from `okf/`, any other from the file's own
  directory (v0.3 dropped the v0.2 rule that bare paths resolve from the
  root). Nothing points outside `okf/`. Code spans and fenced blocks are
  skipped.
* Every footnote `[^label]` is the `id` of a `sources` entry (per-claim
  attribution, §5.1).

The spec itself is more lenient for consumers (broken links, unknown
keys and missing families never make a bundle non-conformant); we hold
our own bundle, as its producer, to the strict form so drift fails in CI.

# Not covered

Attested computations (§10) have no page here yet; the check only
resolves their path fields. Log entries stay one file per entry
(type `log-entry`) instead of one `log.md` (§9 allows both).
