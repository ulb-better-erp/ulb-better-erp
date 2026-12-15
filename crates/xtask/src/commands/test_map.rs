//! `cargo xtask test-map <cargo messages> <profiles dir> <workspace root> <out>`:
//! writes the test map of the mutation run (`crate::mutation::select`).
//! The messages are those of `cargo test --no-run --message-format=json`;
//! the profiles directory has one folder per executable (its file name),
//! with `exit` (exit codes, one per run) and `functions.tsv` (functions as
//! `file\tfirst\tlast\texecuted`), written by the job "Mutation tests (test map)".

use std::path::Path;

use crate::mutation::select;
use crate::read_file;

pub const USAGE: &str = "<cargo-messages.json> <profiles dir> <workspace root> <test-map.tsv>";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let [messages, profiles, root, out] = args else {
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
    std::fs::write(out, select::write_map(&map)).map_err(|error| vec![format!("{out}: {error}")])
}
