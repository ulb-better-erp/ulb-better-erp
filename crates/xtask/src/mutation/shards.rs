//! How many shards a nightly mutation run needs (`cargo xtask
//! mutation-shards`, #758).
//!
//! The shard count was a fixed number in `mutation.yml` (24 with test
//! selection, 64 without). The workspace grew to about 10,000 mutants, a
//! shard to 416, and on 2026-12-18 shard 9 ran into the 180-minute job
//! timeout; the run was cancelled before the gate. Since then the job
//! `test-map` lists the mutants (`.github/scripts/mutation-shards.sh`) and
//! this module derives the shards from the count, so a growing workspace
//! gets more shards instead of slower ones.
//!
//! Each [`Plan`] is a worst-case model of one shard: setup and baseline, at
//! most `HANGS_PER_SHARD` mutants that run into the per-mutant timeout
//! (`--timeout` in the workflow), and the shard's mutants at the slowest
//! measured seconds per mutant. The test
//! `every_plan_stays_below_the_gate_share_of_the_shard_timeout` checks that
//! model against the workflow's `timeout-minutes`, `--timeout` and the
//! gate's [`super::SHARD_BUDGET_SHARE`].

use std::fmt::Write as _;

/// The sizing of one kind of nightly run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// Name on the command line.
    pub name: &'static str,
    /// Mutants one shard gets at most.
    pub per_shard: u32,
    /// Seconds a mutant costs (build and test), the slowest shard measured,
    /// timeouts left out.
    pub seconds_per_mutant: u32,
}

/// The selected nights (test selection per mutant). Measured 2026-12-21
/// (run 50711049264, 50 shards of 247 mutants): up to 32.4 seconds per
/// mutant without the timeouts, three days after 21.3; three shards came
/// above the gate's share (#663). 33 is the slowest, rounded up.
pub const SELECTED: Plan = Plan {
    name: "selected",
    per_shard: 165,
    seconds_per_mutant: 33,
};

/// Saturday and `full`: every test program of the package for every mutant.
/// Measured 2026-12-20 (run 50567041558, 190 shards of 60): the slowest
/// shard took 98 minutes with its baseline, about 80 seconds per mutant.
pub const FULL: Plan = Plan {
    name: "full",
    per_shard: 60,
    seconds_per_mutant: 90,
};

/// Every plan, for the command line.
pub const PLANS: [Plan; 2] = [SELECTED, FULL];

/// The most jobs one matrix may have (GitHub Actions).
pub const MAX_SHARDS: u32 = 256;

/// The plan with this name.
#[must_use]
pub fn plan(name: &str) -> Option<Plan> {
    PLANS.into_iter().find(|plan| plan.name == name)
}

/// The number of shards for `mutants` mutants: one per
/// [`Plan::per_shard`], at least one.
///
/// # Errors
///
/// Fails above [`MAX_SHARDS`]: a matrix cannot hold them, and silently
/// capping would bring back shards above their timeout.
pub fn count(mutants: u32, plan: Plan) -> Result<u32, String> {
    let shards = mutants.div_ceil(plan.per_shard).max(1);
    if shards > MAX_SHARDS {
        return Err(format!(
            "{mutants} mutants need {shards} shards of {} ({}), more than the {MAX_SHARDS} jobs of one matrix",
            plan.per_shard, plan.name
        ));
    }
    Ok(shards)
}

/// The matrix of shard numbers, as JSON: `[0,1,...,shards-1]`.
#[must_use]
pub fn matrix(shards: u32) -> String {
    let mut text = String::from("[");
    for shard in 0..shards {
        if shard > 0 {
            text.push(',');
        }
        let _ = write!(text, "{shard}");
    }
    text.push(']');
    text
}

