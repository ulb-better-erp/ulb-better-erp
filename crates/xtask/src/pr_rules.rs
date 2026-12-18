//! The pull request rules of the way of working (okf/ops/way-of-working.md),
//! checked by `cargo xtask pr-rules`.

/// Hours from the first commit until the pull request must be in the queue.
const MAX_AGE_HOURS: i64 = 24;
/// Changed lines above which the check warns.
const SOFT_LINES: u64 = 1_500;
/// The trailer that records the approval of a test change.
const TEST_TRAILER: &str = "Test-change-approved-by: opus-review";

/// One commit of the pull request.
#[derive(Debug, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub author_time: i64,
    pub message: String,
}

/// One line of `git diff --numstat`.
#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub added: u64,
    pub deleted: u64,
    pub path: String,
}

/// What the check reads.
#[derive(Debug)]
pub struct Input {
    pub body: String,
    pub commits: Vec<Commit>,
    pub changes: Vec<Change>,
    pub now: i64,
    pub branch: String,
    pub auto_merge: bool,
}

/// Findings: errors fail the run, warnings are only printed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Findings {
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Records separated by U+001E, fields by U+001F: sha, author time, message.
pub fn parse_commits(text: &str) -> Vec<Commit> {
    text.split('\u{1e}')
        .filter_map(|record| {
            let mut fields = record.trim_start_matches('\n').splitn(3, '\u{1f}');
            let sha = fields.next()?.trim().to_owned();
            let author_time = fields.next()?.trim().parse().ok()?;
            let message = fields.next().unwrap_or_default().to_owned();
            (!sha.is_empty()).then_some(Commit {
                sha,
                author_time,
                message,
            })
        })
        .collect()
}

/// `added<TAB>deleted<TAB>path`; binary files (`-`) count as 0.
pub fn parse_numstat(text: &str) -> Vec<Change> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            let added = fields.next()?.parse().unwrap_or(0);
            let deleted = fields.next()?.parse().unwrap_or(0);
            let path = fields.next()?.trim().to_owned();
            (!path.is_empty()).then_some(Change { added, deleted, path })
        })
        .collect()
}

pub fn check(input: &Input) -> Findings {
    let mut findings = Findings::default();
    if exempt(&input.branch) {
        return findings;
    }
    closing_keywords(input, &mut findings);
    docs_and_code(input, &mut findings);
    age(input, &mut findings);
    size(input, &mut findings);
    test_changes(input, &mut findings);
    findings
}

/// Renovate and the release pull request follow their own rules.
fn exempt(branch: &str) -> bool {
    branch.starts_with("renovate/") || branch.starts_with("release/")
}

fn closing_keywords(input: &Input, findings: &mut Findings) {
    if let Some(found) = closing_reference(&input.body) {
        findings.errors.push(format!(
            "The description closes an issue (\"{found}\"): write \"Part of #N\"; the issue closes at acceptance (okf/ops/way-of-working.md)."
        ));
    }
    for commit in &input.commits {
        if let Some(found) = closing_reference(&commit.message) {
            findings.errors.push(format!(
                "Commit {} closes an issue (\"{found}\"): write \"Part of #N\" (okf/ops/way-of-working.md).",
                short(&commit.sha)
            ));
        }
    }
}

const CLOSING: [&str; 9] = [
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];

/// The first GitHub closing reference in `text`: a keyword, an optional
/// colon, white space, then `#N` or `owner/repo#N`, as GitHub reads it.
pub fn closing_reference(text: &str) -> Option<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.windows(2).find_map(|pair| {
        let keyword = pair[0]
            .trim_end_matches(':')
            .trim_start_matches(|c: char| !c.is_alphanumeric());
        let target = pair[1].trim_end_matches(|c: char| !c.is_ascii_digit());
        (CLOSING.contains(&keyword.to_ascii_lowercase().as_str()) && issue_reference(target))
            .then(|| format!("{} {}", pair[0], target))
    })
}

fn issue_reference(word: &str) -> bool {
    // GitHub closes on an issue URL too: https://github.com/<owner>/<repo>/issues/<n>.
    if let Some(path) = word.strip_prefix("https://github.com/") {
        let parts: Vec<&str> = path.split('/').collect();
        return matches!(parts.as_slice(), [_, _, "issues", number] if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()));
    }
    // `word` ends with a digit (the caller trims), so the number is never empty.
    let Some((repo, number)) = word.rsplit_once('#') else {
        return false;
    };
    (repo.is_empty() || repo.contains('/')) && number.chars().all(|c| c.is_ascii_digit())
}

