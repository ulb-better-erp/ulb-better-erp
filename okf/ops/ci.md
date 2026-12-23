---
type: Policy
title: CI, gates and ratchets
description: The CI jobs, the required CI Gate, coverage and mutation floors, what runs when, and the repository settings only the owner sets.
tags: [ci, gates, mutation, ratchets, security]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:30:00Z }
---

# The CI Gate

* **[V]** `.github/workflows/ci.yml`, job **CI Gate**, is the one required
  check (as in the reference). It passes only when every job succeeded, or
  was skipped because the change touches documentation only (`okf/`,
  `changes/`, top-level Markdown, issue and PR templates). Mutation runs in the merge queue on the changed lines only, and every night in full ([way of working](/ops/way-of-working.md)).
* Jobs:

| Job | Checks |
|---|---|
| Detect changes | scope of the change; a branch that does not contain its base fails first (reference #431); on a pull request the base of every diff is the first parent of the merge commit, not the event's `base.sha`, which is stale when main moved before the checkout |
| Fragments and OKF log | `cargo xtask check-changes`, `cargo xtask check-log`, `cargo xtask rulesets`, `cargo xtask workflow-tokens` (an app token is scoped and never made in a job that runs build code, [release](/ops/release.md#token-jobs-d)) and a release dry run ([release](/ops/release.md)), `cargo xtask check-classes` (every `#[model]` has `impl Classified` in its crate); `cargo xtask check-migrations` (MIG-01 to MIG-04, [migrations](/ops/migrations.md)); `cargo xtask conflict-markers` on every tracked file (markers left by a merge in Markdown, JSON, YAML, TOML, which no compiler sees; a `=======` line counts only next to a `<<<<<<<`/`>>>>>>>` line, since Markdown uses it for headings); `cargo xtask abuse-tests` on every tracked OKF page (an "Abuse potential" section has no "To be completed" left, and every backticked name in the `Test` column of its tables is a function in a tracked Rust file or a tracked path, or the row says `Open, #N`; every bundle crate has `okf/architecture/<key>.md` with that section; [core](/architecture/core.md)); `cargo xtask npm-deps` on every tracked `package.json` (each dependency is imported, run by a script, a peer of a direct dependency per the lock file, or an `@types/` package of one of those or of a `tsconfig` `types` entry; each override is in the lock file); `cargo xtask okf-index` (every directory `index.md` is the generated fixed text and every page has title and description, [OKF index](/ops/okf-index.md)); `cargo xtask requirement-trace` (every requirement ID of the OKF has one row in the [trace](/requirements/trace.md) naming an issue or an existing OKF page, and no row an unknown ID); `cargo xtask requirement-tests` (every acceptance criterion of release 1 is named by an end-to-end or feature test with its tag and the fingerprint of its wording, `@ID.n:xxxx` in a Playwright title or `_req_id_nn_n_xxxx` at the end of a Rust test name, one tag per test, gaps and deferred rows have none; `--tags` prints the current tags; with `--log` of the commit subjects it warns about gap rows of an issue that already has a squash-merged pull request, and it prints the requirement coverage per group and in total, the metric of [acceptance](/requirements/acceptance.md); `--closed` (a gap naming a closed issue fails) joins the CI step once #635 has replaced BRD-01's row); `cargo xtask extension-points` (every `inventory::collect!` type is registered outside the tests or waits in `extension-points.txt` with its reason); `cargo xtask central-lists` on pull requests ([central lists](/architecture/patterns/central-lists.md)); `cargo xtask shared-files` on pull requests: no edit that grows a file that more than 5 of the last 40 merges edited, unless `shared-files.txt` lists it; a new line there needs `owner-review` ([no new shared lists](/architecture/patterns/shared-files.md)); `cargo xtask recurring-done` on pull requests: the branch `claude/recurring-<task>` adds its done record ([recurring tasks](/ops/recurring.md)); `cargo xtask log-append-only`: no `okf/log/` entry changed or removed, the generated `okf/log/index.md` exempt; fragment or label `kein-changelog` when `src/`, `resources/`, `database/` or `crates/bundles/` change (in the merge queue the labels are read from the pull request named in the queue branch); `cargo xtask pr-rules` on pull requests: no closing keyword before an issue number ("Part of #N"), `okf/` not together with code, the first commit at most 24 hours old unless auto-merge is on, a warning above 1,500 changed lines (lock files, `okf/`, `tests/fixtures/` not counted), removed lines of a test file only with the trailer `Test-change-approved-by: opus-review`; `cargo xtask requirements`: every `okf/requirements/<group>/<ID>.md` names its issue in `x-ulb-issue`, no two share one, no status in the file, and every issue labelled `anforderung` links its file in the first paragraph and has one `system:` label ([way of working](/ops/way-of-working.md)) |
| Rust lint and tests | `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings` and again for the V3 build (`--features zone-v3`); `cargo xtask zone-deps` on `cargo metadata`: the N build reaches no crate marked `[package.metadata.ulb] zone = "v3"` ([zones](/architecture/zones.md)); `cargo llvm-cov --workspace` (the tests, instrumented) plus `tests/zones_v3.rs` in the V3 build, one merged report, and `cargo test --doc` against PostgreSQL 18, then `cargo xtask coverage-gate`; `cargo xtask mutation-files`: every Rust file is listed by `cargo mutants --list-files` or excluded by a glob with its reason |
| Frontend | `npm run types:check`, `npm test` (Vite+ unit tests), `npm run check` (Vite Plus lint and format), `npm run build`, JavaScript and CSS gzip budget of `budgets.json` with ratchet against the base (`resources/js/build/web-size.ts`, DS-PERF-01), `npm audit --audit-level=high`, `cargo xtask npm-licenses`: every npm production dependency (not `dev` in `package-lock.json`, optional ones included) meets the licence `allow` list of `deny.toml` or an exception with its reason in `npm-licenses.txt`; an exception no package uses fails |
| E2E (Playwright) | the built app on a fresh database (two `migrate:safe` at once, a third finds nothing, MIG-05/06); `e2e/tests/` on desktop and phone; no script errors, no request to a foreign host; the scenarios again without a browser (headless host, [headless](/ai-control/headless.md)); the click-path walk on a fresh database with `demo:seed`, budgets in `e2e/clickpath-budgets.json` that only tighten ([UX standards](/ai-control/ux-standards.md)); then the V3 build (`--features zone-v3`) on a fresh database with `ZONE=v3`, which runs only `e2e/tests/*.v3.ts` (zone band behind the second factor, #122) |
| Requirement results | after "Rust lint and tests" and "E2E (Playwright)": `cargo xtask requirement-results` reads the libtest output of the Rust tests and the Playwright JSON reports of the N and V3 runs; every `test` criterion needs a test with its current tag that ran green, a red tagged test fails ([acceptance](/requirements/acceptance.md)) |
| Migrations (upgrade from the last release) | MIG-05: the binary of the newest CalVer tag migrates and seeds a database, this code's `migrate:safe` upgrades it, a second run finds nothing, seed again, `/up` answers; a notice and nothing else while there is no tag ([migrations](/ops/migrations.md)) |
| Mutation (changed lines) | merge queue only: `cargo mutants --in-diff` on the Rust lines of the merge group (without `src/zones/`) with the nightly's test selection per mutant; job `mutation-map` (15 minutes) makes the test map of the merge group and sets one shard per 12 mutants, at most 8, then the shards (40 minutes) run with `.github/scripts/mutation-select.sh`, the setup the nightly shares; a missed mutant fails the entry, a timeout does not (`cargo xtask mutants-exit --missed-fails`) |
| Image build | one job per zone (N, and V3 with `--build-arg FEATURES=zone-v3`), side by side: Buildx build of the scratch image, then at once `cargo xtask image-check` (CLI entry point, non-root, health check, size budget in `budgets.json`, a warning below 300 kB of room); hands the image to "Image" |
| Image | needs "Image build"; hadolint, no shell in the image, Trivy on image and repository, CycloneDX SBOM as artifact, for the zone V3 image the same no-shell and Trivy checks (the SBOM covers the N image), `cargo xtask compose-limits`, `cargo xtask compose-zones` and `cargo xtask compose-secrets` on the configuration with both zones, `cargo xtask compose-hardening` on every Compose file in every profile, Compose smoke (minimal, demo twice, each with the live smoke through the proxy), zone V3 smoke: N's network reaches nothing of V3, a forged `X-Forwarded-For` gets `403` through the proxy and at the app ([image and Compose](/ops/docker.md)) |
| Merge conflicts | pull requests only: `cargo xtask conflicts`, pairwise with the other open pull requests ([merge conflicts](/ops/merge-conflicts.md)) |
| Secrets and dependencies | gitleaks on the PR's own commits (whole history on push), `cargo deny check advisories bans sources licenses`; **[D]** licence policy (#183): only permissive licences in `[licenses] allow` of `deny.toml` (public repository under MIT, the image ships the binary), copyleft only as an exception with its reason (`[[licenses.exceptions]]` for crates, `npm-licenses.txt` for npm) |

* Separate workflows: `codeql.yml` (Rust, TypeScript, Actions;
  `security-extended`; on pull requests and the queue while the ruleset's code scanning rule needs it, and every night), `mutation.yml` (the daily full run: every
  night on `main` at 23:13 UTC (21:23 until 2026-12-16), with CodeQL, or
  started by hand; a release needs it green on its commit), `dependencies.yml` (**[D]** every
  advisory check of the CI (`cargo deny`, `npm audit`, Trivy on the lock
  files) on `main` every day at 05:17 UTC, so a crate or npm package yanked
  or flagged while `main` does not change is found before work starts;
  `crates/xtask/tests/daily_advisories.rs` fails when `ci.yml` runs an
  advisory tool that the daily run lacks; a red run opens or updates the
  issue "Dependency check failed on main" with the label `blocks-ci`, and
  `cargo xtask queue` reads it as a nightly; found 2026-12-08 when the
  yanked serde 1.0.229 turned every pull request red at once, again
  2026-12-22 with an advisory on es-toolkit (npm, #1030); a second
  job checks that Renovate runs, see the owner settings below).

# A red main goes first [D]

* When `main` is red for a reason outside the pull requests (a yanked
  crate, an advisory, a broken action), every merge-queue entry fails the
  same way. The pull request that fixes `main` carries the label
  `blocks-ci`, and only that one; remove the label if it stops being the fix.
* The first job of the CI ("Detect changes") fails every other merge-queue
  entry within seconds while an open, non-draft pull request labelled
  `blocks-ci` exists. The queue drops those entries and the fix reaches the
  front. Re-queue the dropped ones after the fix has landed (the queue tool
  lists them as ready to merge). Test:
  `the_merge_queue_lets_a_blocks_ci_fix_go_first`.
* Found 2026-12-08: serde 1.0.229 was yanked at 23:02 UTC; the fix waited
  behind every entry, each failing after its full 15-minute CI.

# Fast iteration: no mutation on pull requests

* **[E]** Since 2026-12-16 ([way of working](/ops/way-of-working.md)):
  pull requests and pushes to `main` run no mutation tests, the merge queue
  only the changed lines, the daily full run all of them, and a release
  needs that run green on its commit; the release pull request no longer
  runs its own. Before: pull requests, the merge queue and pushes to `main`
  ran no mutation tests; the heavy tests ran on the release pull request (owner,
  2026-12-08 18:15 UTC) and every night on `main` as the safety net, so
  errors surface before the release pull request (owner, 18:28 UTC). A red
  night opens or updates one issue (label `blocks-ci`), fixed first. Reason given by the owner: in the reference
  project the mutation runs took up to about 3 hours of waiting and blocked
  fast iteration; reworking afterwards is preferred to waiting.
* **[E]** The release pull request runs the mutation setup of the reference
  (nova-imperium `mutation.yml`, read 2026-12-08) (owner, 18:19 UTC).
  **[V]** Port to Rust:
  * Taken over: complete run in parallel shards (sized by the mutant count since 2026-12-18, see below), a gate job that merges
    the shard reports and checks the total score (break below 80 %) and
    every per-file floor of `mutation-floors.txt`; the merged report kept
    30 days as artifact `mutation-report`, the source for raising floors;
    "Run workflow" runs the same complete run on any branch.
  * A shard passes on the cargo-mutants exit codes 0, 2 (missed) and 3
    (timeouts); the gate judges those mutants. Every `cargo mutants` call
    ends in `|| cargo xtask mutants-exit $?`, checked by the test
    `every_cargo_mutants_call_ends_in_mutants_exit` in
    `crates/xtask/tests/workflows.rs` (#234: a timeout failed the night
    before the gate).
  * Every test program of a mutating job runs with at most 4 GiB of
    address space (`CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER: prlimit
    --as=4294967296 --` in `mutation.yml`): a mutant that loops while it
    allocates aborts within seconds and counts as caught, instead of
    starving the hosted runner until it is lost without a log (four of 24
    shards on 2026-12-11). Test
    `every_mutating_job_limits_the_memory_of_its_test_programs` in
    `crates/xtask/tests/mutation_workflow.rs`. Locally, run cargo mutants
    with the same variable.
  * Changed for Rust: cargo-mutants instead of Stryker; its own
    `--shard k/n` split instead of the reference's weighted, stable shard
    plan (scripts/mutation-shards.ts), its caches and weights, and the
    re-run of static mutants, which are Stryker-specific; the reference's
    release pull request runs no mutation job (#387 there), here it does.
    Taken over as well: the nightly run and its two issues (floor missed,
    run failed before the gate).
  * Culprit search (`night-culprit.yml`, `cargo xtask night-culprit`,
    port of the reference's #655): after a red scheduled run of
    `mutation.yml` on `main`, the commits since the last green night are
    halved; each step mutates only the files the gate named and checks
    them against `mutation-floors.txt` of that commit; one issue (marker
    `<!-- night-culprit -->`, label `blocks-ci`) names the pull request. It
    only reads and reports. Changed for Rust: the reference re-runs the
    failed unit and E2E tests; here the night runs mutation tests, so the
    steps re-run mutation on the named files.
  * Shard time (#304, 2026-12-10): cargo-mutants slices by default, so the
    mutants of the app crate (about 130 s each) filled shards 0 to 2; shard 0
    took 116 of 120 minutes one night and was cancelled the next, before the
    gate. Since then 24 shards distribute `--sharding round-robin`, mutate
    with `CARGO_INCREMENTAL=1` and have 180 minutes; the gate fails a shard
    report above 75 % of that (`--shard-timeout-minutes`, a night before a
    shard is cut off). Checks: `every_sharded_cargo_mutants_call_distributes_round_robin`
    and `the_mutation_gate_knows_the_timeout_of_every_mutating_job` in
    `crates/xtask/tests/mutation_workflow.rs`. About 20 jobs run at once
    (seen 2026-12-11); the others wait, which costs wall time, not shard time.
  * **[V]** Runners for pull requests (2026-12-11): a complete run held
    nearly all of the organisation's 20 runners for hours, so pull requests
    fell out of the merge queue (CI_TIMEOUT). The shard matrix has
    `max-parallel: 9`; with the zone V3 job a run uses at most half of the
    runners. The run then takes about six hours, so the night starts at
    21:23 UTC and ends before the working day. Test
    `mutation_runs_leave_half_of_the_runners_to_pull_requests` in
    `crates/xtask/tests/mutation_workflow.rs`; the shard time gate is
    unchanged (a waiting shard does not count).
  * 32 shards (2026-12-11): with the test suite grown (baseline test 92 s in
    the morning, 129 s in the afternoon) the 24 shards of a run by hand took
    up to 145 minutes, above the gate's 135; the gate asked for more shards
    as designed. 32 shards bring a shard to about 110 minutes.
    First balanced run (2026-12-11, by hand): shards took 50 to 102
    minutes, 20 ran at once, the rest waited; one shard lost its hosted
    runner after 101 minutes. Since then `mutation-rerun.yml` re-runs the
    failed jobs of a red run on `main` once, only when every failed job
    has GitHub's annotation for a lost runner (`cargo xtask runner-lost`,
    tests in `crates/xtask/src/runner_lost.rs`); any other failure stays
    red.
  * **[V]** Test selection per mutant (2026-12-14): the night of
    2026-12-14 had 7,264 mutants and its shards ran into the 180-minute
    timeout. Measured: a mutant of the app crate cost about 60 s build
    (all ~75 test programs relinked) plus up to 135 s test; 71 % of all
    mutants are executed by one test program only. The job `test-map`
    runs every test program once with coverage (`cargo llvm-cov show-env`,
    one profile folder per executable) and writes which functions each
    executes (`cargo xtask test-map`). The shards start `cargo-mutants
    mutants` with `CARGO` set to `cargo xtask mutant-cargo`, which finds
    the mutated line by cargo-mutants' marker and restricts `cargo test` to
    the programs that execute the enclosing function (`--lib`, `--bin`,
    `--test`); a program that failed or left no profile runs for every
    mutant of its package. Every mutant is still tested every night; only
    programs that cannot notice it are left out, so build and test shrink
    together. `test-map` checks this against the list of mutants (#758,
    PR 1033, `crates/xtask/src/mutation/covered.rs`), here and in the merge
    queue: it fails when tests execute a mutant's function but none of its
    own package does (the shards never start those; add a unit test there),
    or when no program left coverage, and names the functions no test
    executes. "0s test" at a missed mutant of a small crate is rounding:
    its unit tests ran. Not seen by coverage: code evaluated at compile time and doc
    tests; for those, Saturday night (`'13 23 * * 6'`, `'23 21 * * 6'` until 2026-12-16) and a run with
    `full` test without selection, in 64 shards; selected nights use 24.
    First selected run (2026-12-15, by hand, 16 shards): test map 7
    minutes (88 test programs, none incomplete); about 470 mutants per
    shard in 111 to 132 minutes (17 s per mutant, before 47 s), so 24
    shards keep a shard near 90 minutes, below the gate's 135.
    First release run with selection (2026-12-15): 63 files below their
    floor, because the stand-in took the first file that contained the
    marker text, and `crates/xtask/src/mutation/select.rs` names it: those
    mutants ran against no test. Since then the mutated file is the one
    marked file that differs from the checkout (`MUTANT_SOURCE_ROOT`);
    test `find_mutation_ignores_files_that_only_mention_the_marker`. The
    run time above was measured with that fault and is re-measured.
    Second release run: four files still had mutants that ran against no
    test: a constant (`16 * 1024`, evaluated at compile time), the body of
    a `#[seeder]` function (the macro hides it from coverage), a module
    under `#[path = "../database/..."]` (path with `..`) and the binary
    `crates/loadtest/src/main.rs`, which a test starts as a process. Since
    then the map also lists every function coverage knows (`code` lines,
    executed or not); a mutated line in none of them runs every program
    (13 of 2,676 app mutants); paths are normalized; and every binary of
    the build is passed to `llvm-cov export` as `--object`. Tests
    `a_line_coverage_does_not_know_runs_every_program`,
    `normalize_resolves_dot_steps`. Checked
    by `select_never_drops_a_program_that_executes_the_mutated_line`
    (`crates/xtask/src/mutation/select.rs`) and
    `test_selection_keeps_a_weekly_full_run_without_it`
    (`crates/xtask/tests/mutation_workflow.rs`).
    Not chosen: random subsets (a lowered file is found only by chance,
    and the per-file floors judge samples) and skipping unchanged mutants
    (a mutant may only be skipped when nothing its tests execute changed;
    the app's test programs execute central files that change daily, so
    only 1 to 11 % of the test time of 2026-12-11 to 2026-12-14 could
    have been skipped, 0 % with `Cargo.lock` in the key).
  * **[V]** Shards sized by the mutant count (#758, 2026-12-18): the
    night of 2026-12-18 was cancelled, shard 9 of 24 (416 mutants) ran
    into its 180 minutes. The 24 shard logs: 22 mutants loop forever and
    each held cargo-mutants' automatic timeout (5 x baseline, 1,221 s);
    without them a mutant cost 10 to 21 s, setup and baseline 7 to 11
    minutes. Since then job `test-map` lists the mutants
    (`.github/scripts/mutation-shards.sh`) and `cargo xtask
    mutation-shards` makes one shard per 165 mutants with selection, per
    60 without (Saturday; measured 2026-12-20: about 80 s per mutant, at
    most 98 minutes per shard), more than 256 fails. Every
    mutating call passes `--timeout 600`. Model in
    `crates/xtask/src/mutation/shards.rs`, checked by
    `every_plan_stays_below_the_gate_share_of_the_shard_timeout`: setup
    12 minutes + mutants at the slowest rate + 3 hangs stay below the
    gate's 75 %. A growing workspace gets more shards; a slower test
    suite shows in the gate's 75 % check. Look for the slow test program
    first (the coverage run logs the seconds of each), then lower
    `per_shard`. On 2026-12-21 (#663) three shards were above the gate:
    a mutant cost up to 32 s after 21 s three days before, and three
    tests that each walked the whole registry took 301 s of every
    complete test run (measured locally). Such a walk is split into
    parts that run side by side (`tests/parts/mod.rs`; tests
    `every_part_of_the_field_walk_is_a_test`,
    `every_part_of_the_pair_walk_is_a_test` and
    `every_part_of_the_type_walk_is_a_test`), then 86 s; a shard went from
    250 to 165 mutants. Scheduled nights share one concurrency group, so
    Sunday waits for the day-long Saturday run instead of taking 9 more
    runners. Tests `every_mutating_call_bounds_the_time_of_a_hanging_mutant`
    (`crates/xtask/tests/mutation_timeouts.rs`),
    `no_workflow_takes_a_cancelled_job_for_a_passed_one` and
    `no_step_output_hides_a_failing_command`
    (`crates/xtask/tests/failed_or_cancelled.rs`): a job cut off by its
    timeout ends as cancelled, and the issue job now opens on it.
* **[V]** In place of mutation on pull requests, a cheap deterministic gate
  (one instrumented test build, no extra compile): `cargo xtask
  coverage-gate` fails a pull request when a Rust file it adds or changes
  has less than **80 %** of its lines covered (listed exceptions in
  `coverage-floors.txt`), or when the workspace falls below its `TOTAL`
  floor. `cargo xtask ratchet` fails when a pull request lowers
  a line of `coverage-floors.txt` or `mutation-floors.txt`, unless it has
  the label `owner-review`. Labels are read live from the API (step
  "Labels of the pull request, read live"), never from the event payload:
  the payload is frozen at the start of a run and a `merge_group` event has
  none (test `no_workflow_reads_labels_from_the_event_payload`). For `coverage-floors.txt` the ratchet is
  strict [D]: a path without a line has the default floor (80 %), so a
  new line below it is a lowering, and removing a line below it is a
  raise. `mutation-floors.txt` holds measured baselines: there only
  existing lines must not drop.
* **[D]** A file that holds nothing but `#[model]` structs is exempt from
  the coverage gate and from its `TOTAL`, without a line in
  `coverage-floors.txt`. llvm-cov counts the macro expansion (closures in
  the generated `refresh`/`update_values` and the `Model::META` timestamp
  entries), which no successful call runs: `src/org/models.rs` stayed at
  8.3 % with a round-trip test of every model. `coverage::is_model_only`
  verifies the source (only comments, `use`, `#[model]`/`#[default]`/
  `#[serde]` attributes, `pub struct` headers and `pub` fields), so the
  exemption cannot cover a file with logic, and a manual exception needs
  the owner. Each model still needs its round-trip test
  ([Testing](/ops/testing.md)).
* **[D]** The same holds for a thin wrapper at a wrapper path (a module
  in `crates/xtask/src/commands/` or a `shell.rs`; `coverage::is_thin_wrapper`):
  at most 30 code lines and no `if`, `else`, `match`, `for`, `while`,
  `loop` or `unsafe` (`impl Trait for Type` is no loop), so only straight calls into tested code. A wrapper
  that grows a branch loses the exemption by itself; a short handler in
  `src/` keeps its floor, because straight code can still be wrong. Pattern lines such
  as `**/shell.rs 0` were rejected: they would also exempt a future file
  with real logic.
* **[V]** Red team: line coverage shows that code ran, not that a test
  checks its result; an assertion-free test passes the gate. Mitigations:
  the code-review skill checks assertions in review; the nightly complete mutation
  run on `main` finds weak tests within a day, the release pull request
  before a release, and
  the fixes land through pull requests into `main` (owner: rework after).
  Branch coverage (reference: 85 %) needs a nightly Rust toolchain and is
  left out.

# Quality limits

* **[V]** Crates of this repository (`crates/*`) use the workspace lints:
  clippy `all` denied, `pedantic` warned (and so failing under
  `-D warnings`), cognitive complexity ≤ 10 and functions ≤ 50 lines
  (`clippy.toml`, mirroring the ESLint limits of the reference),
  `unwrap_used` denied outside tests, `unsafe_code` forbidden.
* **[V]** The application crate at the root keeps the skeleton's clippy
  defaults until its first own code; then it moves to the workspace lints.

# Mutation floors

* **[V]** cargo-mutants replaces Stryker. Score of a file = caught /
  (caught + missed + timeout); unviable mutants do not count.
* **[V]** Floors per file in `mutation-floors.txt`: a file not listed must
  reach **80 %**; a security file gets a line with **90 %**; no file is
  asked for more than **95 %** (reference #338). Floors are raised from the
  report of the complete run of a release pull request, never lowered by
  hand (`cargo xtask ratchet`); a raise of a floor
  only by the owner with the label `owner-review`.
* **[V]** Excluded from mutation (`.cargo/mutants.toml`): entry points
  (`src/main.rs`, `crates/xtask/src/main.rs`, `build.rs`) and named
  equivalent mutants, each with its reason.
* State 2026-12-08: `ulb-core` and `xtask`, 93 mutants, 92 caught,
  1 unviable, 0 missed. The skeleton's example and configuration files
  (`src/config/cors.rs`, `src/console/`, `src/http/middleware/`,
  `src/listeners/mod.rs`, `src/routes/channels.rs`) have no tests; they
  are listed in `mutation-floors.txt` at their measured 0 % as a baseline
  **[V]**, raised when they get tests or are replaced.

# Ratchets and budgets

* **[V]** Same rule as the reference: a ratchet file lists today's findings;
  a new finding fails, a removed one is taken off in the same PR; only the
  owner raises a line (`owner-review`). No ratchet file exists yet: the
  code base starts clean, so every check starts as a hard error.

# Repository settings the owner sets

Claude cannot write rulesets or repository settings (the GitHub API path is
refused for it, 2026-12-08). The rules themselves are in
[Rulesets](/ops/rulesets.md). To do in GitHub, by the owner:

1. Create the ruleset `main` from `.github/rulesets/main.json`
   (Settings → Rules → Rulesets → Import a ruleset): no deletion, no force
   push, linear history, required check **CI Gate** (GitHub Actions), merge
   queue with squash. The CodeQL results rule (errors, security high or
   higher) was dropped by the owner on 2026-12-18 (PR 757). Taken
   from nova-imperium's ruleset `main` (read 2026-12-08); left out: Copilot
   code review and Code Quality (review runs with the code-review skill).
   The repository moved to the organisation `ulb-better-erp` for the merge
   queue (owner, 2026-12-08). "Require branches to be up to date" is off:
   the queue tests every PR against the current `main`. Import it after this
   scaffold is merged: before, `main` has no workflow that reports CI Gate
   or CodeQL, and every PR would wait forever. Open PRs must merge `main`
   once to get the workflows.
2. Allow auto-merge.
3. Install the Renovate app on the repository. Not done until at least
   2026-12-11: the dependency review found no Renovate pull request and no
   Dependency Dashboard ever. Since then the job "Renovate runs" of
   `dependencies.yml` (`cargo xtask renovate-alive`) fails every day while
   the dashboard is missing or older than 7 days and opens the issue
   "Renovate does not run on the repository" (labels `frage-owner`,
   `infrastructure`).
4. Enable Dependabot alerts and secret scanning (public repository).

# Open

* **[U]** Check "Sources of decisions" (every PR names an issue with a
  `Geklärt` comment) is not built yet.
* **[U]** The coverage gate with branches (cargo-llvm-cov 85 % branches)
  is not built yet. The load test smoke runs in the E2E job
  ([load test](/ops/load-test.md)). The
  accessibility check (axe-core) runs in the E2E job since the shell
  (`e2e/tests/shell.spec.ts`).
* **[V]** Security zones ([zones](/architecture/zones.md)): once the first
  V3-only bundle exists, a job builds and tests both zones (default = N,
  `--features zone-v3`), a check fails when the dependency tree of the N
  build (`cargo tree`) contains a V3 bundle crate, and the stack smoke test
  proves that zone N cannot reach the stores of zone V3. Next to it, an
  xtask check that every model, DocType and field declares its information
  class (V1 to V4), V3 definitions are refused by the N build and V4
  definitions everywhere. Built for models: `cargo xtask check-classes`
  (#6); the zone jobs and the DocType file check are not built yet.
* **[U]** CI time budget (reference: about 5 minutes per PR) is not
  measured yet; the Laravel build is the expected long pole.
