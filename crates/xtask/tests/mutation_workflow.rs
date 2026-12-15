//! Rules for the sharded mutation run (`mutation.yml`, #304). A file of its
//! own, so pull requests that add workflow rules to `workflows.rs` do not
//! collide with it.

use std::fs;
use std::path::Path;

/// The jobs of a workflow, as (key, text) of each block under `jobs:`.
fn jobs(text: &str) -> Vec<(String, String)> {
    let mut jobs: Vec<(String, String)> = Vec::new();
    let Some((_, body)) = text.split_once("\njobs:\n") else {
        return jobs;
    };
    for line in body.lines() {
        let key = line.strip_prefix("    ").and_then(|rest| rest.strip_suffix(':'));
        match key {
            Some(key) if !key.starts_with(' ') && !key.contains(' ') => jobs.push((key.to_owned(), String::new())),
            _ => {
                if let Some((_, job)) = jobs.last_mut() {
                    job.push_str(line);
                    job.push('\n');
                }
            }
        }
    }
    jobs
}

/// The number after `flag` (as in `timeout-minutes: 180` or
/// `--shard-timeout-minutes 180`), every occurrence.
fn numbers_after(text: &str, flag: &str) -> Vec<u32> {
    text.match_indices(flag)
        .filter_map(|(at, _)| {
            let rest = text[at + flag.len()..].trim_start_matches([' ', ':']);
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok()
        })
        .collect()
}

/// Whether a job runs cargo-mutants on mutants: as `cargo mutants` or, where
/// `CARGO` must stay set (test selection), as `cargo-mutants mutants`. Only
/// listing files does not count.
fn mutates(job: &str) -> bool {
    let calls = job.matches("cargo mutants ").count() + job.matches("cargo-mutants mutants ").count();
    calls > job.matches("cargo mutants --list-files").count()
}

/// A sharded mutation run is only as fast as its slowest shard. cargo-mutants
/// slices by default, so the mutants of the slow app crate filled the first
/// shards; one ran into its 120-minute timeout and the night failed before
/// the gate (#304). Every sharded call distributes round-robin.
#[test]
fn every_sharded_cargo_mutants_call_distributes_round_robin() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let text = fs::read_to_string(&path).expect("workflow");
        let sharded = text.matches("--shard \"").count() + text.matches("--shard $").count();
        let round_robin = text.matches("--sharding round-robin").count();
        if sharded != round_robin {
            offenders.push(format!(
                "{}: {sharded} sharded cargo mutants calls, {round_robin} with --sharding round-robin",
                path.display()
            ));
        }
    }
    assert_eq!(offenders, Vec::<String>::new());
}

/// The gate fails a shard that used more than three quarters of its job's
/// timeout, while the run is still green (#304). That only works when the
/// gate knows the real timeout: every `cargo xtask mutation-gate` call passes
/// `--shard-timeout-minutes`, equal to the `timeout-minutes` of every job of
/// the same workflow that mutates.
#[test]
fn the_mutation_gate_knows_the_timeout_of_every_mutating_job() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    let mut gated = 0;
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let text = fs::read_to_string(&path).expect("workflow");
        let calls = text.matches("cargo xtask mutation-gate ").count();
        if calls == 0 {
            continue;
        }
        gated += 1;
        let passed = numbers_after(&text, "--shard-timeout-minutes");
        if passed.len() != calls {
            offenders.push(format!(
                "{}: {calls} mutation-gate calls, {} pass --shard-timeout-minutes",
                path.display(),
                passed.len()
            ));
        }
        for (key, job) in jobs(&text) {
            let mutates = mutates(&job);
            if !mutates {
                continue;
            }
            let timeout = numbers_after(&job, "timeout-minutes:");
            if timeout.len() != 1 || passed.iter().any(|minutes| *minutes != timeout[0]) {
                offenders.push(format!(
                    "{}: job {key} has timeout-minutes {timeout:?}, the gate is passed {passed:?}",
                    path.display()
                ));
            }
        }
    }
    assert!(gated > 0, "no workflow calls cargo xtask mutation-gate");
    assert_eq!(offenders, Vec::<String>::new());
}

/// The variable that makes cargo start every test program through a runner.
/// The mutating jobs run on x86-64 Linux (`ubuntu-latest`).
const RUNNER: &str = "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER:";

/// The address-space limit in bytes of a `prlimit --as=N --` runner, if the
/// text sets one.
fn memory_limit(text: &str) -> Option<u64> {
    let (_, rest) = text.split_once(RUNNER)?;
    let line = rest.lines().next()?.trim();
    let bytes = line.strip_prefix("prlimit --as=")?.strip_suffix(" --")?;
    bytes.parse().ok()
}

/// A mutant that loops while it allocates (`i += 1` -> `i *= 1` in a loop
/// that pushes, `percent_decode` in crates/loadtest) grew until the hosted
/// runner starved: four of 24 shards were lost after more than two hours,
/// without a log. Every job that mutates runs each test program with an
/// address-space limit, between 1 and 8 GiB (the runner has 16 GB), set for
/// the job or the whole workflow; such a mutant then aborts within seconds
/// and counts as caught.
#[test]
fn every_mutating_job_limits_the_memory_of_its_test_programs() {
    const GIB: u64 = 1024 * 1024 * 1024;
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    let mut mutating = 0;
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let text = fs::read_to_string(&path).expect("workflow");
        let head = text.split_once("\njobs:\n").map_or(text.as_str(), |(head, _)| head);
        for (key, job) in jobs(&text) {
            let mutates = mutates(&job);
            if !mutates {
                continue;
            }
            mutating += 1;
            let limit = memory_limit(&job).or_else(|| memory_limit(head));
            let runs_on_x86 = job.contains("runs-on: ubuntu-") && !job.contains("-arm");
            if !limit.is_some_and(|bytes| (GIB..=8 * GIB).contains(&bytes)) || !runs_on_x86 {
                offenders.push(format!(
                    "{}: job {key} needs `{RUNNER} prlimit --as=<1 to 8 GiB in bytes> --` on x86-64 ubuntu, has {limit:?}",
                    path.display()
                ));
            }
        }
    }
    assert!(mutating > 0, "no workflow job runs cargo mutants");
    assert_eq!(offenders, Vec::<String>::new());
}

