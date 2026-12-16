//! `cargo xtask bi-pipelines`: the curated pipelines in `bi/pipelines/`
//! keep to the format `ulb-pipeline/1` and its canonical form (#420,
//! okf/architecture/bi-pipelines.md), and their JSON for the SDK's parity
//! check.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use ulb_pipeline::{self as pipeline, Spec};

use crate::read_file;

pub const USAGE: &str = "<dir> [--write] [--json <out-dir>]";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let usage = || vec![format!("usage: cargo xtask bi-pipelines {USAGE}")];
    let (dir, rest) = args.split_first().ok_or_else(usage)?;
    let (rewrite, json) = match rest {
        [] => (false, None),
        [flag] if flag == "--write" => (true, None),
        [flag, out] if flag == "--json" => (false, Some(out.as_str())),
        _ => return Err(usage()),
    };
    let mut files = Vec::new();
    for path in python_files(dir)? {
        files.push((path.clone(), read_file(&path)?));
    }
    let specs = check(&files, rewrite)?;
    if let Some(out) = json {
        fs::create_dir_all(out).map_err(|error| vec![format!("{out}: {error}")])?;
        for spec in &specs {
            let path = Path::new(out).join(format!("{}.json", spec.key));
            let text = serde_json::to_string_pretty(spec).map_err(|error| vec![error.to_string()])?;
            fs::write(&path, text + "\n").map_err(|error| vec![format!("{}: {error}", path.display())])?;
        }
    }
    Ok(())
}

/// The `.py` files of `dir`, sorted.
fn python_files(dir: &str) -> Result<Vec<String>, Vec<String>> {
    let entries = fs::read_dir(dir).map_err(|error| vec![format!("{dir}: {error}")])?;
    let mut paths: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "py"))
        .map(|path| path.display().to_string())
        .collect();
    paths.sort();
    Ok(paths)
}

/// The specs of `files` (path, text); with `rewrite`, a file that parses
/// but is not canonical is written in canonical form instead of refused.
pub fn check(files: &[(String, String)], rewrite: bool) -> Result<Vec<Spec>, Vec<String>> {
    let mut problems = Vec::new();
    let mut specs = Vec::new();
    let mut writers: BTreeMap<String, String> = BTreeMap::new();
    for (path, text) in files {
        let spec = match pipeline::parse(text) {
            Ok(spec) => spec,
            Err(found) => {
                problems.extend(found.iter().map(|problem| format!("{path}: {problem}")));
                continue;
            }
        };
        let canonical = pipeline::write(&spec);
        if canonical != *text {
            if rewrite {
                fs::write(path, &canonical).map_err(|error| vec![format!("{path}: {error}")])?;
            } else {
                problems.push(format!("{path}: not in canonical form; run `cargo xtask bi-pipelines <dir> --write`"));
            }
        }
        let stem = Path::new(path).file_stem().and_then(|stem| stem.to_str()).unwrap_or("");
        if stem != spec.key {
            problems.push(format!("{path}: the file is named after its key: `{}.py`", spec.key));
        }
        for node in &spec.nodes {
            if let Some(other) = writers.insert(node.name.clone(), path.clone()) {
                problems.push(format!("{path}: node `{}` is also written by {other}", node.name));
            }
        }
        specs.push(spec);
    }
    if problems.is_empty() { Ok(specs) } else { Err(problems) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "\"\"\"Demo.\"\"\"\n\nfrom ulb_pipelines import pipeline, source\n\npipeline(key=\"demo\", title=\"Demo\", schedule=None)\n\n\n@source(api=\"/api/tickets\", services=[\"component:default/opac\"])\ndef bronze_tickets():\n    \"\"\"Raw.\"\"\"\n";

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-bi-pipelines-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_canonical_file_passes_and_gives_its_json() {
        let dir = temp("ok");
        fs::write(dir.join("demo.py"), FILE).unwrap();
        let out = dir.join("json");
        let args = [dir.display().to_string(), "--json".to_owned(), out.display().to_string()];
        assert_eq!(run(&args), Ok(()));
        let json: serde_json::Value = serde_json::from_str(&fs::read_to_string(out.join("demo.json")).unwrap()).unwrap();
        assert_eq!(json["nodes"][0]["kind"], "source");
        assert_eq!(run(&[dir.display().to_string(), "--bad".to_owned()]), Err(vec![format!("usage: cargo xtask bi-pipelines {USAGE}")]));
        assert_eq!(run(&[]), Err(vec![format!("usage: cargo xtask bi-pipelines {USAGE}")]));
    }

    #[test]
    fn a_file_out_of_form_is_refused_and_rewritten_with_write() {
        let dir = temp("rewrite");
        let path = dir.join("demo.py");
        let loose = FILE.replace("pipeline(key=\"demo\", title=\"Demo\", schedule=None)", "pipeline(key='demo',title='Demo')");
        fs::write(&path, &loose).unwrap();
        let problems = run(&[dir.display().to_string()]).unwrap_err();
        assert!(problems[0].contains("not in canonical form"), "{problems:?}");
        assert_eq!(run(&[dir.display().to_string(), "--write".to_owned()]), Ok(()));
        assert_eq!(fs::read_to_string(&path).unwrap(), FILE);
    }

    #[test]
    fn name_key_and_writers_are_checked_across_files() {
        let files = vec![
            ("a/other.py".to_owned(), FILE.to_owned()),
            ("a/demo.py".to_owned(), FILE.to_owned()),
            ("a/broken.py".to_owned(), "x = 1\n".to_owned()),
        ];
        let problems = check(&files, false).unwrap_err();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].starts_with("a/other.py: the file is named after its key"));
        assert!(problems[1].contains("node `bronze_tickets` is also written by a/other.py"));
        assert!(problems[2].starts_with("a/broken.py: line 1:"));
        assert!(run(&["/nonexistent-dir-xtask".to_owned()]).is_err());
    }
}
