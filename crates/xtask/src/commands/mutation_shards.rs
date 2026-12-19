//! `cargo xtask mutation-shards <plan> <mutants.txt>`: the shard matrix of a
//! nightly mutation run, from the output of `cargo mutants --list`
//! (`crate::mutation::shards`, #758). Prints the JSON list of shard numbers.

use crate::mutation::shards;
use crate::{print, read_file};

pub const USAGE: &str = "<selected|full> <mutants.txt>";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let matrix = plan_matrix(args)?;
    print(&format!("{matrix}\n"))
}

/// The matrix the arguments ask for.
fn plan_matrix(args: &[String]) -> Result<String, Vec<String>> {
    let usage = || vec![format!("usage: cargo xtask mutation-shards {USAGE}")];
    let [name, list] = args else {
        return Err(usage());
    };
    let plan = shards::plan(name).ok_or_else(usage)?;
    let mutants = shards::listed(&read_file(list)?).map_err(|error| vec![error])?;
    let count = shards::count(mutants, plan).map_err(|error| vec![error])?;
    eprintln!("{mutants} mutants in {count} shards of at most {} ({})", plan.per_shard, plan.name);
    Ok(shards::matrix(count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_matrix_follows_the_listed_mutants_and_the_plan() {
        let path = std::env::temp_dir().join(format!("xtask-mutation-shards-{}", std::process::id()));
        let list = "a.rs:1:1: replace x\n".repeat(251);
        std::fs::write(&path, list).expect("write list");
        let file = path.display().to_string();
        let args = |plan: &str| vec![plan.to_owned(), file.clone()];
        assert_eq!(plan_matrix(&args("selected")), Ok("[0,1]".to_owned()));
        assert_eq!(plan_matrix(&args("full")), Ok("[0,1,2,3,4]".to_owned()));
        assert!(plan_matrix(&args("other")).unwrap_err()[0].starts_with("usage"));
        assert!(plan_matrix(&[]).unwrap_err()[0].starts_with("usage"));
        std::fs::write(&path, "").expect("write list");
        assert!(plan_matrix(&args("selected")).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
