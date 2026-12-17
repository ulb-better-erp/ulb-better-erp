//! One file per requirement, one issue per file (okf/ops/way-of-working.md),
//! checked by `cargo xtask requirements`:
//!
//! * a requirement file is `okf/requirements/<group>/<ID>.md` with `type:
//!   Requirement`; its group is the ID's prefix in lower case, its title
//!   starts with the ID;
//! * it names its issue in `x-ulb-issue` (a number above 0), and no two files
//!   name the same issue;
//! * it carries no status: no `status` key, no `gap #n`, no status label;
//!   the status is only the `status:` label of the issue;
//! * with the issues (labelled `anforderung`, read from GitHub by the CI):
//!   the first paragraph of each file's issue links the file, the issue has
//!   the label `anforderung` and one `system:` label, and every such issue
//!   belongs to a file, or links the file still on its way in its first
//!   paragraph (the issue comes first, its number goes into the file).

use std::collections::BTreeMap;

use serde_json::Value;

use crate::{frontmatter, requirement_trace};

/// The type of a requirement file.
pub const TYPE: &str = "Requirement";
/// Words that are a status of the work, which belongs on the issue.
const STATUS_WORDS: [&str; 4] = ["status: in arbeit", "status: abgenommen", "status: abgelehnt", "gap #"];

/// One requirement file that passed the checks of its own.
#[derive(Debug, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub id: String,
    pub issue: u64,
}

/// Whether `path` lies where requirement files live: one directory below
/// `okf/requirements/`, not an index.
#[must_use]
pub fn is_requirement_path(path: &str) -> bool {
    path.strip_prefix("okf/requirements/")
        .and_then(|rest| rest.split_once('/'))
        .is_some_and(|(_, name)| {
            !name.contains('/')
                && name != "index.md"
                && std::path::Path::new(name).extension().is_some_and(|ext| ext == "md")
        })
}

/// Checks the files on their own; returns the good ones and the problems.
pub fn check_files(files: &[(String, String)]) -> (Vec<File>, Vec<String>) {
    let mut good = Vec::new();
    let mut problems = Vec::new();
    let mut issues: BTreeMap<u64, String> = BTreeMap::new();
    for (path, text) in files.iter().filter(|(path, _)| is_requirement_path(path)) {
        match check_file(path, text) {
            Ok(file) => {
                if let Some(first) = issues.insert(file.issue, file.path.clone()) {
                    problems.push(format!("{path}: issue #{} is already the issue of {first}", file.issue));
                }
                good.push(file);
            }
            Err(found) => problems.extend(found),
        }
    }
    (good, problems)
}

fn check_file(path: &str, text: &str) -> Result<File, Vec<String>> {
    let doc = frontmatter::parse(text).map_err(|error| vec![format!("{path}: {error}")])?;
    let mut problems = Vec::new();
    let (group, name) = path
        .trim_start_matches("okf/requirements/")
        .split_once('/')
        .unwrap_or_default();
    let id = name.trim_end_matches(".md");
    if !requirement_trace::is_id(id) {
        problems.push(format!("{path}: the file name is no requirement ID (AB-12.md)"));
    } else if id.split('-').next().map(str::to_ascii_lowercase).as_deref() != Some(group) {
        problems.push(format!(
            "{path}: {id} belongs into okf/requirements/{}/",
            id.split('-').next().unwrap_or_default().to_ascii_lowercase()
        ));
    }
    if doc.fields.get("type").copied() != Some(TYPE) {
        problems.push(format!("{path}: type must be {TYPE}"));
    }
    let title = doc.fields.get("title").copied().unwrap_or_default().trim_matches('"');
    if title.split_whitespace().next() != Some(id) {
        problems.push(format!("{path}: the title must start with {id}"));
    }
    if doc.fields.contains_key("status") {
        problems.push(format!(
            "{path}: no status key; the status is the issue's status: label"
        ));
    }
    let lower = doc.body.to_lowercase();
    for word in STATUS_WORDS.iter().filter(|word| lower.contains(*word)) {
        problems.push(format!(
            "{path}: \"{word}\" is a status; it belongs on the issue, not in the file"
        ));
    }
    let issue = doc
        .fields
        .get("x-ulb-issue")
        .and_then(|value| value.trim_start_matches('#').parse::<u64>().ok())
        .filter(|number| *number > 0);
    if issue.is_none() {
        problems.push(format!("{path}: x-ulb-issue must name its issue (a number above 0)"));
    }
    match issue {
        Some(issue) if problems.is_empty() => Ok(File {
            path: path.to_owned(),
            id: id.to_owned(),
            issue,
        }),
        _ => Err(problems),
    }
}

