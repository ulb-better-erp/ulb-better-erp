//! Release metadata from changelog fragments (`okf/ops/release.md`): the
//! next `CalVer` version, the German changelog section, and the notes of
//! one released version. Pure functions; `commands/release_*.rs` do the I/O.

use crate::frontmatter;

/// The section headings, in this order, for the fragment kinds of
/// `changes::KINDS`.
const SECTIONS: [(&str, &str); 3] = [("neu", "Neu"), ("geändert", "Geändert"), ("behoben", "Behoben")];

/// Title line of `CHANGELOG.md`.
pub const CHANGELOG_TITLE: &str = "# Änderungen";

/// Next version in `CalVer` `YY.M.MICRO` for the release month `year`/`month`
/// (four-digit year, month 1 to 12): one more than the highest MICRO of that
/// month among `tags`, starting at 1. Tags that are not versions are ignored.
#[must_use]
pub fn next_version(year: u32, month: u32, tags: &[String]) -> String {
    let prefix = (year % 100, month);
    let highest = tags
        .iter()
        .filter_map(|tag| parse_version(tag))
        .filter(|(yy, mm, _)| (*yy, *mm) == prefix)
        .map(|(_, _, micro)| micro)
        .max()
        .unwrap_or(0);
    format!("{}.{}.{}", prefix.0, prefix.1, highest + 1)
}

