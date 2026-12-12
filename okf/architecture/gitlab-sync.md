---
type: Architecture
title: Bundle gitlab-sync
description: GitLab as the store of work items - the configured instance, its health check, groups as department, teams and projects linked to organisation units (#18); work items as GitLab issues synced both ways through outbox and pull (#19); merge requests, pipelines and environments by webhook and fallback (#20); contract tests on recorded answers; closing package (#17).
tags: [architecture, bundle, gitlab, organisation, operator]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-10T07:00:00Z }
sources:
  - id: issue-18
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/18
    title: "gitlab-sync: GitLab connection and group structure"
  - id: issue-19
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/19
    title: "gitlab-sync: Work items stored in GitLab, two-way sync"
  - id: issue-20
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/20
    title: "gitlab-sync: Merge requests, pipelines and environments"
  - id: issue-17
    resource: https://github.com/ulb-better-erp/ulb-better-erp/issues/17
    title: "Bundle gitlab-sync (closing package)"
  - id: gitlab-api
    resource: https://docs.gitlab.com/api/rest/
    title: GitLab REST API v4 (metadata, groups, descendant groups, group projects)
  - id: gitlab-issues-api
    resource: https://docs.gitlab.com/api/issues/
    title: GitLab REST API v4, issues (list project and group issues, new issue, edit issue)
---

# Scope

Bundle 1 of [bundles](/architecture/bundles.md) (GRD-01, GRD-03, GRD-07,
GRD-08, GRD-09, GRD-10, ANF-09).
GitLab is the store of work items (Q1, [open points](/open-points.md));
the platform reads it and, from #19 on, writes through the
[outbox](/architecture/outbox.md). Slice #18 brings the connection, the
operator's health check and the group structure; slice #19 the work items
as GitLab issues, synced both ways; slice #20 their merge requests,
pipelines and environments. All slices are done; #17 closes the bundle
(see "Closing package"). Code: the crate
`crates/bundles/gitlab-sync` (rules, requests, recorded answers) and the
glue `src/bundles/gitlab_sync/` ([repository layout](/ops/bundles.md)).

# Connection [D]

* Settings `GITLAB_URL`, `GITLAB_TOKEN_FILE`, `GITLAB_ROOT_GROUP`: none
  set means no GitLab (state `not_configured`); some set is an error.
  The token is read from its file for every call, never from the
  environment, so a renewed token needs no restart and never reaches a
  log. Production refuses plain `http://`.
* A wrong setting does not stop the start: GitLab may be set up after the
  platform, and the rest of the platform keeps running. The health check
  shows it as `misconfigured`. Reason: unlike the zone settings, nothing
  of the core depends on GitLab.
