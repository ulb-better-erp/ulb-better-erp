//! Recurring tasks (`okf/ops/recurring.md`): the table of tasks and
//! intervals, the done records in the update log (`recurring: <task>`), and
//! which tasks are due at the moment of the snapshot. No clock is read here.

use super::clock::{day_of, iso};
use super::graph::{cells, column, section};
use super::model::{Entry, EntryKind, Package, Pull, Recurring, RecurringLine, Snapshot};
use std::collections::BTreeMap;
use std::path::Path;

/// The page with the table of tasks.
pub const PAGE: &str = "okf/ops/recurring.md";
/// The folder of the done records.
pub const LOG: &str = "okf/log";
/// The field of a log entry that names the task it did.
pub const FIELD: &str = "recurring";

fn is_task_key(key: &str) -> bool {
    !key.is_empty()
        && !key.starts_with('-')
        && !key.ends_with('-')
        && key
            .chars()
            .all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-')
}

fn task_of(row: &[String], at: [usize; 4]) -> Result<Recurring, String> {
    let cell = |index: usize| row.get(index).cloned().unwrap_or_default();
    let task = cell(at[0]);
    if !is_task_key(&task) {
        return Err(format!("task `{task}`: lower case, digits and `-` only"));
    }
    let every = cell(at[1])
        .parse::<i64>()
        .ok()
        .filter(|days| *days >= 1)
        .ok_or_else(|| format!("task `{task}`: `Every (days)` must be a whole number from 1"))?;
    let first_due = cell(at[2]);
    if first_due.len() != 10 || day_of(&first_due).is_none() {
        return Err(format!("task `{task}`: `First due` must be YYYY-MM-DD"));
    }
    Ok(Recurring {
        task,
        every,
        first_due,
        what: cell(at[3]),
        last_done: None,
    })
}

/// The tasks of the table under `# Tasks`, in the order of the table.
///
/// # Errors
///
/// A missing section, table or column, a bad cell, a task listed twice.
pub fn parse(text: &str) -> Result<Vec<Recurring>, String> {
    let rows: Vec<Vec<String>> = section(text, "Tasks")?
        .into_iter()
        .filter(|line| line.trim_start().starts_with('|'))
        .map(cells)
        .collect();
    let header = rows.first().ok_or("table under `# Tasks` not found")?;
    let at = [
        column(header, "Task")?,
        column(header, "Every (days)")?,
        column(header, "First due")?,
        column(header, "What")?,
    ];
    let mut tasks: Vec<Recurring> = Vec::new();
    for row in rows.iter().skip(2) {
        let task = task_of(row, at)?;
        if tasks.iter().any(|known| known.task == task.task) {
            return Err(format!("task `{}` is listed twice", task.task));
        }
        tasks.push(task);
    }
    if tasks.is_empty() {
        return Err("table under `# Tasks` has no task".to_owned());
    }
    Ok(tasks)
}

/// The task and the day of a log entry that records a recurring task; None
/// for any other file.
///
/// # Errors
///
/// A done record without a valid `date`: it would leave the task due forever.
pub fn done_of(text: &str) -> Result<Option<(String, String)>, String> {
    let Ok(doc) = crate::frontmatter::parse(text) else {
        return Ok(None);
    };
    let Some(task) = doc.fields.get(FIELD) else {
        return Ok(None);
    };
    let date = doc.fields.get("date").copied().unwrap_or_default();
    let day = date.get(..10).filter(|day| day_of(day).is_some());
    day.map(|day| Some(((*task).to_owned(), day.to_owned())))
        .ok_or_else(|| format!("`{FIELD}: {task}` without a valid `date` (`{date}`)"))
}

/// The name of the package of a task, and of its context pack.
#[must_use]
pub fn package_of(task: &str) -> String {
    format!("recurring-{task}")
}

/// The tasks with the latest day of their done records.
///
/// # Errors
///
/// A log entry that names a task the table does not list.
pub fn with_done(mut tasks: Vec<Recurring>, logs: &[(String, String)]) -> Result<Vec<Recurring>, String> {
    let mut latest: BTreeMap<String, String> = BTreeMap::new();
    for (name, text) in logs {
        let Some((task, day)) = done_of(text).map_err(|error| format!("{LOG}/{name}: {error}"))? else {
            continue;
        };
        if !tasks.iter().any(|known| known.task == task) {
            return Err(format!("{LOG}/{name}: `{FIELD}: {task}` is no task of {PAGE}"));
        }
        let entry = latest.entry(task).or_default();
        *entry = std::cmp::max(std::mem::take(entry), day);
    }
    for task in &mut tasks {
        task.last_done = latest.remove(&task.task);
    }
    Ok(tasks)
}