/// `YY.M.MICRO` as numbers; `None` for anything else (also with a `v`).
#[must_use]
pub fn parse_version(tag: &str) -> Option<(u32, u32, u32)> {
    let mut parts = tag.split('.');
    let mut number = || -> Option<u32> {
        let part = parts.next()?;
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let version = (number()?, number()?, number()?);
    (parts.next().is_none() && (1..=12).contains(&version.1)).then_some(version)
}

/// One changelog fragment: file name and content.
pub type Fragment = (String, String);

/// The changelog section of `version` released on `date` (`YYYY-MM-DD`):
/// fragments grouped by kind, sorted by file name inside a group, one list
/// item each with its reason line (`changes::REASON_PREFIX`, CHG-01).
///
/// # Errors
///
/// Fails when there is no fragment, or a fragment has no known `art` or no
/// `warum`; the message names the file.
pub fn section(version: &str, date: &str, fragments: &[Fragment]) -> Result<String, Vec<String>> {
    if fragments.is_empty() {
        return Err(vec![
            "no changelog fragments in changes/: nothing to release".to_owned(),
        ]);
    }
    let mut sorted: Vec<&Fragment> = fragments.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut problems = Vec::new();
    let mut groups: [Vec<String>; 3] = Default::default();
    for (name, text) in sorted {
        match frontmatter::parse(text) {
            Ok(doc) => match (
                SECTIONS
                    .iter()
                    .position(|(kind, _)| doc.fields.get("art") == Some(kind)),
                doc.fields
                    .get("warum")
                    .map(|reason| reason.trim())
                    .filter(|reason| !reason.is_empty()),
            ) {
                (Some(index), Some(reason)) => groups[index].push(item(doc.body, reason)),
                (None, _) => problems.push(format!("{name}: art is not one of neu, geändert, behoben")),
                (_, None) => problems.push(format!("{name}: front matter needs `warum`")),
            },
            Err(error) => problems.push(format!("{name}: {error}")),
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let mut out = format!("## {version} ({date})\n");
    for ((_, heading), items) in SECTIONS.iter().zip(&groups) {
        if !items.is_empty() {
            out.push_str("\n### ");
            out.push_str(heading);
            out.push_str("\n\n");
            for entry in items {
                out.push_str(entry);
            }
        }
    }
    Ok(out)
}

/// A list item: the fragment text joined into one line, then its reason.
fn item(body: &str, reason: &str) -> String {
    let line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("- {}\n{}{}\n", line(body), crate::changes::REASON_PREFIX, line(reason))
}

/// `CHANGELOG.md` with `section` as the newest entry below the title.
#[must_use]
pub fn prepend(changelog: &str, section: &str) -> String {
    let rest = changelog
        .strip_prefix(CHANGELOG_TITLE)
        .map_or(changelog, |rest| rest.trim_start_matches('\n'));
    let rest = rest.trim_end();
    if rest.is_empty() {
        format!("{CHANGELOG_TITLE}\n\n{section}")
    } else {
        format!("{CHANGELOG_TITLE}\n\n{section}\n{rest}\n")
    }
}

/// The body of the section of `version` in `changelog`, without its
/// heading; `None` when the version has no section.
#[must_use]
pub fn notes<'a>(changelog: &'a str, version: &str) -> Option<&'a str> {
    let heading = format!("## {version} (");
    let start = changelog.lines().position(|line| line.starts_with(&heading))?;
    let offset: usize = changelog.lines().take(start + 1).map(|line| line.len() + 1).sum();
    let body = changelog.get(offset..).unwrap_or("");
    let end = body.find("\n## ").unwrap_or(body.len());
    Some(body[..end].trim())
}

/// Whether the `publish` job of `release.yml` may release `version` (issue
/// #592): `version` is `CalVer` `YY.M.MICRO` and nothing else, the merged
/// pull request came from `release/<version>`, and the complete mutation run
/// on the commit is green.
///
/// # Errors
///
/// One message per broken condition.
pub fn publish_gate(version: &str, source_branch: Option<&str>, green_nightly: bool) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if parse_version(version).is_none() {
        errors.push(format!("VERSION {version:?} is not CalVer YY.M.MICRO"));
    }
    if source_branch != Some(format!("release/{version}").as_str()) {
        errors.push(format!(
            "the merged pull request came from {source_branch:?}, not from release/{version}"
        ));
    }
    if !green_nightly {
        errors.push("no green complete mutation run (mutation.yml) covering this commit".to_owned());
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

/// Login of the release app's bot user (app id 6120753, issue #592): the
/// only author a release pull request may have. Keep it in step with
/// `RELEASE_APP_ID`.
pub const RELEASE_APP_LOGIN: &str = "ube-release-app[bot]";

/// Whether `author`, the opener of a pull request, is the release app.
/// Exact match only; `None` is an unknown author.
///
/// # Errors
///
/// When the author is unknown or anyone but the release app.
pub fn release_author(author: Option<&str>) -> Result<(), Vec<String>> {
    if author == Some(RELEASE_APP_LOGIN) {
        Ok(())
    } else {
        Err(vec![format!(
            "the pull request was opened by {author:?}, not by {RELEASE_APP_LOGIN}"
        )])
    }
}

/// Whether the app behind `RELEASE_APP_ID` (its `slug`, as the token minted
/// for it reports) is the app whose bot login is `RELEASE_APP_LOGIN`.
///
/// # Errors
///
/// When `slug` plus `[bot]` is not `RELEASE_APP_LOGIN`.
pub fn release_app(slug: &str) -> Result<(), Vec<String>> {
    if format!("{slug}[bot]") == RELEASE_APP_LOGIN {
        Ok(())
    } else {
        Err(vec![format!(
            "RELEASE_APP_ID names the app {slug:?}, not {RELEASE_APP_LOGIN}; update RELEASE_APP_LOGIN or RELEASE_APP_ID"
        )])
    }
}

/// Whether `changed` (paths) contains `VERSION` or `CHANGELOG.md`, exactly.
#[must_use]
pub fn changes_release_files(changed: &[String]) -> bool {
    changed.iter().any(|file| file == "VERSION" || file == "CHANGELOG.md")
}

/// Whether a pull request may change `VERSION` or `CHANGELOG.md` (issue
/// #592): only from `release/<VERSION>` with a `CalVer` `VERSION`.
///
/// # Errors
///
/// When either file changed on any other head branch, or `VERSION` is not
/// `CalVer`.
pub fn version_change(changed_files: &[String], head_ref: &str, version_file: &str) -> Result<(), Vec<String>> {
    if !changes_release_files(changed_files) {
        return Ok(());
    }
    let version = version_file.trim();
    let mut errors = Vec::new();
    if parse_version(version).is_none() {
        errors.push(format!("VERSION {version:?} is not CalVer YY.M.MICRO"));
    }
    if head_ref != format!("release/{version}") {
        errors.push(format!(
            "VERSION or CHANGELOG.md change on branch {head_ref:?}; only release/{version} (the release app) may change them"
        ));
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(list: &[&str]) -> Vec<String> {
        list.iter().map(|tag| (*tag).to_owned()).collect()
    }

    fn fragment(name: &str, art: &str, body: &str) -> Fragment {
        (
            name.to_owned(),
            format!("---\nart: {art}\nwarum: Grund {name}.\n---\n\n{body}\n"),
        )
    }

    #[test]
    fn first_release_of_a_month_is_micro_one() {
        assert_eq!(next_version(2026, 12, &[]), "26.12.1");
        assert_eq!(next_version(2027, 1, &tags(&["26.12.4"])), "27.1.1");
    }

    #[test]
    fn next_micro_follows_the_highest_of_the_month() {
        let existing = tags(&[
            "26.12.1",
            "26.12.10",
            "26.12.2",
            "26.11.7",
            "v26.12.99",
            "26.12.x",
            "latest",
        ]);
        assert_eq!(next_version(2026, 12, &existing), "26.12.11");
    }

    #[test]
    fn versions_are_three_numbers_with_a_valid_month() {
        assert_eq!(parse_version("26.12.3"), Some((26, 12, 3)));
        for bad in [
            "v26.12.3",
            "26.13.1",
            "26.0.1",
            "26.12",
            "26.12.3.1",
            "26..1",
            "26.12.+1",
            "a.b.c",
        ] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
    }

    #[test]
    fn section_groups_by_kind_in_a_fixed_order() {
        let fragments = vec![
            fragment("b-fix.md", "behoben", "Ein Fehler\nist weg."),
            fragment("z-new.md", "neu", "Zweites Neues."),
            fragment("a-new.md", "neu", "Erstes Neues."),
            fragment("m-changed.md", "geändert", "Anders."),
        ];
        assert_eq!(
            section("26.12.1", "2026-12-08", &fragments),
            Ok("## 26.12.1 (2026-12-08)\n\n### Neu\n\n- Erstes Neues.\n  Warum: Grund a-new.md.\n- Zweites Neues.\n  Warum: Grund z-new.md.\n\n### Geändert\n\n- Anders.\n  Warum: Grund m-changed.md.\n\n### Behoben\n\n- Ein Fehler ist weg.\n  Warum: Grund b-fix.md.\n".to_owned())
        );
    }

    #[test]
    fn empty_groups_are_left_out() {
        let fragments = vec![fragment("x.md", "behoben", "Nur ein Fix.")];
        assert_eq!(
            section("26.12.2", "2026-12-09", &fragments),
            Ok("## 26.12.2 (2026-12-09)\n\n### Behoben\n\n- Nur ein Fix.\n  Warum: Grund x.md.\n".to_owned())
        );
    }

    #[test]
    fn no_fragments_or_bad_fragments_fail() {
        assert!(section("26.12.1", "2026-12-08", &[]).is_err());
        let bad = vec![
            fragment("a.md", "new", "x"),
            ("b.md".to_owned(), "no front matter".to_owned()),
            fragment("c.md", "neu", "ok"),
            ("d.md".to_owned(), "---\nart: neu\n---\nOhne Grund.\n".to_owned()),
        ];
        let problems = section("26.12.1", "2026-12-08", &bad).unwrap_err();
        assert_eq!(problems.len(), 3);
        assert!(problems[0].starts_with("a.md: "), "{problems:?}");
        assert!(problems[1].starts_with("b.md: "), "{problems:?}");
        assert_eq!(problems[2], "d.md: front matter needs `warum`");
    }

    #[test]
    fn prepend_puts_the_newest_section_first() {
        let first = prepend("", "## 26.12.1 (2026-12-08)\n\n- a\n");
        assert_eq!(first, "# Änderungen\n\n## 26.12.1 (2026-12-08)\n\n- a\n");
        let second = prepend(&first, "## 26.12.2 (2026-12-09)\n\n- b\n");
        assert_eq!(
            second,
            "# Änderungen\n\n## 26.12.2 (2026-12-09)\n\n- b\n\n## 26.12.1 (2026-12-08)\n\n- a\n"
        );
    }

    #[test]
    fn notes_returns_one_section_without_its_heading() {
        let changelog = "# Änderungen\n\n## 26.12.2 (2026-12-09)\n\n- b\n\n## 26.12.1 (2026-12-08)\n\n### Neu\n\n- a\n";
        assert_eq!(notes(changelog, "26.12.2"), Some("- b"));
        assert_eq!(notes(changelog, "26.12.1"), Some("### Neu\n\n- a"));
        assert_eq!(notes(changelog, "26.12.3"), None);
        assert_eq!(notes(changelog, "26.12"), None);
    }

    // Issue #592: the publish gate and the pull-request check on VERSION and
    // CHANGELOG.md. Table-driven over the whole class of bad inputs.

    const GOOD: &str = "26.12.1";

    /// Versions that are not exactly `YY.M.MICRO`: a prefix, a bad month,
    /// too few or too many parts, whitespace, shell and path characters.
    const BAD_VERSIONS: [&str; 26] = [
        "",
        "v26.12.1",
        "V26.12.1",
        "26.13.1",
        "26.0.1",
        "26.12",
        "26",
        "26.12.1.1",
        "26..1",
        "26.12.",
        ".12.1",
        "26.12.+1",
        "26.12.-1",
        "a.b.c",
        "26.12.1\n",
        " 26.12.1",
        "26.12.1 ",
        "26.12.1\t",
        "26.12.1\n; rm -rf /",
        "26.12.1; rm -rf /",
        "26.12.1$(x)",
        "26.12.1`x`",
        "26.12.1/../x",
        "../26.12.1",
        "26.12.1\"",
        "26.12.1'",
    ];

    /// Source branches that are not `release/26.12.1`.
    const BAD_BRANCHES: [&str; 22] = [
        "",
        "main",
        "claude/x",
        "claude/release/26.12.1",
        "release/",
        "release",
        "release/../x",
        "release/../26.12.1",
        "release/26.12.1/../x",
        "release/26.12.1/x",
        "releases/26.12.2",
        "releases/26.12.1",
        "Release/26.12.1",
        "release/v26.12.1",
        "release/26.12.2",
        "release/26.11.1",
        "release/26.12.1 ",
        " release/26.12.1",
        "release/26.12.1\n",
        "release-26.12.1",
        "refs/heads/release/26.12.1",
        "x/release/26.12.1",
    ];

    fn assert_refused(result: Result<(), Vec<String>>, case: &str) {
        match result {
            Err(problems) => assert!(!problems.is_empty(), "{case:?}: Err without a message"),
            Ok(()) => panic!("{case:?}: accepted"),
        }
    }

    #[test]
    fn publish_gate_passes_a_calver_from_its_release_branch_with_a_green_night() {
        assert_eq!(publish_gate(GOOD, Some("release/26.12.1"), true), Ok(()));
        assert_eq!(publish_gate("27.1.12", Some("release/27.1.12"), true), Ok(()));
    }

    #[test]
    fn publish_gate_refuses_every_other_source_branch() {
        for branch in BAD_BRANCHES {
            assert_refused(publish_gate(GOOD, Some(branch), true), branch);
        }
    }

    #[test]
    fn publish_gate_refuses_an_unknown_source_branch() {
        assert_refused(publish_gate(GOOD, None, true), "None");
    }

    #[test]
    fn publish_gate_refuses_every_version_that_is_not_calver() {
        for version in BAD_VERSIONS {
            // Even when the branch names the same string.
            let branch = format!("release/{version}");
            assert_refused(publish_gate(version, Some(&branch), true), version);
            assert_refused(publish_gate(version, Some("release/26.12.1"), true), version);
        }
    }

    #[test]
    fn publish_gate_refuses_without_a_green_complete_mutation_run() {
        // `false` stands for red, cancelled, missing or not yet finished.
        assert_refused(publish_gate(GOOD, Some("release/26.12.1"), false), "nightly not green");
    }

    #[test]
    fn publish_gate_names_every_broken_condition() {
        let problems = publish_gate("v26.12.1", Some("claude/x"), false).unwrap_err();
        assert!(problems.len() >= 3, "{problems:?}");
    }

    fn files(list: &[&str]) -> Vec<String> {
        list.iter().map(|file| (*file).to_owned()).collect()
    }

    #[test]
    fn version_change_from_its_release_branch_passes() {
        for changed in [
            files(&["VERSION", "CHANGELOG.md", "changes/a.md"]),
            files(&["VERSION"]),
            files(&["CHANGELOG.md"]),
        ] {
            assert_eq!(
                version_change(&changed, "release/26.12.1", "26.12.1\n"),
                Ok(()),
                "{changed:?}"
            );
            assert_eq!(
                version_change(&changed, "release/26.12.1", "26.12.1"),
                Ok(()),
                "{changed:?}"
            );
        }
    }

    #[test]
    fn a_pull_request_that_changes_neither_file_passes_on_any_branch() {
        let changed = files(&[
            "crates/xtask/src/release.rs",
            "okf/ops/release.md",
            "changes/VERSION.md",
        ]);
        for branch in BAD_BRANCHES {
            assert_eq!(version_change(&changed, branch, GOOD), Ok(()), "{branch:?}");
        }
        assert_eq!(version_change(&[], "claude/x", "not a version"), Ok(()));
    }

    #[test]
    fn version_or_changelog_from_any_other_branch_fails() {
        for changed in [
            files(&["VERSION"]),
            files(&["CHANGELOG.md"]),
            files(&["src/a.rs", "VERSION"]),
        ] {
            for branch in BAD_BRANCHES {
                assert_refused(version_change(&changed, branch, "26.12.1\n"), branch);
            }
        }
    }

    #[test]
    fn version_change_refuses_a_version_file_that_is_not_calver() {
        // Leading and trailing whitespace of the file is allowed (`trim`);
        // anything else that is not `YY.M.MICRO` is not, even when the
        // branch names the same string.
        for version in BAD_VERSIONS {
            let trimmed = version.trim();
            if release_calver(trimmed) {
                continue;
            }
            let branch = format!("release/{trimmed}");
            for changed in [files(&["VERSION"]), files(&["CHANGELOG.md"])] {
                assert_refused(version_change(&changed, &branch, version), version);
            }
        }
    }

    /// Whether a trimmed bad version is in fact the good one (`" 26.12.1"`).
    fn release_calver(version: &str) -> bool {
        version == GOOD
    }

    // Issue #592 (rest): the release pull request's author is the release app.

    const NOT_THE_APP: [&str; 13] = [
        "",
        "Heiss",
        "ube-release-app",
        "ube-release-app[bot] ",
        " ube-release-app[bot]",
        "UBE-RELEASE-APP[bot]",
        "Ube-release-app[bot]",
        "ube-release-app[bot]x",
        "x-ube-release-app[bot]",
        "ube-release-app[bot]\n",
        "dependabot[bot]",
        "github-actions[bot]",
        "renovate[bot]",
    ];

    #[test]
    fn the_release_app_login_is_a_bot_login() {
        assert!(RELEASE_APP_LOGIN.ends_with("[bot]"), "{RELEASE_APP_LOGIN}");
        assert!(RELEASE_APP_LOGIN.len() > "[bot]".len(), "{RELEASE_APP_LOGIN}");
    }

    #[test]
    fn release_author_accepts_the_release_app_only() {
        assert_eq!(release_author(Some(RELEASE_APP_LOGIN)), Ok(()));
        for author in NOT_THE_APP {
            assert_refused(release_author(Some(author)), author);
        }
        assert_refused(release_author(None), "None");
    }

    #[test]
    fn release_app_accepts_the_slug_of_the_release_app_only() {
        let slug = RELEASE_APP_LOGIN.strip_suffix("[bot]").unwrap();
        assert_eq!(release_app(slug), Ok(()));
        for other in [
            "",
            "dependabot",
            "github-actions",
            " ube-release-app",
            "ube-release-app ",
            "ube-release-app\n",
            "UBE-RELEASE-APP",
            "ube-release-app[bot]",
            RELEASE_APP_LOGIN,
        ] {
            assert_refused(release_app(other), other);
        }
    }

    #[test]
    fn only_version_and_changelog_are_release_files() {
        for changed in [
            files(&["VERSION"]),
            files(&["CHANGELOG.md"]),
            files(&["src/a.rs", "VERSION"]),
        ] {
            assert!(changes_release_files(&changed), "{changed:?}");
        }
        for changed in [
            files(&[]),
            files(&[
                "changes/VERSION.md",
                "okf/ops/release.md",
                "crates/VERSION",
                "CHANGELOG.md.bak",
            ]),
        ] {
            assert!(!changes_release_files(&changed), "{changed:?}");
        }
    }
}
