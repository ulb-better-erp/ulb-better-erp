use super::*;

/// A workflow with one job `j` whose steps are `steps` (YAML list items,
/// indented by six spaces).
fn workflow(steps: &str) -> String {
    format!("name: T\non: push\njobs:\n  j:\n    runs-on: ubuntu-latest\n    steps:\n{steps}")
}

const TOKEN: &str = "      - uses: actions/create-github-app-token@abc # v3
        id: app
        with:
          app-id: ${{ vars.APP_ID }}
          private-key: ${{ secrets.KEY }}
          permission-contents: write
";

const TOKEN_UNSCOPED: &str = "      - uses: actions/create-github-app-token@abc # v3
        id: app
        with:
          app-id: ${{ vars.APP_ID }}
          private-key: ${{ secrets.KEY }}
";

const CHECKOUT_SAFE: &str = "      - uses: actions/checkout@v7
        with:
          persist-credentials: false
";

const GH_WITH_ENV: &str = "      - name: Tag
        env:
          GH_TOKEN: ${{ steps.app.outputs.token }}
        run: gh api repos/o/r/git/refs -f ref=refs/tags/v1
";

fn findings(steps: &str) -> Vec<String> {
    check("w.yml", &workflow(steps))
}

fn assert_flags(steps: &str, part: &str) {
    let problems = findings(steps);
    assert!(
        problems.iter().any(|problem| problem.contains(part)),
        "expected a finding with {part:?}, got {problems:?}"
    );
}

// Positive fixtures: must pass.

#[test]
fn a_scoped_token_used_through_env_passes() {
    let steps = format!("{CHECKOUT_SAFE}{TOKEN}{GH_WITH_ENV}");
    assert_eq!(findings(&steps), Vec::<String>::new());
}

#[test]
fn the_token_in_with_of_another_action_passes() {
    let steps = format!(
        "{TOKEN}      - uses: actions/setup-node@v5\n      - uses: peter-evans/create-pull-request@v7\n        with:\n          token: ${{{{ steps.app.outputs.token }}}}\n"
    );
    assert_eq!(findings(&steps), Vec::<String>::new());
}

#[test]
fn workflows_without_an_app_token_are_not_checked() {
    let steps = "      - uses: actions/checkout@v7\n      - run: |\n          cargo build\n          npm ci\n";
    assert_eq!(findings(steps), Vec::<String>::new());
    assert_eq!(check("w.yml", "name: T\non: push\n"), Vec::<String>::new());
    let reusable = "on: push\njobs:\n  j:\n    uses: o/r/.github/workflows/x.yml@v1\n";
    assert_eq!(check("w.yml", reusable), Vec::<String>::new());
}

#[test]
fn build_tools_in_other_jobs_pass() {
    let text = format!(
        "on: push\njobs:\n  build:\n    steps:\n      - run: make && npm ci\n  release:\n    steps:\n      - run: echo notes > notes.md\n{TOKEN}{GH_WITH_ENV}"
    );
    assert_eq!(check("w.yml", &text), Vec::<String>::new());
}

#[test]
fn words_that_only_contain_a_tool_name_pass() {
    for script in [
        "echo cargo-xtask-free",
        "git commit -m makefile",
        "# cargo build is in another job\necho done",
        "echo npmrc",
        "docker push ghcr.io/o/r:v1",
        "go version",
    ] {
        assert_eq!(build_tool(script), None, "{script}");
    }
}

// Negative fixtures: must be flagged.

#[test]
fn a_token_without_permission_inputs_fails() {
    assert_eq!(
        findings(TOKEN_UNSCOPED),
        vec!["w.yml: job `j`: step `app`: actions/create-github-app-token sets no `permission-*` input".to_owned()]
    );
    let no_with = "      - uses: actions/create-github-app-token@v3\n";
    assert_flags(no_with, "sets no `permission-*` input");
}

#[test]
fn build_tools_after_the_token_fail() {
    for script in [
        "cargo xtask release-notes v1",
        "npm ci",
        "npx tsc",
        "yarn install",
        "pnpm i",
        "make release",
        "pip install -r requirements.txt",
        "docker build -t x .",
        "docker compose up --build",
        "go run ./cmd",
        "go build ./...",
        "./gradlew build",
        "mvn package",
        "python3 -m pip install x",
        "~/.cargo/bin/cargo build",
    ] {
        let steps = format!("{TOKEN}      - run: {script}\n");
        assert_flags(&steps, "in a job that makes an app token");
    }
}

#[test]
fn build_tools_inside_multi_line_scripts_fail() {
    let steps = format!(
        "{TOKEN}      - name: Notes\n        env:\n          GH_TOKEN: ${{{{ steps.app.outputs.token }}}}\n        run: |\n          {{ cargo xtask release-notes \"$V\"; echo; }} > notes.md\n          gh release create \"$V\"\n"
    );
    assert_eq!(
        findings(&steps),
        vec![
            "w.yml: job `j`: step `Notes`: runs `cargo` in a job that makes an app token; build in another job"
                .to_owned()
        ]
    );
    let later = format!("{TOKEN}      - run: |\n          echo hi\n          if true; then npm run build; fi\n");
    assert_flags(&later, "runs `npm`");
}