/// The tasks of the checkout at `root` with their done records.
///
/// # Errors
///
/// An unreadable page or log folder, a broken table, an unknown task in the log.
pub fn read(root: &Path) -> Result<Vec<Recurring>, String> {
    let page = std::fs::read_to_string(root.join(PAGE)).map_err(|error| format!("{PAGE}: {error}"))?;
    let tasks = parse(&page).map_err(|error| format!("{PAGE}: {error}"))?;
    let mut logs = Vec::new();
    for entry in std::fs::read_dir(root.join(LOG))
        .map_err(|error| format!("{LOG}: {error}"))?
        .filter_map(Result::ok)
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().extension().is_some_and(|extension| extension == "md") {
            let text = std::fs::read_to_string(entry.path()).map_err(|error| format!("{LOG}/{name}: {error}"))?;
            logs.push((name, text));
        }
    }
    logs.sort();
    with_done(tasks, &logs)
}

/// The day number of the due day: last done + every, else the first due day.
#[must_use]
pub fn due_day(task: &Recurring) -> Option<i64> {
    match &task.last_done {
        Some(done) => Some(day_of(done)? + task.every),
        None => day_of(&task.first_due),
    }
}

/// The branch of the pull request of a task.
#[must_use]
pub fn branch_of(task: &str) -> String {
    format!("claude/recurring-{task}")
}

fn pull_of(task: &str, pulls: &[Pull]) -> Option<u64> {
    let branch = branch_of(task);
    pulls
        .iter()
        .filter(|pull| pull.branch == branch)
        .map(|pull| pull.number)
        .min()
}

/// The state of every task, the earliest due day first, then the table order.
#[must_use]
pub fn lines_of(snapshot: &Snapshot) -> Vec<RecurringLine> {
    let Some(today) = day_of(&snapshot.moment) else {
        return Vec::new();
    };
    let mut lines: Vec<RecurringLine> = snapshot
        .recurring
        .iter()
        .filter_map(|task| {
            let due = due_day(task)?;
            Some(RecurringLine {
                task: task.task.clone(),
                due: iso(due * 86_400)[..10].to_owned(),
                overdue: today - due,
                pull: pull_of(&task.task, &snapshot.pulls),
            })
        })
        .collect();
    lines.sort_by_key(|line| std::cmp::Reverse(line.overdue));
    lines
}

/// A due task without a pull request is a buildable entry of stage 2, wave 1.
#[must_use]
pub fn entries_of(lines: &[RecurringLine]) -> Vec<Entry> {
    lines
        .iter()
        .filter(|line| line.overdue >= 0 && line.pull.is_none())
        .map(|line| Entry {
            kind: EntryKind::Recurring,
            number: None,
            key: line.task.clone(),
            title: format!("Recurring task {}", line.task),
            stage: 2,
            reason: format!("recurring task due since {}", line.due),
            wave: 1,
            bundle: None,
            date: line.due.clone(),
            domains: Vec::new(),
            parent: None,
            started: false,
            closing: false,
            rank: super::model::Rank::default(),
        })
        .collect()
}

/// The task a branch works on: `claude/recurring-<task>`.
#[must_use]
pub fn task_of_branch(branch: &str) -> Option<&str> {
    branch.strip_prefix("claude/recurring-")
}

/// A pull request from the branch of a task adds its done record: one of
/// `added` (path, text) is a log entry `recurring: <task>`. Other branches pass.
///
/// # Errors
///
/// The branch of a task without its done record.
pub fn check_closes(branch: &str, added: &[(String, String)]) -> Result<(), String> {
    let Some(task) = task_of_branch(branch) else {
        return Ok(());
    };
    let closes = added.iter().any(|(path, text)| {
        path.starts_with(&format!("{LOG}/")) && done_of(text).ok().flatten().is_some_and(|(done, _)| done == task)
    });
    closes.then_some(()).ok_or_else(|| {
        format!("branch {branch}: add the done record, a new {LOG}/<date>-{task}.md with `{FIELD}: {task}` ({PAGE})")
    })
}