* Requests: `GET` for reads, `POST`/`PUT` only from the outbox's handlers
  (#19), header `PRIVATE-TOKEN`, query values percent-encoded, no redirect
  followed (it would carry the token elsewhere), timeout 10 s, lists read
  with `per_page=100` along `x-next-page`, at most 100 pages.
* Health, states worst first: `misconfigured`, `failing` (no answer, token
  refused, root group missing), `degraded` (works, but no enterprise
  edition: GRD-03 needs Ultimate for custom fields, epics and custom
  status), `ok`, `not_configured`. It shows URL, root group, version,
  revision, edition and problems; never the token or the token file.

# Groups as the organisation [D]

* GRD-10 orders GitLab like the organisation: the root group is the
  department, its direct subgroups are the teams, a team's projects are
  every project below its group. Deeper subgroups stay part of their team
  (GitLab allows them for ordering projects). A project directly in the
  root group belongs to no team and is shown as a problem, not refused.
* Organisation units ([organisation](/architecture/organisation.md)) are
  linked to these groups one to one, stored in `gitlab_group_links`
  (class V2): first the department's unit to the root group, then units
  strictly below it to team groups; the department's link is removed
  last. A deleted unit loses its link. A link to a group that is no
  longer the department or a team is shown as a problem.
* Linking checks against GitLab as it is now, so it needs GitLab to
  answer (`502` otherwise). The platform does not create or move groups
  in #18; writing to GitLab comes with the outbox handlers of #19.

# Work items in GitLab (#19)

* **[V]** A work item `WI-<n>` is a GitLab issue (GRD-07: also without
  code) in a project of a linked team; it belongs to that team's unit
  (`OwnedType`, so unlinked GitLab names in its history follow #207). The
  platform keeps a read model in `work_items` (class V2): title, state
  (`opened`, `closed`), the GitLab ids, the link, and `sync_state`
  (`pending`, `synced`, `failed`). Everything else (description,
  discussion, merge requests, diffs) is read in GitLab through `web_url`,
  not rebuilt (ANF-09).
* **[V] IDs (#287)**: `WI-<n>` is the platform's own number (the row
  id), never GitLab's per-project `iid`: `#405` exists once per project,
  `WI-405` once in the platform. The GitLab reference (project and `iid`,
  `web_url`) is stored beside it and shown as the link to GitLab. Merge
  requests are matched by project and number together, a webhook only
  reads items of its own project. Tests:
  `per_project_numbers_never_make_two_artifacts_one`, and for every
  artifact type `no_badge_number_is_looked_up_as_a_per_project_number`.
* **[V]** The artifact type `WI` is registered by `gitlab-sync` for now.
  The bundle `work-items` (#21) depends on this one and builds its pages,
  measures and links on the same table; it takes the type over then (one
  `inventory::submit!` moves, the IDs stay).
* **Platform -> GitLab [V]**: `gitlab_sync.items.store` stores a `pending`
  row, an outbox entry `gitlab.issue.create` and the event `created`
  (source `platform`, the account) in one transaction. The handler first
  searches the project for the marker `<!-- ulb:WI-<n> -->` in the
  description (a repeated delivery finds its issue instead of creating a
  second), else creates the issue with the marker; GitLab's answer fills
  the row. `gitlab_sync.items.update` (title, state) needs the issue to
  exist (`409` before), answers `202`, sets `pending` and records
  `gitlab.issue.update`; the handler sends the change, takes GitLab's
  answer and records `updated` for the account when title or state
  differ. GitLab away, busy (429, 5xx) or the token refused: retry; any
  other refusal: the entry fails and the item shows `failed`.
* **GitLab -> platform [D]: polling**, not webhooks: no inbound route, no
  shared secret to manage, deterministic tests. Every minute (job
  `gitlab_sync.pull`, only while GitLab is configured and the bundle is on
  for the instance) and on `gitlab_sync.sync`, the pull reads the issues
  below the root group ordered by `updated_at` from its cursor
  (`gitlab_pull_cursors`, per root group; the outbox never moves it, so a
  change GitLab made in between is not skipped). An issue is matched by
  its GitLab id, else by the marker of a pending item of the same project.
  Unknown issues of a linked team become work items of that team's unit
  (event `created`, source `gitlab`, the author's name, GitLab's time);
  issues of no linked team are skipped. A changed title or state is the
  event `updated`, source `gitlab`, GitLab's `updated_at` as the time and
  `issue/<id>/<updated_at>` as its ID, so a repeated pull stores it once;
  the actor is `system`, since GitLab's issue list does not tell who
  changed it. A time stamp ahead of the clock counts as now. The cursor
  moves only after every issue is stored; a failed pull is repeated whole.
* Reading needs no key: whoever sees the unit in the chart
  (`OrgTree::can_see`, not hidden by a V4 flag) sees its work items and
  their badges. Creating and changing need `gitlab_sync.items.write` on
  the unit. A project must belong to the unit's team in GitLab as it is
  now (checked on create, `422` otherwise, `502` when GitLab is down).
* **[U]** Linking GitLab users to accounts (`external_identities`) needs
  an attribute both sides share; GitLab shows no e-mail to a normal token.
  Open until the sign-in (OIDC) and GitLab share an identity.
* Load: the list of a team's work items is a step of the load test;
  creating is not (each create asks GitLab, which the load run has not).

# Merge requests, pipelines and environments (#20) [D]

* GitLab stays the store; the platform keeps a copy to show:
  `gitlab_merge_requests` (per work item: the merge requests GitLab
  relates to its issue, with the latest pipeline's id, status and link),
  `gitlab_environments` (per project, every environment GitLab lists) and
  `gitlab_refreshes` (when an item's or a project's copy was last tried
  and last read). A failed read keeps the old copy and counts as tried,
  not read. A pipeline the token may not read is left out; it does not
  cost the merge request list.
* A review app belongs to a merge request when its environment is named
  `review/<CI_COMMIT_REF_SLUG of the source branch>` (GitLab's slug: lower
  case, other characters `-`, at most 63, no `-` at the ends), the naming
  GitLab's review-app template uses.
* Webhook `POST /webhooks/gitlab` (merge request, pipeline and deployment
  events): checked against the secret of `GITLAB_WEBHOOK_TOKEN_FILE`
  (header `X-Gitlab-Token`, compared in constant time; no file or a wrong
  token is `404`), answered `204` at once, the refresh runs as the queued
  job `gitlab_sync.refresh`. A merge request event refreshes the items it
  is cached for and the items of its project whose issue number its title
  or description names (`#N`, at most 20); pipeline and deployment events
  refresh the project's environments too.
* Fallback: the job `gitlab_sync.refresh_oldest` reads every minute the
  10 work items and 2 projects tried longest ago (never tried first), so a
  missed webhook or a merge request in another project is seen within
  minutes, without a burst against GitLab. Every try moves a subject to
  the end of the line, so subjects GitLab keeps refusing cannot starve
  the others.
* Webhooks are generic (`src/http/webhooks.rs`): a bundle registers its
  path with `inventory::submit!(Webhook { .. })`; one global middleware,
  before sessions and the request token, serves them: bundle off `404`,
  600 calls a minute per address (`429`), body at most 1 MiB (`413`),
  JSON (`400`). No bundle edits `src/app.rs` or a route file for one.
* Reading: who sees the work item sees its delivery
  (`gitlab_sync.items.delivery`), both doors. No page yet (with #22).

# Commands

`gitlab_sync.health`, `.structure`, `.links.*` and `.sync` need the
root-only key `gitlab_sync.manage`, like the outbox's operator view; REST
and MCP alike ([registry](/architecture/registry.md)).

| Command | REST | What |
|---|---|---|
| `gitlab_sync.health` | `GET /api/gitlab/health` | The health check; console `gitlab:health` (exit 1 unless `ok` or `not_configured`) |
| `gitlab_sync.links.store` (console) | `gitlab:link <unit> <group id>` | Same check as below while GitLab is configured; before that stored unchecked with `--path` (and `--department`), for an instance set up ahead of its GitLab (#35) |
| `gitlab_sync.structure` | `GET /api/gitlab/structure` | Department -> teams -> projects with linked units and problems |
| `gitlab_sync.links.store` | `POST /api/gitlab/links` | Link a unit to the root group or a team group |
| `gitlab_sync.links.destroy` | `DELETE /api/gitlab/links/{link_id}` | Remove a link |
| `gitlab_sync.sync` | `POST /api/gitlab/sync` | Pull GitLab's changes now (also every minute) |
| `gitlab_sync.items.index` | `GET /api/org/units/{org_unit_id}/work-items` | A unit's work items, newest first, 100 per page (`before`) |
| `gitlab_sync.items.show` | `GET /api/work-items/{item_id}` | One work item with its GitLab link |
| `gitlab_sync.items.store` | `POST /api/work-items` | Create a work item in a project of the unit's team (`gitlab_sync.items.write`) |
| `gitlab_sync.items.update` | `PATCH /api/work-items/{item_id}` | Change title or state in GitLab, `202` (`gitlab_sync.items.write`) |
| `gitlab_sync.items.delivery` | `GET /api/work-items/{item_id}/delivery` | Merge requests with pipeline and review app, the project's environments, when read |

No page yet: the operator works through REST, MCP or the console, as for
the outbox (#152). The work items' pages come with the bundle `work-items`
(#22), with their Playwright tests; #19 has no page, so no criterion a
user sees in the browser.

# Tests: no live GitLab in CI

Contract tests replay recorded answers (`crates/bundles/gitlab-sync/recorded/*.json`,
shapes as GitLab's REST API documents them, made-up ids and names): the
crate's tests through a replaying transport, `tests/gitlab_sync.rs` and
`tests/work_items.rs` through a fake HTTP server that serves the same
files and answers `401` to a request without the token of the token file.
A test that needs a work item's number in a request adds that answer
while it runs (sequences keep counting between tests), on a fake of its
own. A new GitLab call adds
its answer to a cassette first. **[U]** The cassettes were written from
the API documentation, not recorded from a running GitLab Ultimate;
re-recording them against the test environment's GitLab (C5 in
[conflicts](/requirements/conflicts.md)) is open.

# Closing package (#17)

How the bundle meets the acceptance criteria every bundle shares
([bundles](/architecture/bundles.md)):

| Criterion | Where it holds |
|---|---|
| All slices closed | #18, #19, #20 (and #287 on IDs) merged |
| The switch blocks an action and a view | Generic over every bundle: `every_switch_blocks_every_command_and_view_of_its_bundle` (all 10 commands, writes and reads, on both doors, tools hidden); beyond commands, the scheduled pull, the refresh jobs and the webhook check the switch (G7) |
| Every command on REST and MCP | Generic: `every_api_route_is_a_command_and_every_command_a_route`, `mcp_lists_every_command_while_all_bundles_are_on`, `every_get_command_answers_alike_on_both_doors`, `every_write_command_refuses_alike_on_both_doors`; every command of the bundle, writes included, with a completeness check in `every_command_of_the_bundle_answers_alike_on_both_doors` (`tests/gitlab_sync_doors.rs`) |
| Abuse potential completed | The section below, G1 to G15; `cargo xtask abuse-tests` checks every named test exists and, since #17, that every bundle crate has its page with this section |
| Information classes | Every table V2 (`check-classes`; `links_are_intranet`, `work_items_and_the_cursor_are_intranet`, `merge_requests_environments_and_refreshes_are_intranet`) |
| Playwright | No page yet: the work items' pages and their browser tests come with the bundle `work-items` (#22) |

# Abuse potential [D]

| # | Risk | Answer | Test |
|---|---|---|---|
| G1 | Someone without the right reads GitLab's structure or relinks units | Root-only key, checked in every command, both doors | `without_the_key_every_command_is_refused` |
| G2 | The token leaks through the health check, a log or an error | Token only in the file and the request header; never in answers, messages or `Debug` | `a_healthy_gitlab_shows_version_and_edition_never_the_token`, `the_token_is_one_line_of_visible_characters`, `the_operator_sees_states_in_snake_case_and_never_the_token_file` |
| G3 | A redirect or plain HTTP carries the token elsewhere | No redirect followed; `https` required in production | `plain_http_only_outside_production` |
| G4 | A unit of another division is linked into the department's GitLab | Team units must lie strictly below the department's unit; one link per unit and per group | `the_department_is_linked_first_then_its_teams_below_it`, `links_are_one_to_one_and_only_to_department_or_team`, `links_follow_the_organisation` |
| G5 | A hostile or broken GitLab makes the platform read without end | At most 100 pages per list, timeout 10 s | `an_endless_list_is_cut_off`, `a_page_that_points_back_ends_the_list` |
| G6 | Mass link changes | Every write command counts against the account's write limit (#237) | `every_write_command_is_limited_per_account_on_both_doors` |
| G7 | The bundle switched off still touches objects | The instance switch refuses before any hook; the scheduled pull checks the switch | `an_instance_switch_refuses_before_the_hook`, `every_switch_blocks_every_command_and_view_of_its_bundle`, `the_scheduled_pull_runs_while_the_bundle_is_on`, `the_refreshes_run_while_the_bundle_is_on`, `the_webhook_exists_only_for_gitlab_with_its_token` |
| G8 | Someone reads or changes another team's or institute's work items | Visibility of the unit first (`404`, also for badges), then `gitlab_sync.items.write` on it (`403`), both doors | `only_writers_of_the_unit_create_and_change_and_only_who_sees_it_reads`, `a_work_item_shows_its_merge_requests_pipelines_and_environments` |
| G9 | A work item is placed in a project of another team, or a unit without GitLab group | Create checks the project against the unit's team in GitLab now | `a_work_item_lives_in_a_project_of_its_team` |
| G10 | A repeated or concurrent delivery creates duplicate issues | Marker in the description, searched before creating; the pull matches the marker too | `a_repeated_delivery_finds_the_issue_instead_of_creating_a_second`, `the_pull_finds_the_platforms_own_issue_by_its_marker` |
| G11 | A hostile GitLab forges history: names with hidden characters, times in the future, endless repeats | Names the log refuses become `system`; times capped at now; one event per change ID | `work_in_gitlab_shows_up_in_the_platform` |
| G12 | Mass creation of issues through the platform | Write commands count against the account's write limit (#237); titles at most 255 characters | `every_write_command_is_limited_per_account_on_both_doors`, `titles_are_trimmed_and_bounded` |
| G13 | A forged webhook call makes the platform read or rewrite copies | Shared secret from a file, constant-time compare, `404` without it; the call only queues a read from GitLab, it never writes its body | `the_webhook_exists_only_for_gitlab_with_its_token`, `without_a_webhook_token_there_is_no_webhook` |
| G14 | Flooding the webhook | 600 calls a minute per address, body at most 1 MiB, at most 20 named issues per event | `webhooks_are_capped_in_size_and_number`, `a_merge_requests_text_names_issues_of_its_project` |
| G15 | The fallback hammers GitLab, or refused items starve the rest | At most 10 items and 2 projects a minute, tried longest ago first; a refused read counts as tried | `the_fallback_reads_the_work_items_read_longest_ago` |
| G16 | REST and MCP differ, so one door checks less or tells more | One command per action, both doors; every command of the bundle has a parity case, writes included; refusals equal on both doors, field errors included | `every_command_of_the_bundle_answers_alike_on_both_doors`, `every_write_command_refuses_alike_on_both_doors` |
