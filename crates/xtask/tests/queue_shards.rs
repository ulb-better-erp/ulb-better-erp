//! The shards of the merge queue's mutation run
//! (`.github/scripts/mutation-queue-shards.sh`, ci.yml jobs mutation-map and
//! mutation). On 2026-12-20 an entry with 136 mutants ran 17 per shard,
//! because the shard count was capped at 8 while a shard took any number of
//! mutants; one shard was cut off at its 35-minute timeout and the entry
//! failed (#667, #748). Now a shard takes at most `PER_SHARD` mutants, at
//! most `MAX_SHARDS` shards run (one wave on the job's `max-parallel`
//! runners), and the slices beyond them are left to the nightly. The tests
//! tie those numbers to the measured cost and the job's timeout, and run the
//! script on a planted mutant list. A file of its own, so pull requests that
//! add workflow rules to `workflows.rs` do not collide with it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SCRIPT: &str = ".github/scripts/mutation-queue-shards.sh";

/// Seconds one mutant costs in a queue shard, with test selection and the
/// shard's first build spread over its mutants: 17 mutants in 21 to 34
/// minutes on 2026-12-20 (run 50672697093), 120 rounded up.
const SECONDS_PER_MUTANT: u32 = 120;
/// Minutes before the first mutant: runner, checkout, cache, test selection
/// (under 1 minute measured), and the first build of the scratch copy.
const SETUP_MINUTES: u32 = 6;
/// The gate's share of a shard's timeout (crates/xtask/src/mutation.rs).
const SHARE: f64 = 0.75;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The value of `NAME=<digits>` at the start of a line.
fn assigned(text: &str, name: &str) -> Option<u32> {
    text.lines()
        .find_map(|line| line.strip_prefix(&format!("{name}=")))
        .and_then(|value| value.parse().ok())
}

/// The block of the job `key` under `jobs:` (up to the next job).
fn job(text: &str, key: &str) -> String {
    let start = text
        .find(&format!("\n    {key}:\n"))
        .unwrap_or_else(|| panic!("job {key}"))
        + 1;
    let mut lines = text[start..].lines();
    let mut block = format!("{}\n", lines.next().unwrap_or_default());
    for line in lines {
        let next_job = line.starts_with("    ") && !line.starts_with("     ");
        if next_job {
            break;
        }
        block.push_str(line);
        block.push('\n');
    }
    block
}