/// The lines of the context pack of a recurring package.
#[must_use]
pub fn pack_lines(work: &Package, snapshot: &Snapshot) -> Vec<String> {
    let Some(task) = snapshot
        .recurring
        .iter()
        .find(|task| package_of(&task.task) == work.name)
    else {
        return Vec::new();
    };
    let done = task.last_done.as_deref().unwrap_or("never");
    vec![
        String::new(),
        "## Recurring task".to_owned(),
        String::new(),
        format!(
            "- Task `{}`, every {} days, last done {done} ({PAGE})",
            task.task, task.every
        ),
        format!("- What: {}", task.what),
        "- Every finding becomes a deterministic test or CI check (okf/ops/standing-rules.md).".to_owned(),
        format!(
            "- Done record: a new log entry `{LOG}/<date>-{}.md` with `{FIELD}: {}`; label the pull request `infrastructure`.",
            task.task, task.task
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::model::PackageKind;

    const PAGE_TEXT: &str = "# Decisions\n\ntext\n\n# Tasks\n\n| Task | Every (days) | First due | What |\n|---|---|---|---|\n| audit | 30 | 2026-12-09 | Look. |\n| deps | 14 | 2026-12-11 | Update. |\n\n# Done record\n\n| x |\n";

    fn task(key: &str, every: i64, first: &str, done: Option<&str>) -> Recurring {
        Recurring {
            task: key.to_owned(),
            every,
            first_due: first.to_owned(),
            what: String::new(),
            last_done: done.map(str::to_owned),
        }
    }

    fn log(task: &str, date: &str) -> String {
        format!("---\ntype: log-entry\ndate: {date}\nkind: Update\nrecurring: {task}\n---\n\nDone.\n")
    }

    #[test]
    fn task_keys() {
        assert!(is_task_key("security-audit"));
        assert!(is_task_key("a1"));
        for bad in ["", "-a", "a-", "A", "a_b", "a b", "ä"] {
            assert!(!is_task_key(bad), "{bad}");
        }
    }

    #[test]
    fn parses_the_table_only_under_tasks() {
        let tasks = parse(PAGE_TEXT).unwrap();
        assert_eq!(
            tasks,
            vec![
                Recurring {
                    what: "Look.".to_owned(),
                    ..task("audit", 30, "2026-12-09", None)
                },
                Recurring {
                    what: "Update.".to_owned(),
                    ..task("deps", 14, "2026-12-11", None)
                },
            ]
        );
    }

    #[test]
    fn rejects_a_bad_row() {
        let cases = [
            ("| audit | 1 | 2026-12-09 | x |", "listed twice"),
            ("| Deps | 1 | 2026-12-09 | x |", "lower case"),
            ("| deps | 0 | 2026-12-09 | x |", "from 1"),
            ("| deps | x | 2026-12-09 | x |", "from 1"),
            ("| deps | 1 | 2026-13-09 | x |", "YYYY-MM-DD"),
            ("| deps | 1 | 2026-12-09T00:00 | x |", "YYYY-MM-DD"),
            ("| deps | 1 |", "YYYY-MM-DD"),
        ];
        for (row, expected) in cases {
            let text = PAGE_TEXT.replace("| deps | 14 | 2026-12-11 | Update. |", row);
            let error = parse(&text).unwrap_err();
            assert!(error.contains(expected), "{row}: {error}");
        }
    }

    #[test]
    fn rejects_a_missing_table() {
        assert_eq!(parse("# Other\n"), Err("section `# Tasks` not found".to_owned()));
        assert_eq!(
            parse("# Tasks\n\nno table\n"),
            Err("table under `# Tasks` not found".to_owned())
        );
        assert_eq!(
            parse("# Tasks\n\n| Task | Every (days) | First due | What |\n|---|---|---|---|\n"),
            Err("table under `# Tasks` has no task".to_owned())
        );
        assert_eq!(
            parse("# Tasks\n\n| Task | Every | First due | What |\n"),
            Err("table has no column `Every (days)`".to_owned())
        );
    }

    #[test]
    fn reads_done_records() {
        assert_eq!(
            done_of(&log("audit", "2026-12-09T09:15")),
            Ok(Some(("audit".to_owned(), "2026-12-09".to_owned())))
        );
        assert_eq!(
            done_of("---\ntype: log-entry\ndate: 2026-12-09T09:15\n---\n\nx\n"),
            Ok(None)
        );
        assert_eq!(done_of("no front matter"), Ok(None));
        for (text, date) in [
            (log("audit", "2026-12"), "2026-12"),
            (log("audit", "2026-12-xxT00:00"), "2026-12-xxT00:00"),
            ("---\nrecurring: audit\n---\n".to_owned(), ""),
        ] {
            assert_eq!(
                done_of(&text),
                Err(format!("`recurring: audit` without a valid `date` (`{date}`)"))
            );
        }
    }

    #[test]
    fn the_latest_done_record_counts() {
        let tasks = vec![
            task("audit", 30, "2026-12-09", None),
            task("deps", 14, "2026-12-11", None),
        ];
        let logs = vec![
            ("a.md".to_owned(), log("audit", "2026-12-20T10:00")),
            ("b.md".to_owned(), log("audit", "2027-01-05T10:00")),
            ("c.md".to_owned(), log("audit", "2026-12-25T10:00")),
            ("d.md".to_owned(), "---\ntype: log-entry\n---\n\nx\n".to_owned()),
        ];
        let done = with_done(tasks, &logs).unwrap();
        assert_eq!(done[0].last_done.as_deref(), Some("2027-01-05"));
        assert_eq!(done[1].last_done, None);
        let unknown = with_done(done, &[("e.md".to_owned(), log("other", "2026-12-20T10:00"))]);
        assert_eq!(
            unknown,
            Err(format!("{LOG}/e.md: `recurring: other` is no task of {PAGE}"))
        );
        let undated = with_done(
            Vec::new(),
            &[("f.md".to_owned(), "---\nrecurring: audit\n---\n".to_owned())],
        );
        assert_eq!(
            undated,
            Err(format!("{LOG}/f.md: `recurring: audit` without a valid `date` (``)"))
        );
    }

    #[test]
    fn due_day_from_the_last_run_or_the_first_due_day() {
        assert_eq!(due_day(&task("a", 30, "2026-12-09", None)), day_of("2026-12-09"));
        assert_eq!(
            due_day(&task("a", 30, "2026-12-09", Some("2026-12-20"))),
            day_of("2027-01-19")
        );
        assert_eq!(due_day(&task("a", 30, "x", None)), None);
        assert_eq!(due_day(&task("a", 30, "2026-12-09", Some("x"))), None);
    }

    fn snapshot(moment: &str, tasks: Vec<Recurring>, pulls: Vec<Pull>) -> Snapshot {
        Snapshot {
            moment: moment.to_owned(),
            recurring: tasks,
            pulls,
            ..Snapshot::default()
        }
    }

    #[test]
    fn due_tasks_become_entries_the_most_overdue_first() {
        let tasks = vec![
            task("later", 14, "2026-12-11", None),
            task("today", 14, "2026-12-10", None),
            task("old", 30, "2026-12-01", Some("2026-11-01")),
            task("bad", 30, "x", None),
        ];
        let pull = Pull {
            number: 7,
            branch: branch_of("taken"),
            ..Pull::default()
        };
        let taken = task("taken", 14, "2026-12-01", None);
        let data = snapshot("2026-12-10T23:59:00Z", [tasks, vec![taken]].concat(), vec![pull]);
        let lines = lines_of(&data);
        let view: Vec<(&str, &str, i64, Option<u64>)> = lines
            .iter()
            .map(|line| (line.task.as_str(), line.due.as_str(), line.overdue, line.pull))
            .collect();
        assert_eq!(
            view,
            vec![
                ("old", "2026-12-01", 9, None),
                ("taken", "2026-12-01", 9, Some(7)),
                ("today", "2026-12-10", 0, None),
                ("later", "2026-12-11", -1, None),
            ]
        );
        let entries = entries_of(&lines);
        let keys: Vec<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
        assert_eq!(keys, vec!["old", "today"]);
        let first = &entries[0];
        assert_eq!(
            (first.kind, first.stage, first.wave, first.number),
            (EntryKind::Recurring, 2, 1, None)
        );
        assert_eq!(first.title, "Recurring task old");
        assert_eq!(first.reason, "recurring task due since 2026-12-01");
        assert_eq!(first.date, "2026-12-01");
        assert_eq!(
            lines_of(&snapshot("x", vec![task("a", 1, "2026-12-01", None)], Vec::new())),
            Vec::new()
        );
    }

    #[test]
    fn the_lowest_pull_request_of_a_task_counts() {
        let pull = |number| Pull {
            number,
            branch: branch_of("a"),
            ..Pull::default()
        };
        let other = Pull {
            number: 1,
            branch: "claude/recurring-a-2".to_owned(),
            ..Pull::default()
        };
        assert_eq!(pull_of("a", &[pull(9), other, pull(4)]), Some(4));
        assert_eq!(pull_of("b", &[pull(9)]), None);
    }

    #[test]
    fn pack_lines_name_the_task_and_the_done_record() {
        let mut found = task("audit", 30, "2026-12-09", Some("2026-12-01"));
        found.what = "Look.".to_owned();
        let data = snapshot("2026-12-10", vec![found], Vec::new());
        let work = |name: &str| Package {
            name: name.to_owned(),
            kind: PackageKind::New,
            pull: None,
            branch: None,
            issues: Vec::new(),
            stage: Some(2),
            bundle: None,
            reason: String::new(),
            note: String::new(),
            pack: String::new(),
            tokens: 0,
            warning: None,
        };
        let lines = pack_lines(&work("recurring-audit"), &data);
        assert_eq!(lines[1], "## Recurring task");
        assert_eq!(
            lines[3],
            format!("- Task `audit`, every 30 days, last done 2026-12-01 ({PAGE})")
        );
        assert_eq!(lines[4], "- What: Look.");
        assert!(lines[6].contains("`okf/log/<date>-audit.md` with `recurring: audit`"));
        assert_eq!(pack_lines(&work("recurring-none"), &data), Vec::<String>::new());
        assert_eq!(pack_lines(&work("issue-1"), &data), Vec::<String>::new());
        let never = snapshot("2026-12-10", vec![task("audit", 30, "2026-12-09", None)], Vec::new());
        assert!(pack_lines(&work("recurring-audit"), &never)[3].contains("last done never"));
    }

    #[test]
    fn the_branch_of_a_task_adds_its_done_record() {
        let added = |path: &str, text: String| vec![(path.to_owned(), text)];
        let record = log("audit", "2026-12-20T10:00");
        assert_eq!(task_of_branch("claude/recurring-audit"), Some("audit"));
        assert_eq!(task_of_branch("claude/other"), None);
        assert_eq!(check_closes("claude/other", &[]), Ok(()));
        let branch = "claude/recurring-audit";
        assert_eq!(
            check_closes(branch, &added("okf/log/2026-12-20-audit.md", record.clone())),
            Ok(())
        );
        let missing = Err(format!(
            "branch {branch}: add the done record, a new {LOG}/<date>-audit.md with `recurring: audit` ({PAGE})"
        ));
        assert_eq!(check_closes(branch, &[]), missing);
        assert_eq!(
            check_closes(branch, &added("docs/2026-12-20-audit.md", record)),
            missing
        );
        let other = log("deps", "2026-12-20T10:00");
        assert_eq!(check_closes(branch, &added("okf/log/x.md", other)), missing);
        assert_eq!(package_of("audit"), "recurring-audit");
    }

    #[test]
    fn reads_a_checkout() {
        let root = std::env::temp_dir().join(format!("recurring-{}", std::process::id()));
        std::fs::create_dir_all(root.join("okf/ops")).unwrap();
        assert!(read(&root).unwrap_err().starts_with(PAGE));
        std::fs::write(root.join(PAGE), "# Tasks\n").unwrap();
        assert!(read(&root).unwrap_err().contains("not found"));
        std::fs::write(root.join(PAGE), PAGE_TEXT).unwrap();
        assert!(read(&root).unwrap_err().starts_with(LOG));
        std::fs::create_dir_all(root.join(LOG)).unwrap();
        std::fs::write(
            root.join(LOG).join("2026-12-20-audit.md"),
            log("audit", "2026-12-20T10:00"),
        )
        .unwrap();
        std::fs::write(root.join(LOG).join("notes.txt"), log("other", "2026-12-20T10:00")).unwrap();
        let tasks = read(&root).unwrap();
        assert_eq!(tasks[0].last_done.as_deref(), Some("2026-12-20"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// The page and the update log of this repository are consistent: the
    /// table parses and every done record names a task of it.
    #[test]
    fn the_repository_page_and_log_agree() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let tasks = read(&root).unwrap();
        assert!(tasks.iter().any(|task| task.task == "security-audit"));
    }
}
