//! `cargo xtask version-change <head-ref> <author> <version-file> <changed-files>`:
//! a pull request may change `VERSION` or `CHANGELOG.md` only from
//! `release/<VERSION>`, opened by the release app (issue #592,
//! `release::version_change`, `release::release_author`). `<author>` is the
//! login of the pull request's opener, empty when unknown;
//! `<changed-files>` lists one changed path per line.

pub const USAGE: &str = "<head-ref> <author> <version-file> <changed-files-list-file>";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let [head_ref, author, version_path, list_path] = args else {
        return Err(vec![format!("usage: cargo xtask version-change {USAGE}")]);
    };
    let version = crate::read_file(version_path)?;
    let list = crate::read_file(list_path)?;
    let changed: Vec<String> = list
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect();
    let mut errors = crate::release::version_change(&changed, head_ref, &version)
        .err()
        .unwrap_or_default();
    if crate::release::changes_release_files(&changed) {
        errors.extend(
            crate::release::release_author((!author.is_empty()).then_some(author.as_str()))
                .err()
                .unwrap_or_default(),
        );
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes VERSION and the list of changed files to a fresh temp folder;
    /// returns their paths.
    fn fixture(name: &str, version: &str, changed: &str) -> (String, String) {
        let dir = std::env::temp_dir().join(format!("xtask-version-change-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let version_path = dir.join("VERSION");
        let list_path = dir.join("changed.txt");
        std::fs::write(&version_path, version).unwrap();
        std::fs::write(&list_path, changed).unwrap();
        (
            version_path.to_string_lossy().into_owned(),
            list_path.to_string_lossy().into_owned(),
        )
    }

    const APP: &str = crate::release::RELEASE_APP_LOGIN;

    fn call_by(head_ref: &str, author: &str, version: &str, list: &str) -> Result<(), Vec<String>> {
        run(&[head_ref.to_owned(), author.to_owned(), version.to_owned(), list.to_owned()])
    }

    fn call(head_ref: &str, version: &str, list: &str) -> Result<(), Vec<String>> {
        call_by(head_ref, APP, version, list)
    }

    #[test]
    fn version_change_reads_its_files_and_passes_a_release_branch() {
        let (version, list) = fixture("ok", "26.12.1\n", "VERSION\nCHANGELOG.md\nchanges/a.md\n");
        assert_eq!(call("release/26.12.1", &version, &list), Ok(()));
    }

    #[test]
    fn version_change_passes_other_branches_that_touch_neither_file() {
        let (version, list) = fixture("other", "26.12.1\n", "crates/a.rs\n\nokf/b.md\n");
        assert_eq!(call("claude/x", &version, &list), Ok(()));
    }

    #[test]
    fn version_change_fails_for_a_foreign_branch_or_a_bad_version() {
        let (version, list) = fixture("foreign", "26.12.1\n", "src/a.rs\nCHANGELOG.md\n");
        for head_ref in ["claude/x", "", "release/../x", "releases/26.12.1", "release/26.12.2"] {
            assert!(call(head_ref, &version, &list).is_err(), "{head_ref:?}");
        }
        let (version, list) = fixture("bad", "v26.12.1\n", "VERSION\n");
        assert!(call("release/v26.12.1", &version, &list).is_err());
    }

    #[test]
    fn version_change_reports_missing_files_and_arguments() {
        let (version, list) = fixture("missing", "26.12.1\n", "VERSION\n");
        let absent = format!("{version}.absent");
        assert!(call("release/26.12.1", &absent, &list).is_err());
        assert!(call("release/26.12.1", &version, &absent).is_err());
        let usage = format!("usage: cargo xtask version-change {USAGE}");
        assert_eq!(run(&[]), Err(vec![usage.clone()]));
        assert_eq!(run(&["release/26.12.1".to_owned(), version.clone()]), Err(vec![usage.clone()]));
        assert_eq!(
            run(&["release/26.12.1".to_owned(), version, list]),
            Err(vec![usage]),
            "the author is a required argument"
        );
    }

    #[test]
    fn version_change_fails_when_someone_else_opened_the_release_branch() {
        // A branch named release/<VERSION> is not enough: a person or another
        // bot can push one (also from a fork, whose head_ref looks the same).
        let (version, list) = fixture("author", "26.12.1\n", "VERSION\nCHANGELOG.md\n");
        for author in ["", "Heiss", "dependabot[bot]", "github-actions[bot]", "ube-release-app"] {
            assert!(call_by("release/26.12.1", author, &version, &list).is_err(), "{author:?}");
        }
    }

    #[test]
    fn version_change_ignores_the_author_when_neither_file_changes() {
        let (version, list) = fixture("author-other", "26.12.1\n", "crates/a.rs\n");
        for author in ["", "Heiss", "dependabot[bot]"] {
            assert_eq!(call_by("claude/x", author, &version, &list), Ok(()), "{author:?}");
        }
    }
}