#[test]
fn build_actions_after_the_token_fail() {
    for action in [
        "docker/build-push-action@v6",
        "github/codeql-action/autobuild@v3",
        "./.github/actions/build",
        "docker://alpine:3",
    ] {
        let steps = format!("{TOKEN}      - uses: {action}\n");
        assert_flags(&steps, "uses the build action");
    }
}

#[test]
fn the_token_given_to_checkout_fails() {
    let steps = format!(
        "{TOKEN}      - uses: actions/checkout@v7\n        with:\n          token: ${{{{ steps.app.outputs.token }}}}\n          persist-credentials: false\n"
    );
    assert_eq!(
        findings(&steps),
        vec!["w.yml: job `j`: step `actions/checkout@v7`: actions/checkout gets the app token".to_owned()]
    );
}

#[test]
fn checkout_persisting_credentials_in_a_token_job_fails() {
    for with in [
        "",
        "        with:\n          fetch-depth: 0\n",
        "        with:\n          persist-credentials: true\n",
    ] {
        let after = format!("{TOKEN}      - uses: actions/checkout@v7\n{with}");
        assert_flags(&after, "persists credentials");
        let before = format!("      - uses: actions/checkout@v7\n{with}{TOKEN}");
        assert_flags(&before, "persists credentials");
    }
}

#[test]
fn the_token_inlined_into_a_script_fails() {
    let steps = format!("{TOKEN}      - run: gh auth login --with-token <<< \"${{{{ steps.app.outputs.token }}}}\"\n");
    assert_flags(&steps, "pass it through `env:`");
}

#[test]
fn a_job_output_with_the_token_fails() {
    let text = format!(
        "on: push\njobs:\n  j:\n    outputs:\n      token: ${{{{ steps.app.outputs.token }}}}\n    steps:\n{TOKEN}"
    );
    assert_eq!(
        check("w.yml", &text),
        vec!["w.yml: job `j`: output `token` exposes the app token to other jobs".to_owned()]
    );
}

#[test]
fn invalid_yaml_fails() {
    let problems = check("w.yml", "jobs: [");
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("w.yml: not valid YAML"), "{problems:?}");
}

#[test]
fn a_missing_directory_fails() {
    assert_eq!(check_dir(Path::new("/nonexistent/workflows")).len(), 1);
}

// The workflows of the repository (red until release.yml is fixed, #593).

#[test]
fn the_workflows_of_the_repository_pass() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    assert_eq!(check_dir(&dir), Vec::<String>::new());
}

#[test]
fn build_tools_before_the_token_in_the_same_job_fail() {
    let steps = format!("      - run: cargo xtask release-notes v1\n{TOKEN}{GH_WITH_ENV}");
    assert_flags(
        &steps,
        "runs `cargo` in a job that makes an app token; build in another job",
    );
}

#[test]
fn scripts_and_more_tools_fail() {
    for script in [
        "./scripts/build.sh",
        "bash x.sh",
        "node a.js",
        "just ci",
        "./target/debug/xtask x",
    ] {
        assert!(build_tool(script).is_some(), "{script}");
    }
}

#[test]
fn an_empty_permission_value_fails() {
    for value in ["''", "\"\"", "${{ vars.UNSET }}", "~", ""] {
        let step = format!(
            "      - uses: actions/create-github-app-token@abc\n        id: app\n        with:\n          permission-contents: {value}\n"
        );
        assert_flags(&step, "sets no `permission-*` input");
    }
}

#[test]
fn the_case_of_the_action_name_does_not_matter() {
    let steps = "      - uses: Actions/Create-GitHub-App-Token@abc\n        id: app\n";
    assert_flags(steps, "sets no `permission-*` input");
}

#[test]
fn the_token_in_index_syntax_is_found() {
    let steps = format!(
        "{CHECKOUT_SAFE}{TOKEN}      - uses: actions/checkout@v7\n        with:\n          token: ${{{{ steps['app'].outputs['token'] }}}}\n          persist-credentials: false\n"
    );
    assert_flags(&steps, "actions/checkout gets the app token");
}

#[test]
fn persist_credentials_as_a_string_is_read() {
    let step = |value: &str| {
        format!("{TOKEN}      - uses: actions/checkout@v7\n        with:\n          persist-credentials: \"{value}\"\n")
    };
    assert_eq!(findings(&step("false")), Vec::<String>::new());
    assert_flags(&step("true"), "persists credentials");
}

#[test]
fn check_dir_reads_yml_and_yaml_and_nothing_else() {
    let dir = std::env::temp_dir().join(format!("workflow-tokens-dir-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = workflow(TOKEN_UNSCOPED);
    for name in ["a.yml", "b.yaml", "c.txt", "d.yml.bak"] {
        std::fs::write(dir.join(name), &bad).unwrap();
    }
    let problems = check_dir(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].starts_with("a.yml: "), "{problems:?}");
    assert!(problems[1].starts_with("b.yaml: "), "{problems:?}");
}
