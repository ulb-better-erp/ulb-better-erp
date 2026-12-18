//! `cargo xtask release-gate --version V --branch B --nightly <conclusion>
//! --author <login> --app <slug>`: whether the `publish` job of `release.yml`
//! may release (issue #592, `release::publish_gate`, `release_author`,
//! `release_app`). `B` is the head branch and `<login>` the opener of the
//! merged pull request, each empty when unknown; `<conclusion>` is that of
//! the complete mutation run on the commit, `success` when green; `<slug>` is
//! the app that `RELEASE_APP_ID` names.

pub const USAGE: &str = "--version <V> --branch <B> --nightly <success|other> --author <login> --app <slug>";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let usage = || vec![format!("usage: cargo xtask release-gate {USAGE}")];
    let mut values: [Option<&str>; 5] = [None; 5];
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let slot = match flag.as_str() {
            "--version" => 0,
            "--branch" => 1,
            "--nightly" => 2,
            "--author" => 3,
            "--app" => 4,
            _ => return Err(usage()),
        };
        values[slot] = Some(iter.next().ok_or_else(usage)?.as_str());
    }
    let [Some(version), Some(branch), Some(nightly), Some(author), Some(app)] = values else {
        return Err(usage());
    };
    let branch = (!branch.is_empty()).then_some(branch);
    let author = (!author.is_empty()).then_some(author);
    let mut errors = Vec::new();
    for result in [
        crate::release::publish_gate(version, branch, nightly == "success"),
        crate::release::release_author(author),
        crate::release::release_app(app),
    ] {
        errors.extend(result.err().unwrap_or_default());
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = crate::release::RELEASE_APP_LOGIN;

    fn slug() -> &'static str {
        APP.strip_suffix("[bot]").unwrap()
    }

    fn full(version: &str, branch: &str, nightly: &str, author: &str, app: &str) -> Vec<String> {
        [
            "--version", version, "--branch", branch, "--nightly", nightly, "--author", author, "--app", app,
        ]
        .iter()
        .map(|arg| (*arg).to_owned())
        .collect()
    }

    fn args(version: &str, branch: &str, nightly: &str) -> Vec<String> {
        full(version, branch, nightly, APP, slug())
    }

    #[test]
    fn release_gate_passes_a_release_branch_with_a_green_night() {
        assert_eq!(run(&args("26.12.1", "release/26.12.1", "success")), Ok(()));
    }

    #[test]
    fn release_gate_refuses_every_conclusion_but_success() {
        for nightly in ["failure", "cancelled", "skipped", "timed_out", "none", "", "Success", "success ", "SUCCESS"] {
            assert!(
                run(&args("26.12.1", "release/26.12.1", nightly)).is_err(),
                "{nightly:?}"
            );
        }
    }

    #[test]
    fn release_gate_refuses_an_unknown_or_foreign_branch() {
        for branch in ["", "main", "claude/x", "release/../x", "releases/26.12.1", "release/26.12.2"] {
            assert!(run(&args("26.12.1", branch, "success")).is_err(), "{branch:?}");
        }
    }

    #[test]
    fn release_gate_refuses_a_version_that_is_not_calver() {
        for version in ["v26.12.1", "26.13.1", "26.12", "26.12.1.1", "26.12.1\n; rm", "26.12.1$(x)", ""] {
            let branch = format!("release/{version}");
            assert!(run(&args(version, &branch, "success")).is_err(), "{version:?}");
        }
    }

    #[test]
    fn release_gate_refuses_missing_or_unknown_arguments() {
        let usage = format!("usage: cargo xtask release-gate {USAGE}");
        let full = args("26.12.1", "release/26.12.1", "success");
        for broken in [
            Vec::new(),
            full[..2].to_vec(),
            full[..4].to_vec(),
            full[..5].to_vec(),
            full[..6].to_vec(),
            full[..7].to_vec(),
            full[..8].to_vec(),
            full[..9].to_vec(),
            [full.clone(), vec!["--force".to_owned()]].concat(),
        ] {
            assert_eq!(run(&broken), Err(vec![usage.clone()]), "{broken:?}");
        }
    }

    #[test]
    fn release_gate_refuses_a_pull_request_not_opened_by_the_release_app() {
        for author in ["", "Heiss", "dependabot[bot]", "github-actions[bot]", "ube-release-app"] {
            let call = full("26.12.1", "release/26.12.1", "success", author, slug());
            assert!(run(&call).is_err(), "{author:?}");
        }
    }

    #[test]
    fn release_gate_refuses_when_release_app_id_names_another_app() {
        for app in ["", "dependabot", "other-app", APP] {
            let call = full("26.12.1", "release/26.12.1", "success", APP, app);
            assert!(run(&call).is_err(), "{app:?}");
        }
    }
}