/// Checks the files against the issues labelled `anforderung` (the JSON list
/// of the GitHub API: `number`, `body`, `labels[].name`).
pub fn check_issues(files: &[File], issues: &[Value]) -> Vec<String> {
    let mut problems = Vec::new();
    let by_number: BTreeMap<u64, &Value> = issues
        .iter()
        .filter_map(|issue| issue["number"].as_u64().map(|number| (number, issue)))
        .collect();
    for file in files {
        let Some(issue) = by_number.get(&file.issue) else {
            problems.push(format!(
                "{}: issue #{} is no issue with the label anforderung",
                file.path, file.issue
            ));
            continue;
        };
        let body = issue["body"].as_str().unwrap_or_default();
        let first = body.trim_start().split("\n\n").next().unwrap_or_default();
        if !first.contains(&file.path) {
            problems.push(format!("#{}: its first paragraph must link {}", file.issue, file.path));
        }
        let systems = labels(issue).filter(|name| name.starts_with("system: ")).count();
        if systems != 1 {
            problems.push(format!(
                "#{}: needs exactly one system: label, has {systems}",
                file.issue
            ));
        }
    }
    let named: Vec<u64> = files.iter().map(|file| file.issue).collect();
    for (number, issue) in by_number.iter().filter(|(number, _)| !named.contains(number)) {
        if pending_file(issue).is_none() {
            problems.push(format!(
                "#{number}: labelled anforderung, but no file in okf/requirements/ names it \
                 and its first paragraph links no requirement file"
            ));
        }
    }
    problems
}

/// The issues whose file is still on its way: the issue comes first (the
/// file names its number in `x-ulb-issue`), so between the two pull
/// requests an issue links a file that main does not have yet. That is no
/// error, or every pull request in the queue would fail on an issue made
/// outside it (#667, 2026-12-17); the file's own pull request then checks
/// the link.
#[must_use]
pub fn pending_issues(files: &[File], issues: &[Value]) -> Vec<String> {
    issues
        .iter()
        .filter_map(|issue| Some((issue["number"].as_u64()?, issue)))
        .filter(|(number, _)| !files.iter().any(|file| file.issue == *number))
        .filter_map(|(number, issue)| pending_file(issue).map(|path| format!("#{number}: waits for {path}")))
        .collect()
}

/// The requirement file that the first paragraph of `issue` links.
fn pending_file(issue: &Value) -> Option<String> {
    let body = issue["body"].as_str().unwrap_or_default();
    let first = body.trim_start().split("\n\n").next().unwrap_or_default();
    first
        .split(|c: char| c.is_whitespace() || "[]()`<>".contains(c))
        .filter_map(|word| word.find("okf/requirements/").map(|start| &word[start..]))
        .find(|path| is_requirement_path(path))
        .map(str::to_owned)
}