/// The first number after `flag`.
fn number_after(text: &str, flag: &str) -> Option<u32> {
    let (_, rest) = text.split_once(flag)?;
    let digits: String = rest
        .trim_start_matches([' ', ':'])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

#[test]
fn a_full_queue_shard_fits_three_quarters_of_its_timeout_in_one_wave() {
    let script = read(SCRIPT);
    let per_shard = assigned(&script, "PER_SHARD").expect("PER_SHARD");
    let max_shards = assigned(&script, "MAX_SHARDS").expect("MAX_SHARDS");
    let ci = read(".github/workflows/ci.yml");
    let map = &job(&ci, "mutation-map");
    assert!(
        map.contains(&format!("bash {SCRIPT}")),
        "the job mutation-map plans with {SCRIPT}"
    );
    let mutation = &job(&ci, "mutation");
    let timeout = number_after(mutation, "timeout-minutes:").expect("timeout-minutes");
    let parallel = number_after(mutation, "max-parallel:").expect("max-parallel");
    assert_eq!(
        max_shards, parallel,
        "MAX_SHARDS must equal max-parallel: a second wave doubles the queue's time"
    );
    let minutes = f64::from(SETUP_MINUTES) + f64::from(per_shard * SECONDS_PER_MUTANT) / 60.0;
    assert!(
        minutes <= SHARE * f64::from(timeout),
        "{per_shard} mutants a shard take {minutes} minutes, above {SHARE} of the {timeout}-minute timeout"
    );
    // The shard call numbers the slices like the plan, also the deferred ones.
    assert!(mutation.contains("TOTAL: ${{ needs.mutation-map.outputs.total }}"));
    assert!(mutation.contains("--shard \"$SHARD/$TOTAL\" --sharding round-robin"));
    assert!(map.contains("total: ${{ steps.plan.outputs.total }}"));
}

/// Runs the script in a scratch repository with a stand-in `cargo` that
/// lists `mutants` mutants; returns its output and the step outputs.
fn plan(mutants: usize) -> (String, String) {
    let dir = std::env::temp_dir().join(format!("queue-shards-{}-{mutants}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("bin")).unwrap_or_else(|error| panic!("scratch: {error}"));
    let git = |args: &[&str]| {
        let status = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.test"])
            .args(args)
            .current_dir(&dir)
            .status()
            .unwrap_or_else(|error| panic!("git: {error}"));
        assert!(status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    fs::write(dir.join("a.rs"), "fn a() {}\n").unwrap_or_else(|error| panic!("file: {error}"));
    git(&["add", "a.rs"]);
    git(&["commit", "-q", "-m", "base"]);
    fs::write(dir.join("a.rs"), "fn a() { b() }\n").unwrap_or_else(|error| panic!("file: {error}"));
    git(&["commit", "-q", "-am", "change"]);
    let cargo = format!(
        "#!/bin/sh\nfor i in $(seq 0 {}); do echo \"a.rs:1:1: mutant $i\"; done\n",
        mutants.max(1) - 1
    );
    let cargo = if mutants == 0 { "#!/bin/sh\n".to_owned() } else { cargo };
    let stand_in = dir.join("bin/cargo");
    fs::write(&stand_in, cargo).unwrap_or_else(|error| panic!("cargo: {error}"));
    Command::new("chmod")
        .arg("+x")
        .arg(&stand_in)
        .status()
        .unwrap_or_else(|error| panic!("chmod: {error}"));
    let output_file = dir.join("output");
    fs::write(&output_file, "").unwrap_or_else(|error| panic!("output: {error}"));
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let run = Command::new("bash")
        .arg(root().join(SCRIPT))
        .current_dir(&dir)
        .env("PATH", path)
        .env("BASE", "HEAD~1")
        .env("GITHUB_OUTPUT", &output_file)
        .output()
        .unwrap_or_else(|error| panic!("bash: {error}"));
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let outputs = fs::read_to_string(&output_file).unwrap_or_else(|error| panic!("outputs: {error}"));
    let _ = fs::remove_dir_all(&dir);
    (String::from_utf8_lossy(&run.stdout).into_owned(), outputs)
}

#[test]
fn a_small_entry_gets_one_shard_per_ten_mutants() {
    let (_, outputs) = plan(23);
    assert_eq!(outputs, "mutants=23\ntotal=3\nshards=[0,1,2]\n");
}

#[test]
fn a_large_entry_runs_ten_shards_and_names_the_rest() {
    // The entry of 2026-12-20: 136 mutants, 14 slices of 10, 10 run.
    let (stdout, outputs) = plan(136);
    assert_eq!(outputs, "mutants=136\ntotal=14\nshards=[0,1,2,3,4,5,6,7,8,9]\n");
    let deferred: Vec<&str> = stdout.lines().filter(|line| line.starts_with("deferred: ")).collect();
    // Round-robin: mutant i is in slice i mod 14; slices 10 to 13 are deferred.
    let expected: Vec<String> = (0..136)
        .filter(|i| i % 14 >= 10)
        .map(|i| format!("deferred: a.rs:1:1: mutant {i}"))
        .collect();
    assert_eq!(deferred, expected);
    assert!(stdout.contains("::warning::36 of 136 mutants"), "{stdout}");
}

#[test]
fn an_entry_without_mutants_gets_no_shard() {
    let (_, outputs) = plan(0);
    assert_eq!(outputs, "mutants=0\ntotal=0\nshards=[]\n");
}
