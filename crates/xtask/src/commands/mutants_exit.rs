//! `cargo xtask mutants-exit <code>`: whether the exit code of a
//! cargo-mutants shard lets it pass (`crate::mutation::shard_exit`). Used as
//! `cargo mutants ... || cargo xtask mutants-exit $?`. With `--missed-fails`
//! (the merge queue on the changed lines) a missed mutant fails
//! (`crate::mutation::queue_exit`).

use crate::mutation;

pub const USAGE: &str = "<exit code> [--missed-fails]";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let code = args
        .first()
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| vec![format!("usage: cargo xtask mutants-exit {USAGE}")])?;
    let judge = if args.iter().any(|arg| arg == "--missed-fails") {
        mutation::queue_exit
    } else {
        mutation::shard_exit
    };
    judge(code).map_err(|problem| vec![problem])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn a_missed_mutant_fails_only_with_missed_fails() {
        assert_eq!(run(&args(&["2"])), Ok(()));
        assert!(run(&args(&["2", "--missed-fails"])).is_err());
        assert_eq!(run(&args(&["3", "--missed-fails"])), Ok(()));
        assert!(run(&args(&["x"])).unwrap_err()[0].starts_with("usage"));
    }
}