fn labels(issue: &Value) -> impl Iterator<Item = &str> {
    issue["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|label| label["name"].as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PATH: &str = "okf/requirements/brd/BRD-01.md";

    fn page(front: &str, body: &str) -> String {
        format!("---\ntype: Requirement\ntitle: \"BRD-01 Kanban\"\n{front}---\n\n# BRD-01 Kanban\n\n{body}\n")
    }

    fn files(list: &[(&str, String)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(path, text)| ((*path).to_owned(), text.clone()))
            .collect()
    }

    fn good() -> String {
        page("x-ulb-issue: 7\n", "Text. Its \"Status\" line is the owner's decision.")
    }

    #[test]
    fn a_good_file_passes() {
        let (good, problems) = check_files(&files(&[(PATH, good())]));
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(
            good,
            vec![File {
                path: PATH.into(),
                id: "BRD-01".into(),
                issue: 7
            }]
        );
    }

    #[test]
    fn only_files_one_level_below_requirements_count() {
        for path in [PATH, "okf/requirements/wi/WI-07.md"] {
            assert!(is_requirement_path(path), "{path}");
        }
        for path in [
            "okf/requirements/acceptance.md",
            "okf/requirements/brd/index.md",
            "okf/requirements/brd/x/BRD-01.md",
            "okf/requirements/brd/BRD-01.txt",
            "okf/ops/brd/BRD-01.md",
        ] {
            assert!(!is_requirement_path(path), "{path}");
        }
        let (good, problems) = check_files(&files(&[("okf/requirements/acceptance.md", "no front matter".into())]));
        assert_eq!((good.len(), problems.len()), (0, 0));
    }

    #[test]
    fn a_missing_zero_or_doubled_issue_fails() {
        for front in ["", "x-ulb-issue: 0\n", "x-ulb-issue: x\n"] {
            let (_, problems) = check_files(&files(&[(PATH, page(front, "Text."))]));
            assert_eq!(problems.len(), 1, "{front}");
            assert!(problems[0].contains("x-ulb-issue"), "{problems:?}");
        }
        let other = good().replace("BRD-01", "BRD-02");
        let (_, problems) = check_files(&files(&[(PATH, good()), ("okf/requirements/brd/BRD-02.md", other)]));
        assert_eq!(problems.len(), 1);
        assert!(
            problems[0].contains("already the issue of okf/requirements/brd/BRD-01.md"),
            "{problems:?}"
        );
    }

    #[test]
    fn a_status_in_the_file_fails() {
        for (front, body) in [
            ("x-ulb-issue: 7\nstatus: draft\n", "Text."),
            ("x-ulb-issue: 7\n", "Built: gap #12."),
            ("x-ulb-issue: 7\n", "Status: in Arbeit"),
            ("x-ulb-issue: 7\n", "status: abgenommen"),
            ("x-ulb-issue: 7\n", "STATUS: ABGELEHNT"),
        ] {
            let (good, problems) = check_files(&files(&[(PATH, page(front, body))]));
            assert!(good.is_empty(), "{body}");
            assert_eq!(problems.len(), 1, "{front}{body}: {problems:?}");
        }
    }

    #[test]
    fn name_group_type_and_title_must_fit_the_id() {
        let cases = [
            ("okf/requirements/brd/Kanban.md", good(), "no requirement ID"),
            (
                "okf/requirements/wi/BRD-01.md",
                good(),
                "belongs into okf/requirements/brd/",
            ),
            (
                PATH,
                good().replace("type: Requirement", "type: Policy"),
                "type must be",
            ),
            (
                PATH,
                good().replace("title: \"BRD-01 Kanban\"", "title: Kanban"),
                "title must start",
            ),
            (PATH, "no front matter".to_owned(), "front matter"),
        ];
        for (path, text, expected) in cases {
            let (good, problems) = check_files(&files(&[(path, text)]));
            assert!(good.is_empty(), "{path}");
            assert!(
                problems.iter().any(|problem| problem.contains(expected)),
                "{expected}: {problems:?}"
            );
        }
    }

    fn issue(number: u64, body: &str, labels: &[&str]) -> Value {
        json!({"number": number, "body": body, "labels": labels.iter().map(|name| json!({"name": name})).collect::<Vec<_>>()})
    }

    fn file() -> File {
        File {
            path: PATH.into(),
            id: "BRD-01".into(),
            issue: 7,
        }
    }

    #[test]
    fn a_linked_issue_with_one_system_passes() {
        let issues = [issue(
            7,
            &format!("Requirement: [{PATH}](x)\n\nStory."),
            &["anforderung", "system: board"],
        )];
        assert_eq!(check_issues(&[file()], &issues), Vec::<String>::new());
    }

    #[test]
    fn an_issue_may_come_before_its_file() {
        let issues = [
            issue(7, &format!("Requirement: {PATH}"), &["system: board"]),
            issue(
                9,
                "Requirement: [`okf/requirements/pip/PIP-01.md`](https://github.com/o/r/blob/main/okf/requirements/pip/PIP-01.md)\n\nStory.",
                &["system: ci"],
            ),
            issue(10, "Story.\n\nokf/requirements/pip/PIP-02.md", &["system: ci"]),
            issue(11, "See okf/requirements/index.md", &["system: ci"]),
        ];
        let problems = check_issues(&[file()], &issues);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(
            problems[0].starts_with("#10: ") && problems[1].starts_with("#11: "),
            "{problems:?}"
        );
        assert_eq!(
            pending_issues(&[file()], &issues),
            ["#9: waits for okf/requirements/pip/PIP-01.md"]
        );
    }

    #[test]
    fn issue_and_file_must_name_each_other() {
        let link = format!("Requirement: {PATH}");
        let cases: [(Vec<Value>, &str); 5] = [
            (vec![], "no issue with the label anforderung"),
            (
                vec![issue(7, &format!("Story.\n\n{link}"), &["system: board"])],
                "first paragraph",
            ),
            (vec![issue(7, &link, &[])], "exactly one system: label, has 0"),
            (vec![issue(7, &link, &["system: a", "system: b"])], "has 2"),
            (
                vec![issue(7, &link, &["system: board"]), issue(8, "x", &["system: board"])],
                "#8: labelled anforderung, but no file",
            ),
        ];
        for (issues, expected) in cases {
            let problems = check_issues(&[file()], &issues);
            assert_eq!(problems.len(), 1, "{expected}: {problems:?}");
            assert!(problems[0].contains(expected), "{expected}: {problems:?}");
        }
    }
}