/// Paths that are documentation for the "Detect changes" job, too.
fn is_doc(path: &str) -> bool {
    path.starts_with("okf/")
        || path.starts_with("changes/")
        || path.starts_with(".github/ISSUE_TEMPLATE/")
        || path == ".github/PULL_REQUEST_TEMPLATE.md"
        || (!path.contains('/') && path.to_ascii_lowercase().ends_with(".md"))
}

fn docs_and_code(input: &Input, findings: &mut Findings) {
    // The branch of a recurring task adds its done record in okf/log (okf/ops/recurring.md).
    let recurring = input.branch.starts_with("claude/recurring-");
    let okf = input
        .changes
        .iter()
        .filter(|change| change.path.starts_with("okf/") && !is_acceptance_page(&change.path))
        .any(|change| !(recurring && change.path.starts_with("okf/log/")));
    let code = input.changes.iter().find(|change| !is_doc(&change.path));
    if let (true, Some(code)) = (okf, code) {
        findings.errors.push(format!(
            "Documentation and code in one pull request ({} and okf/): put the okf/ changes into their own pull request (okf/ops/way-of-working.md).",
            code.path
        ));
    }
}

/// The release scope of the criteria (`test` / `gap #n`) moves with the
/// tests that prove them: `requirement-tests` fails a `gap` row that has a
/// test and a `test` row without one, so the row and the test can only
/// change in the same pull request (found 2026-12-17 with #421; until this
/// landed, code pull requests dropped their `// req:` markers, and the OKR
/// criteria of #98 and #99 stayed gaps after their code merged).
fn is_acceptance_page(path: &str) -> bool {
    path.strip_prefix("okf/requirements/acceptance")
        .and_then(|rest| rest.strip_suffix(".md"))
        .is_some_and(|area| area.is_empty() || (area.starts_with('-') && !area.contains('/')))
}

fn age(input: &Input, findings: &mut Findings) {
    if input.auto_merge {
        return;
    }
    let Some(first) = input.commits.iter().map(|commit| commit.author_time).min() else {
        return;
    };
    let hours = (input.now - first) / 3600;
    if hours >= MAX_AGE_HOURS {
        findings.errors.push(format!(
            "The first commit is {hours} hours old: a pull request is in the merge queue within {MAX_AGE_HOURS} hours of its first commit, otherwise it is split (okf/ops/way-of-working.md)."
        ));
    }
}

/// Lock files, the OKF and generated fixtures do not count as lines to review.
fn counts_for_size(path: &str) -> bool {
    !(path.ends_with("Cargo.lock")
        || path.ends_with("package-lock.json")
        || path.starts_with("okf/")
        || path.starts_with("tests/fixtures/"))
}

fn size(input: &Input, findings: &mut Findings) {
    let lines: u64 = input
        .changes
        .iter()
        .filter(|change| counts_for_size(&change.path))
        .map(|change| change.added + change.deleted)
        .sum();
    if lines > SOFT_LINES {
        findings.warnings.push(format!(
            "{lines} changed lines, above the soft mark of {SOFT_LINES}: consider splitting so the review stays manageable (okf/ops/way-of-working.md)."
        ));
    }
}

/// A test file by its path; inline `#[cfg(test)]` modules are not seen.
pub fn is_test_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    !path.starts_with("tests/fixtures/")
        && (path.starts_with("tests/")
            || path.contains("/tests/")
            || name == "tests.rs"
            || name.ends_with("_tests.rs")
            || name.ends_with("_test.rs")
            || name.ends_with(".test.ts")
            || name.ends_with(".test.tsx")
            || name.ends_with(".spec.ts"))
}

fn test_changes(input: &Input, findings: &mut Findings) {
    let changed: Vec<&str> = input
        .changes
        .iter()
        .filter(|change| change.deleted > 0 && is_test_file(&change.path))
        .map(|change| change.path.as_str())
        .collect();
    let approved = input
        .commits
        .iter()
        .any(|commit| commit.message.lines().any(|line| line.trim() == TEST_TRAILER));
    if !changed.is_empty() && !approved {
        findings.errors.push(format!(
            "Existing tests change ({}): a commit needs the trailer \"{TEST_TRAILER}\" after the Opus subagent approved it (okf/ops/way-of-working.md).",
            changed.join(", ")
        ));
    }
}

fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: i64 = 3600;

    fn commit(time: i64, message: &str) -> Commit {
        Commit {
            sha: "0123456789abcdef".into(),
            author_time: time,
            message: message.into(),
        }
    }

    fn change(added: u64, deleted: u64, path: &str) -> Change {
        Change {
            added,
            deleted,
            path: path.into(),
        }
    }

    fn input(changes: Vec<Change>) -> Input {
        Input {
            body: "Part of #12".into(),
            commits: vec![commit(0, "feat: something\n\nPart of #12")],
            changes,
            now: HOUR,
            branch: "claude/project-thread-x".into(),
            auto_merge: false,
        }
    }

    #[test]
    fn a_clean_pull_request_passes() {
        assert_eq!(check(&input(vec![change(10, 2, "src/lib.rs")])), Findings::default());
    }

    #[test]
    fn every_closing_keyword_form_is_found() {
        for keyword in CLOSING {
            for text in [
                format!("{keyword} #4"),
                format!("{} #4", keyword.to_uppercase()),
                format!("{keyword}: #4"),
                format!("text ({keyword} #4)."),
                format!("{keyword} acme/app#4"),
                format!("{keyword} https://github.com/acme/app/issues/4"),
            ] {
                assert!(closing_reference(&text).is_some(), "{text}");
            }
        }
    }

    #[test]
    fn part_of_and_plain_words_are_no_closing_reference() {
        for text in [
            "Part of #4",
            "fixes the bug of #4",
            "fix #",
            "closes #abc",
            "closing #4",
            "prefix #4",
            "Refs #4 (#431)",
            "closes foo#4",
            "closes #ab4",
            "closes https://github.com/acme/app/pull/4",
            "closes https://github.com/acme/issues/4",
            "closes https://example.org/acme/app/issues/4",
        ] {
            assert_eq!(closing_reference(text), None, "{text}");
        }
    }

    #[test]
    fn closing_in_body_or_commit_fails() {
        let mut body = input(vec![]);
        body.body = "Closes #12".into();
        assert_eq!(check(&body).errors.len(), 1);
        let mut commits = input(vec![]);
        commits.commits.push(commit(0, "fix: x\n\nFixes #12"));
        let errors = check(&commits).errors;
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("0123456789ab"), "{errors:?}");
    }

    #[test]
    fn docs_and_code_together_fail() {
        let findings = check(&input(vec![change(1, 0, "okf/ops/ci.md"), change(1, 0, "src/lib.rs")]));
        assert_eq!(findings.errors.len(), 1);
        assert!(findings.errors[0].contains("src/lib.rs"));
    }

    #[test]
    fn docs_alone_code_with_fragments_and_root_markdown_pass() {
        let docs = vec![
            change(1, 0, "okf/ops/ci.md"),
            change(1, 0, "AGENTS.md"),
            change(1, 0, ".github/PULL_REQUEST_TEMPLATE.md"),
            change(1, 0, ".github/ISSUE_TEMPLATE/bug.yml"),
            change(1, 0, "changes/x.md"),
        ];
        assert_eq!(check(&input(docs)).errors, Vec::<String>::new());
        let code = vec![
            change(1, 0, "src/lib.rs"),
            change(1, 0, "changes/x.md"),
            change(1, 0, "README.md"),
        ];
        assert_eq!(check(&input(code)).errors, Vec::<String>::new());
        for code in ["Cargo.toml", "src/notes.md"] {
            let mixed = input(vec![change(1, 0, "okf/ops/ci.md"), change(1, 0, code)]);
            assert_eq!(check(&mixed).errors.len(), 1, "{code}");
        }
    }

    #[test]
    fn an_acceptance_page_goes_with_the_tests_it_marks() {
        for page in [
            "okf/requirements/acceptance.md",
            "okf/requirements/acceptance-bi-pipelines.md",
        ] {
            let with_tests = input(vec![change(1, 1, page), change(40, 0, "tests/bi.rs")]);
            assert_eq!(check(&with_tests).errors, Vec::<String>::new(), "{page}");
        }
        for page in [
            "okf/requirements/bi-pipelines.md",
            "okf/requirements/acceptance-x/y.md",
            "okf/requirements/acceptance-x.txt",
            "okf/requirements/acceptanceX.md",
        ] {
            let mixed = input(vec![change(1, 0, page), change(40, 0, "tests/bi.rs")]);
            assert_eq!(check(&mixed).errors.len(), 1, "{page}");
        }
    }

    #[test]
    fn a_recurring_branch_may_add_its_done_record_but_no_other_okf_page() {
        let mut log = input(vec![
            change(5, 0, "okf/log/2026-12-17-audit.md"),
            change(1, 0, "src/lib.rs"),
        ]);
        log.branch = "claude/recurring-security-audit".into();
        assert_eq!(check(&log).errors, Vec::<String>::new());
        log.changes.push(change(1, 0, "okf/ops/ci.md"));
        assert_eq!(check(&log).errors.len(), 1);
    }

    #[test]
    fn the_age_limit_is_24_hours_from_the_oldest_commit() {
        let mut young = input(vec![]);
        young.commits = vec![commit(10 * HOUR, "a"), commit(HOUR, "b")];
        young.now = HOUR + 24 * HOUR - 1;
        assert_eq!(check(&young).errors, Vec::<String>::new());
        young.now = HOUR + 24 * HOUR;
        let errors = check(&young).errors;
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("24 hours old"), "{errors:?}");
    }

    #[test]
    fn auto_merge_on_stops_the_clock() {
        let mut waiting = input(vec![]);
        waiting.now = 100 * HOUR;
        waiting.auto_merge = true;
        assert_eq!(check(&waiting).errors, Vec::<String>::new());
    }

    #[test]
    fn no_commits_means_no_age() {
        let mut empty = input(vec![]);
        empty.commits.clear();
        empty.now = 100 * HOUR;
        assert_eq!(check(&empty).errors, Vec::<String>::new());
    }

    #[test]
    fn above_1500_lines_only_warns_and_lock_files_okf_fixtures_do_not_count() {
        let at_mark = input(vec![change(1_000, 500, "src/a.rs")]);
        assert_eq!(check(&at_mark), Findings::default());
        let above = input(vec![change(1_000, 501, "src/a.rs")]);
        let findings = check(&above);
        assert_eq!(findings.errors, Vec::<String>::new());
        assert_eq!(findings.warnings.len(), 1);
        assert!(findings.warnings[0].starts_with("1501 changed lines"));
        let ignored = input(vec![
            change(1_000, 0, "src/a.rs"),
            change(9_000, 9_000, "Cargo.lock"),
            change(9_000, 0, "e2e/package-lock.json"),
            change(9_000, 0, "tests/fixtures/demo.txt"),
        ]);
        assert_eq!(check(&ignored).warnings, Vec::<String>::new());
    }

    #[test]
    fn test_files_are_recognised_by_path() {
        for path in [
            "tests/image_sources.rs",
            "crates/xtask/tests/workflows.rs",
            "crates/xtask/src/okf_format_tests.rs",
            "crates/xtask/src/queue/tests.rs",
            "src/a_test.rs",
            "e2e/tests/board.spec.ts",
            "resources/js/a.test.ts",
            "resources/js/a.test.tsx",
        ] {
            assert!(is_test_file(path), "{path}");
        }
        for path in ["src/lib.rs", "tests/fixtures/demo.txt", "resources/js/testing.ts"] {
            assert!(!is_test_file(path), "{path}");
        }
    }

    #[test]
    fn removed_test_lines_need_the_trailer_added_tests_do_not() {
        assert_eq!(
            check(&input(vec![change(40, 0, "tests/a.rs")])).errors,
            Vec::<String>::new()
        );
        let changed = input(vec![change(4, 1, "tests/a.rs")]);
        let errors = check(&changed).errors;
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("tests/a.rs"));
        let mut approved = changed;
        approved
            .commits
            .push(commit(0, &format!("test: adjust\n\n{TEST_TRAILER}\n")));
        assert_eq!(check(&approved).errors, Vec::<String>::new());
    }

    #[test]
    fn renovate_and_release_branches_are_exempt() {
        for branch in ["renovate/serde", "release/26.12.2"] {
            let mut pr = input(vec![change(1, 0, "okf/ops/ci.md"), change(1, 1, "tests/a.rs")]);
            pr.body = "Closes #1".into();
            pr.branch = branch.into();
            pr.now = 100 * HOUR;
            assert_eq!(check(&pr), Findings::default(), "{branch}");
        }
    }

    #[test]
    fn git_output_is_parsed() {
        let log = "abc\u{1f}100\u{1f}feat: x\n\nPart of #1\n\u{1e}\ndef\u{1f}50\u{1f}fix\u{1e}\n";
        assert_eq!(
            parse_commits(log),
            vec![
                Commit {
                    sha: "abc".into(),
                    author_time: 100,
                    message: "feat: x\n\nPart of #1\n".into()
                },
                Commit {
                    sha: "def".into(),
                    author_time: 50,
                    message: "fix".into()
                },
            ]
        );
        assert_eq!(
            parse_numstat("3\t1\tsrc/a.rs\n-\t-\timg.png\n\n"),
            vec![change(3, 1, "src/a.rs"), change(0, 0, "img.png")]
        );
    }
}
