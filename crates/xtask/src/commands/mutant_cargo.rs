//! `cargo xtask mutant-cargo <cargo args>`: cargo for cargo-mutants with test
//! selection per mutant (`crate::mutation::select`). The nightly shards set
//! `CARGO` to a script that calls this, and `MUTANT_TEST_MAP` to the map of
//! the job "Mutation tests (test map)". It replaces itself with the real
//! cargo (`MUTANT_REAL_CARGO`, default `cargo` on the PATH).

use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::Command;

use crate::mutation::select;
use crate::read_file;

pub const USAGE: &str = "<cargo arguments>  (env MUTANT_TEST_MAP, MUTANT_SOURCE_ROOT, MUTANT_REAL_CARGO)";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let map = match std::env::var("MUTANT_TEST_MAP") {
        Ok(path) => select::parse_map(&read_file(&path)?).map_err(|error| vec![error])?,
        Err(_) => select::TestMap::default(),
    };
    // Without the checkout to compare with, nothing is selected.
    let mutated = match std::env::var("MUTANT_SOURCE_ROOT") {
        Ok(source) if !map.is_empty() => select::find_mutation(Path::new("."), Path::new(&source)),
        _ => None,
    };
    let args = select::rewrite(args, &map, mutated.as_ref().map(|(file, line)| (file.as_str(), *line)));
    let cargo = std::env::var("MUTANT_REAL_CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let error = Command::new(&cargo).args(&args).exec();
    Err(vec![format!("{cargo}: {error}")])
}
