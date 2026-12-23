//! `cargo xtask test-map <cargo messages> <profiles dir> <workspace root> <out> <mutants.json>`:
//! writes the test map of the mutation run (`crate::mutation::select`).
//! The messages are those of `cargo test --no-run --message-format=json`;
//! the profiles directory has one folder per executable (its file name),
//! with `exit` (exit codes, one per run) and `functions.tsv` (functions as
//! `file\tfirst\tlast\texecuted`), written by the job "Mutation tests (test map)".
//! Fails when the selection leaves a mutant of the list (`cargo mutants --list
//! --json`) without a test that could catch it (`crate::mutation::covered`).

use std::path::Path;

use crate::mutation::{covered, select};
use crate::{print, read_file};

pub const USAGE: &str = "<cargo-messages.json> <profiles dir> <workspace root> <test-map.tsv> <mutants.json>";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let [messages, profiles, root, out, mutants] = args else {
        return Err(vec![format!("usage: cargo xtask test-map {USAGE}")]);
    };
    let mut programs = Vec::new();
    for built in select::built_programs(&read_file(messages)?) {
        let name = Path::new(&built.executable).file_name().map(|name| name.to_string_lossy().into_owned());
        let folder = Path::new(profiles).join(name.unwrap_or_default());
        // Without both files the coverage of the program is unknown: it then
        // runs for every mutant of its package.
        let exit = std::fs::read_to_string(folder.join("exit")).ok();
        let functions = std::fs::read_to_string(folder.join("functions.tsv")).ok();
        let seen = exit.zip(functions).map(|(codes, functions)| {
            (codes.lines().all(|code| code.trim() == "0"), functions)
        });
        programs.push((built, seen));
    }
    let map = select::build_map(&programs, root);
    std::fs::write(out, select::write_map(&map)).map_err(|error| vec![format!("{out}: {error}")])?;
    let mutants = covered::listed(&read_file(mutants)?).map_err(|error| vec![error])?;
    let covered = covered::covered(&map, &mutants);
    print(&covered::report(&covered))?;
    let problems = covered::problems(&map, &covered);
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}
