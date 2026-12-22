//! Splits a walk over a whole registry (every command, bundle or artifact
//! type) into parts that are tests of their own. The test runner runs them
//! side by side, each on its own database copy; as one test such a walk took
//! up to two minutes on one core, and every mutant of the app crate that all
//! programs execute waited for it (#663).

/// The entries of part `part` (from 0) of `of` parts, dealt round-robin, so
/// a new entry always belongs to exactly one part.
pub fn part_of<T>(entries: impl IntoIterator<Item = T>, part: usize, of: usize) -> Vec<T> {
    assert!(part < of, "part {part} of {of} does not exist");
    entries.into_iter().skip(part).step_by(of).collect()
}

/// Every part of a walk has its test: `source` calls `walk` with each of the
/// numbers below `of`, or entries would silently go untested.
pub fn assert_every_part_runs(source: &str, walk: &str, of: usize) {
    let missing: Vec<String> = (0..of)
        .map(|part| format!("{walk}{part}).await"))
        .filter(|call| !source.contains(call.as_str()))
        .collect();
    assert!(missing.is_empty(), "no test calls {missing:?}");
}
