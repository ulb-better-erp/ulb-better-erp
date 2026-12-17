//! `cargo xtask requirements`: one file per requirement, one issue per file,
//! no status in the file (`crate::requirements`, okf/ops/way-of-working.md).
//! Reads the list of tracked OKF files and, with `--issues`, the issues
//! labelled `anforderung` as the GitHub API lists them (a JSON array, or
//! several arrays one after the other as pages).

use crate::{read_file, requirements};

pub const USAGE: &str = "<okf-files.txt> [--issues <issues.json>] [--root <dir>]";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let usage = || vec![format!("usage: cargo xtask requirements {USAGE}")];
    let value = |flag: &str| args.iter().position(|arg| arg == flag).map(|index| args.get(index + 1));
    let root = std::path::PathBuf::from(value("--root").flatten().map_or(".", String::as_str));
    let list = read_file(&root.join(args.first().ok_or_else(usage)?).to_string_lossy())?;
    let files: Vec<(String, String)> = list
        .lines()
        .filter(|path| requirements::is_requirement_path(path))
        .filter_map(|path| std::fs::read_to_string(root.join(path)).ok().map(|text| (path.to_owned(), text)))
        .collect();
    let (good, mut problems) = requirements::check_files(&files);
    if let Some(path) = value("--issues") {
        let text = read_file(&root.join(path.ok_or_else(usage)?).to_string_lossy())?;
        let mut issues = Vec::new();
        for page in serde_json::Deserializer::from_str(&text).into_iter::<Vec<serde_json::Value>>() {
            issues.extend(page.map_err(|error| vec![format!("issues: {error}")])?);
        }
        problems.extend(requirements::check_issues(&good, &issues));
        for pending in requirements::pending_issues(&good, &issues) {
            crate::print(&format!("note: {pending}\n"))?;
        }
    }
    problems.is_empty().then_some(()).ok_or(problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_reads_the_list_and_the_issue_pages() {
        let dir = std::env::temp_dir().join(format!("requirements-{}", std::process::id()));
        let group = dir.join("okf/requirements/brd");
        std::fs::create_dir_all(&group).unwrap();
        let file = group.join("BRD-01.md");
        std::fs::write(&file, "---\ntype: Requirement\ntitle: BRD-01 Kanban\nx-ulb-issue: 7\n---\n\nText.\n").unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        write("list.txt", "okf/requirements/brd/BRD-01.md\nokf/index.md\n");
        let body = "Requirement: okf/requirements/brd/BRD-01.md";
        write(
            "issues.json",
            &format!(
                "[{{\"number\":7,\"body\":\"{body}\",\"labels\":[{{\"name\":\"system: board\"}}]}}]\n\
                 [{{\"number\":8,\"body\":\"okf/requirements/brd/BRD-02.md\",\"labels\":[]}}]\n[]\n"
            ),
        );
        write("bad.json", "{");
        let root = dir.to_string_lossy().into_owned();
        let args = |list: &[&str]| {
            let mut args: Vec<String> = list.iter().map(|arg| (*arg).to_owned()).collect();
            args.extend(["--root".to_owned(), root.clone()]);
            args
        };
        let results = (
            run(&args(&["list.txt"])),
            run(&args(&["list.txt", "--issues", "issues.json"])),
            run(&args(&["list.txt", "--issues", "bad.json"])).is_err(),
            run(&args(&["list.txt", "--issues"])).is_err(),
            run(&["--issues".to_owned()]).is_err(),
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(results, (Ok(()), Ok(()), true, true, true));
    }
}
