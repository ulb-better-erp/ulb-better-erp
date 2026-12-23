//! `cargo xtask queue`: what the threads build next, in which order, from
//! GitHub and the bundle graph. A port of `pnpm loop:queue` of the reference
//! project (okf/ops/queue.md). Same snapshot, same answer.

mod clock;
mod compute;
mod context;
mod github;
mod graph;
mod labels;
mod model;
mod order;
mod owner_waits;
mod packages;
pub mod recurring;
mod render;
mod shell;
#[cfg(test)]
mod tests;

use model::{GateFile, PACK_FOLDER};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub const USAGE: &str =
    "usage: cargo xtask queue [--json] [--no-write] [--repo owner/name] [--snapshot file] [--save-snapshot file]";
pub const BUNDLES_PAGE: &str = "okf/architecture/bundles.md";
const GATE_FILES: [&str; 1] = ["mutation-floors.txt"];

/// The options of the command line.
#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    json: bool,
    write: bool,
    repo: Option<String>,
    snapshot: Option<String>,
    save: Option<String>,
}

fn options(args: &[String]) -> Result<Options, String> {
    let mut found = Options {
        write: true,
        ..Options::default()
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().cloned().ok_or_else(|| USAGE.to_owned());
        match arg.as_str() {
            "--json" => found.json = true,
            "--no-write" => found.write = false,
            "--repo" => found.repo = Some(value()?),
            "--snapshot" => found.snapshot = Some(value()?),
            "--save-snapshot" => found.save = Some(value()?),
            _ => return Err(USAGE.to_owned()),
        }
    }
    Ok(found)
}

pub(super) fn read(path: &str) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
}

/// The gate files of the checkout at `root`; a missing file is left out.
fn gates(root: &Path) -> Vec<GateFile> {
    GATE_FILES
        .iter()
        .filter_map(|file| {
            let text = fs::read_to_string(root.join(file)).ok()?;
            let lines = text
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(str::to_owned);
            Some(GateFile {
                file: (*file).to_owned(),
                lines: lines.collect(),
            })
        })
        .collect()
}

/// Replaces the context packs below `root` with `contexts`.
fn write_contexts(root: &Path, contexts: &BTreeMap<String, String>) -> Result<(), String> {
    let folder = root.join(PACK_FOLDER);
    fs::create_dir_all(&folder).map_err(|error| format!("{PACK_FOLDER}: {error}"))?;
    for entry in fs::read_dir(&folder)
        .map_err(|error| error.to_string())?
        .filter_map(Result::ok)
    {
        if entry.path().extension().is_some_and(|extension| extension == "md") {
            fs::remove_file(entry.path()).map_err(|error| error.to_string())?;
        }
    }
    for (name, text) in contexts {
        fs::write(folder.join(format!("{name}.md")), text).map_err(|error| format!("{name}: {error}"))?;
    }
    Ok(())
}

/// Runs the command; prints the queue to stdout.
///
/// # Errors
///
/// Bad options, a failed read of GitHub or of the bundle page, a failed write.
pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let options = options(args).map_err(|error| vec![error])?;
    let snapshot = match &options.snapshot {
        Some(path) => serde_json::from_str(&read(path).map_err(|error| vec![error])?)
            .map_err(|error| vec![format!("{path}: {error}")])?,
        None => shell::snapshot_from_github(options.repo.clone()).map_err(|error| vec![error])?,
    };
    if let Some(path) = &options.save {
        let text = serde_json::to_string_pretty(&snapshot).map_err(|error| vec![error.to_string()])?;
        fs::write(path, text + "\n").map_err(|error| vec![format!("{path}: {error}")])?;
    }
    let queue = compute::build_queue(&snapshot);
    if options.write {
        write_contexts(Path::new("."), &queue.contexts).map_err(|error| vec![error])?;
    }
    let text = if options.json {
        serde_json::to_string_pretty(&render::terse(&queue)).map_err(|error| vec![error.to_string()])? + "\n"
    } else {
        render::markdown(&queue)
    };
    std::io::Write::write_all(&mut std::io::stdout(), text.as_bytes()).map_err(|error| vec![error.to_string()])
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn parses_options() {
        assert_eq!(
            options(&[]),
            Ok(Options {
                write: true,
                ..Options::default()
            })
        );
        let all = options(&args(&[
            "--json",
            "--no-write",
            "--repo",
            "o/r",
            "--snapshot",
            "a.json",
            "--save-snapshot",
            "b.json",
        ]));
        assert_eq!(
            all,
            Ok(Options {
                json: true,
                write: false,
                repo: Some("o/r".to_owned()),
                snapshot: Some("a.json".to_owned()),
                save: Some("b.json".to_owned())
            })
        );
        assert_eq!(options(&args(&["--repo"])), Err(USAGE.to_owned()));
        assert_eq!(options(&args(&["--other"])), Err(USAGE.to_owned()));
    }

    #[test]
    fn reads_gates_and_replaces_packs() {
        let root = std::env::temp_dir().join(format!("queue-io-{}", std::process::id()));
        fs::create_dir_all(root.join(PACK_FOLDER)).unwrap();
        assert_eq!(gates(&root), Vec::new());
        fs::write(root.join("mutation-floors.txt"), "# comment\n\n src/a.rs 90 \n").unwrap();
        let expected = GateFile {
            file: "mutation-floors.txt".to_owned(),
            lines: vec!["src/a.rs 90".to_owned()],
        };
        assert_eq!(gates(&root), vec![expected]);
        let folder = root.join(PACK_FOLDER);
        fs::write(folder.join("old.md"), "old").unwrap();
        fs::write(folder.join("keep.txt"), "keep").unwrap();
        let packs = BTreeMap::from([("new".to_owned(), "text".to_owned())]);
        assert_eq!(write_contexts(&root, &packs), Ok(()));
        let mut names: Vec<String> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, vec!["keep.txt", "new.md"]);
        assert_eq!(fs::read_to_string(folder.join("new.md")).unwrap(), "text");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn replays_a_snapshot_without_writing() {
        let dir = std::env::temp_dir().join(format!("queue-cli-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let input = dir.join("in.json");
        let output = dir.join("out.json");
        fs::write(&input, r#"{"moment": "2026-12-08T00:00:00Z"}"#).unwrap();
        let path = |file: &std::path::PathBuf| file.to_string_lossy().into_owned();
        let result = run(&args(&[
            "--no-write",
            "--json",
            "--snapshot",
            &path(&input),
            "--save-snapshot",
            &path(&output),
        ]));
        assert_eq!(result, Ok(()));
        let saved: model::Snapshot = serde_json::from_str(&fs::read_to_string(&output).unwrap()).unwrap();
        assert_eq!(saved.moment, "2026-12-08T00:00:00Z");
        assert!(run(&args(&["--no-write", "--snapshot", &path(&dir.join("missing.json"))])).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