#[test]
fn memory_limit_reads_only_a_prlimit_runner() {
    let text = "env:\n    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER: prlimit --as=4294967296 --\n";
    assert_eq!(memory_limit(text), Some(4_294_967_296));
    assert_eq!(
        memory_limit("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER: valgrind\n"),
        None
    );
    assert_eq!(
        memory_limit("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER: prlimit --as=4G --\n"),
        None
    );
    assert_eq!(
        memory_limit("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER: prlimit --as=1\n"),
        None
    );
    assert_eq!(memory_limit("env: {}\n"), None);
}

/// Hosted runners the organisation gets at once (GitHub Free: 20 concurrent
/// jobs; seen 2026-12-11).
const RUNNER_LIMIT: u32 = 20;

/// A complete mutation run held nearly all runners for hours, so pull
/// requests fell out of the merge queue with `CI_TIMEOUT` (2026-12-11). In
/// every workflow, the jobs that mutate run at most half of the runners at
/// once: a matrix job counts its `max-parallel` (required), any other job 1.
#[test]
fn mutation_runs_leave_half_of_the_runners_to_pull_requests() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    let mut mutating = 0;
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let text = fs::read_to_string(&path).expect("workflow");
        let mut at_once = 0;
        for (key, job) in jobs(&text) {
            let mutates = mutates(&job);
            if !mutates {
                continue;
            }
            mutating += 1;
            if job.contains("matrix:") {
                match numbers_after(&job, "max-parallel:").as_slice() {
                    [cap] => at_once += cap,
                    _ => offenders.push(format!(
                        "{}: matrix job {key} sets no single max-parallel",
                        path.display()
                    )),
                }
            } else {
                at_once += 1;
            }
        }
        if at_once > RUNNER_LIMIT / 2 {
            offenders.push(format!(
                "{}: mutating jobs run {at_once} at once, more than half of {RUNNER_LIMIT} runners",
                path.display()
            ));
        }
    }
    assert!(mutating > 0, "no workflow job runs cargo mutants");
    assert_eq!(offenders, Vec::<String>::new());
}

#[test]
fn jobs_splits_the_blocks_under_jobs() {
    let text =
        "on: push\njobs:\n    one:\n        timeout-minutes: 5\n    two-b:\n        steps:\n            - run: x\n";
    let found = jobs(text);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].0, "one");
    assert_eq!(numbers_after(&found[0].1, "timeout-minutes:"), vec![5]);
    assert_eq!(found[1].0, "two-b");
    assert_eq!(jobs("on: push\n"), Vec::<(String, String)>::new());
}

#[test]
fn mutates_sees_both_spellings_and_not_listing() {
    assert!(mutates("run: cargo mutants --workspace\n"));
    assert!(mutates("run: cargo-mutants mutants --workspace\n"));
    assert!(!mutates("run: cargo mutants --list-files --workspace\n"));
    assert!(!mutates("run: cargo test\n"));
}

/// Test selection per mutant (`cargo xtask mutant-cargo`) trusts a coverage
/// map: what coverage cannot see (code evaluated at compile time, doc tests,
/// a test whose path depends on timing) is only caught by a run without it.
/// Every workflow that selects tests therefore also runs without selection
/// on a schedule at least once a week, and a selecting shard only selects
/// with the map of the same run.
#[test]
fn test_selection_keeps_a_weekly_full_run_without_it() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    let mut selecting = 0;
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let text = fs::read_to_string(&path).expect("workflow");
        if !text.contains("mutant-cargo") {
            continue;
        }
        selecting += 1;
        let crons: Vec<&str> = text
            .lines()
            .filter_map(|line| line.trim().strip_prefix("- cron: "))
            .map(|cron| cron.trim_matches('\''))
            .collect();
        let weekly_full = crons.iter().any(|cron| {
            let weekly = cron
                .split_whitespace()
                .nth(4)
                .is_some_and(|day| day.parse::<u8>().is_ok());
            weekly && text.contains(&format!("github.event.schedule == '{cron}'"))
        });
        if !weekly_full {
            offenders.push(format!(
                "{}: selects tests per mutant, but no weekly cron ({crons:?}) turns the selection off",
                path.display()
            ));
        }
        if !text.contains("MUTANT_SOURCE_ROOT=") {
            offenders.push(format!(
                "{}: the stand-in finds the mutated line only by comparing with the checkout (MUTANT_SOURCE_ROOT)",
                path.display()
            ));
        }
        let coverage = fs::read_to_string(folder.join("../scripts/mutation-coverage.sh")).unwrap_or_default();
        if !text.contains("bash .github/scripts/mutation-coverage.sh") || !coverage.contains("objects+=(--object") {
            offenders.push(format!(
                "{}: coverage of a binary a test starts is only mapped with the binaries as --object",
                path.display()
            ));
        }
        if !text.contains("needs: test-map") || !text.contains("name: mutation-test-map") {
            offenders.push(format!(
                "{}: a selecting shard must use the map of its own run",
                path.display()
            ));
        }
    }
    assert!(selecting > 0, "no workflow selects tests per mutant");
    assert_eq!(offenders, Vec::<String>::new());
}