/// Lines of a `cargo mutants --list` output that name a mutant.
///
/// # Errors
///
/// Fails on an empty list: a run that lists nothing has a broken scope, and
/// a green night over no mutants would hide it.
pub fn listed(list: &str) -> Result<u32, String> {
    let mutants = list.lines().filter(|line| !line.trim().is_empty()).count();
    match u32::try_from(mutants) {
        Ok(0) => Err("cargo mutants --list found no mutant".to_owned()),
        Ok(mutants) => Ok(mutants),
        Err(_) => Err(format!("{mutants} mutants are more than a matrix can hold")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    /// Minutes a shard spends before its first mutant: checkout, cache, the
    /// build and the unmutated baseline (7 to 11 measured 2026-12-18,
    /// without the baseline since 2026-12-20 fewer).
    pub const SETUP_MINUTES: u32 = 12;

    /// Mutants per shard that hang until the per-mutant timeout (an endless
    /// loop from `+=` -> `-=`). 2026-12-21: 0 to 3 per shard of 247.
    pub const HANGS_PER_SHARD: u32 = 3;

    /// Worst-case minutes of one full shard of `plan` when a hanging mutant
    /// costs `timeout_seconds`.
    #[must_use]
    pub fn worst_case_minutes(plan: Plan, timeout_seconds: u32) -> f64 {
        let mutants = f64::from(plan.per_shard) * f64::from(plan.seconds_per_mutant);
        let hangs = f64::from(HANGS_PER_SHARD) * f64::from(timeout_seconds);
        f64::from(SETUP_MINUTES) + (mutants + hangs) / 60.0
    }

    #[test]
    fn one_shard_per_plan_size_at_least_one() {
        assert_eq!(count(1, SELECTED), Ok(1));
        assert_eq!(count(165, SELECTED), Ok(1));
        assert_eq!(count(166, SELECTED), Ok(2));
        assert_eq!(count(10_180, SELECTED), Ok(62));
        assert_eq!(count(0, SELECTED), Ok(1));
        assert_eq!(count(10_180, FULL), Ok(170));
        assert_eq!(count(256 * 60, FULL), Ok(256));
        let error = count(256 * 60 + 1, FULL).unwrap_err();
        assert!(error.contains("257 shards"), "{error}");
    }

    #[test]
    fn the_matrix_numbers_the_shards_from_zero() {
        assert_eq!(matrix(1), "[0]");
        assert_eq!(matrix(3), "[0,1,2]");
        assert_eq!(matrix(0), "[]");
    }

    #[test]
    fn plans_are_found_by_name() {
        assert_eq!(plan("selected"), Some(SELECTED));
        assert_eq!(plan("full"), Some(FULL));
        assert_eq!(plan("other"), None);
    }

    #[test]
    fn listed_counts_mutant_lines_and_refuses_none() {
        assert_eq!(listed("a.rs:1:1: x\n\nb.rs:2:2: y\n"), Ok(2));
        assert!(listed("\n \n").is_err());
    }

    #[test]
    fn the_worst_case_adds_setup_mutants_and_hangs() {
        let plan = Plan {
            name: "t",
            per_shard: 60,
            seconds_per_mutant: 30,
        };
        // 12 + (60 * 30 + 3 * 450) / 60 = 12 + 52.5 = 64.5.
        assert!((worst_case_minutes(plan, 450) - 64.5).abs() < f64::EPSILON);
    }

    fn workflow() -> String {
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/mutation.yml"))
            .expect("mutation.yml")
    }

    /// The number after `flag` in `text`, the first occurrence.
    fn number_after(text: &str, flag: &str) -> Option<u32> {
        let (_, rest) = text.split_once(flag)?;
        let digits: String = rest
            .trim_start_matches([' ', ':'])
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse().ok()
    }

    /// The text of the job `key` under `jobs:`, up to the next job (a line
    /// indented by exactly four spaces).
    fn job<'a>(text: &'a str, key: &str) -> &'a str {
        let start = text.find(&format!("\n    {key}:\n")).expect("job in mutation.yml") + 1;
        let body = &text[start..];
        let end = body
            .match_indices('\n')
            .find(|(at, _)| {
                let next = &body[at + 1..];
                next.starts_with("    ") && !next.starts_with("     ")
            })
            .map_or(body.len(), |(at, _)| at);
        &body[..end]
    }

    /// A shard's worst case, with every plan, stays below the share of its
    /// timeout at which the gate fails it (#304, #758): the shard count can
    /// only grow with the workspace when the model of one shard holds. The
    /// workflow must size its shards with these plans, not a fixed count.
    #[test]
    fn every_plan_stays_below_the_gate_share_of_the_shard_timeout() {
        let text = workflow();
        let shard_job = job(&text, "mutation-shard");
        let timeout_minutes = number_after(shard_job, "timeout-minutes:").expect("timeout-minutes of the shards");
        let mutant_timeout = number_after(shard_job, "--timeout ").expect("the shards pass --timeout <seconds>");
        let budget = f64::from(timeout_minutes) * super::super::SHARD_BUDGET_SHARE;
        for plan in PLANS {
            let worst = worst_case_minutes(plan, mutant_timeout);
            assert!(
                worst <= budget,
                "plan {}: a shard of {} mutants may take {worst:.0} minutes, above the gate's {budget:.0} of {timeout_minutes}",
                plan.name,
                plan.per_shard
            );
            assert!(
                text.contains(&format!("plan={}", plan.name)),
                "mutation.yml never sizes its shards with the plan {}",
                plan.name
            );
        }
        let map_job = job(&text, "test-map");
        assert!(
            map_job.contains("bash .github/scripts/mutation-shards.sh"),
            "the job test-map sizes the shards with .github/scripts/mutation-shards.sh"
        );
        assert!(!text.contains("seq -s"), "mutation.yml has a fixed shard list");
    }

    /// The shards are counted over the mutants the shards mutate: the list
    /// in `.github/scripts/mutation-shards.sh` has the same scope as the
    /// shard call, or the count and the split disagree.
    #[test]
    fn the_shard_count_lists_the_scope_the_shards_mutate() {
        let text = workflow();
        let shard_job = job(&text, "mutation-shard");
        let (_, call) = shard_job
            .split_once("cargo-mutants mutants ")
            .expect("the shards call cargo-mutants mutants");
        let (scope, _) = call.split_once(" --shard ").expect("the shards pass --shard");
        let script =
            fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/scripts/mutation-shards.sh"))
                .expect("mutation-shards.sh");
        assert!(
            script.contains(&format!("cargo mutants --list {scope} ")),
            "mutation-shards.sh must list `{scope}`"
        );
    }

    #[test]
    fn job_cuts_at_the_next_job() {
        let text = "jobs:\n    one:\n        steps:\n            - run: x\n    two:\n        runs-on: y\n";
        assert_eq!(job(text, "one"), "    one:\n        steps:\n            - run: x");
        assert_eq!(job(text, "two"), "    two:\n        runs-on: y\n");
    }
}
