use super::*;
use serde_json::json;
use std::cell::RefCell;

#[derive(Default)]
struct Fake {
    answers: BTreeMap<String, String>,
    files: BTreeMap<String, String>,
    checkout: bool,
    exit: Option<i32>,
    repo: Option<String>,
    calls: RefCell<Vec<String>>,
    printed: RefCell<Vec<String>>,
}

impl Host for Fake {
    fn gh(&self, args: &[&str]) -> Result<Vec<u8>, String> {
        let call = args.join(" ");
        self.calls.borrow_mut().push(call.clone());
        let answer = self.answers.get(&call).cloned();
        answer.map(String::into_bytes).ok_or_else(|| format!("unknown {call}"))
    }

    fn checkout(&self, commit: &str) -> bool {
        self.calls.borrow_mut().push(format!("checkout {commit}"));
        self.checkout
    }

    fn mutants(&self, files: &[String], out: &Path) -> Option<i32> {
        self.calls
            .borrow_mut()
            .push(format!("mutants {} > {}", files.join(","), out.display()));
        self.exit
    }

    fn read(&self, path: &Path) -> Option<String> {
        self.files.get(&path.display().to_string()).cloned()
    }

    fn env(&self, name: &str) -> Option<String> {
        (name == "GITHUB_REPOSITORY").then(|| self.repo.clone()).flatten()
    }

    fn scratch(&self) -> PathBuf {
        PathBuf::from("/s")
    }

    fn print(&self, line: &str) -> Result<(), String> {
        self.printed.borrow_mut().push(line.to_owned());
        Ok(())
    }
}

fn report(caught: usize, missed: usize) -> String {
    let mut outcomes = vec![json!({"scenario": "Baseline", "summary": "Success"})];
    let mutant = |summary: &str| json!({"scenario": {"Mutant": {"file": "a.rs"}}, "summary": summary});
    outcomes.extend((0..caught).map(|_| mutant("CaughtMutant")));
    outcomes.extend((0..missed).map(|_| mutant("MissedMutant")));
    json!({ "outcomes": outcomes }).to_string()
}

fn plan_of(files: &[&str]) -> Plan {
    Plan {
        commits: vec!["c1".to_owned(), "c2".to_owned()],
        files: files.iter().map(|file| (*file).to_owned()).collect(),
        ..Plan::default()
    }
}

fn checked(caught: usize, missed: usize) -> Fake {
    Fake {
        checkout: true,
        exit: Some(2),
        files: BTreeMap::from([
            ("/s/mutants.out/outcomes.json".to_owned(), report(caught, missed)),
            ("mutation-floors.txt".to_owned(), "a.rs 75\n".to_owned()),
        ]),
        ..Fake::default()
    }
}

#[test]
fn a_commit_fails_when_a_named_file_misses_its_floor() {
    let found = plan_of(&["a.rs"]);
    assert!(fails_at(&checked(7, 3), "c1", &found));
    assert!(!fails_at(&checked(8, 2), "c1", &found));
    let host = checked(8, 2);
    fails_at(&host, "c2", &found);
    assert_eq!(*host.calls.borrow(), vec!["checkout c2", "mutants a.rs > /s"]);
}

#[test]
fn files_the_plan_does_not_name_do_not_count() {
    assert!(!fails_at(&checked(0, 10), "c1", &plan_of(&["b.rs"])));
}

#[test]
fn anything_that_keeps_the_check_from_running_counts_as_bad() {
    let found = plan_of(&["a.rs"]);
    let mut no_checkout = checked(10, 0);
    no_checkout.checkout = false;
    assert!(fails_at(&no_checkout, "c1", &found));
    assert_eq!(*no_checkout.calls.borrow(), vec!["checkout c1"]);
    for exit in [None, Some(1), Some(3)] {
        let mut broken = checked(10, 0);
        broken.exit = exit;
        assert!(fails_at(&broken, "c1", &found), "exit {exit:?}");
    }
    let mut clean = checked(10, 0);
    clean.exit = Some(0);
    assert!(!fails_at(&clean, "c1", &found));
    for missing in ["/s/mutants.out/outcomes.json", "mutation-floors.txt"] {
        let mut host = checked(10, 0);
        host.files.remove(missing);
        assert!(fails_at(&host, "c1", &found), "{missing}");
    }
    let mut no_list = checked(10, 0);
    no_list
        .files
        .insert("/s/mutants.out/outcomes.json".to_owned(), "{}".to_owned());
    assert!(fails_at(&no_list, "c1", &found));
}

fn outcome() -> Outcome {
    Outcome {
        plan: plan_of(&["a.rs"]),
        culprit: None,
        steps: Vec::new(),
        pull: None,
    }
}

const OPEN: &str = "api repos/o/r/issues?state=open&per_page=100";

#[test]
fn publish_opens_an_issue_with_the_label() {
    let (title, body) = issue_text(&outcome());
    let post = format!("api -X POST repos/o/r/issues -f title={title} -f body={body} -f labels[]=blocks-ci");
    let host = Fake {
        answers: BTreeMap::from([
            (OPEN.to_owned(), json!([{"number": 3, "body": "other"}]).to_string()),
            (post.clone(), "{}".to_owned()),
        ]),
        ..Fake::default()
    };
    publish(&host, "o/r", &outcome()).unwrap();
    assert_eq!(*host.calls.borrow(), vec![OPEN.to_owned(), post]);
}

#[test]
fn publish_replaces_the_open_issue_of_the_search() {
    let (title, body) = issue_text(&outcome());
    let patch = format!("api -X PATCH repos/o/r/issues/9 -f title={title} -f body={body}");
    let marked = format!("x {}", super::super::MARKER);
    let host = Fake {
        answers: BTreeMap::from([
            (OPEN.to_owned(), json!([{"number": 9, "body": marked}]).to_string()),
            (patch.clone(), "{}".to_owned()),
        ]),
        ..Fake::default()
    };
    publish(&host, "o/r", &outcome()).unwrap();
    assert_eq!(*host.calls.borrow(), vec![OPEN.to_owned(), patch]);
    let failing = Fake::default();
    assert!(publish(&failing, "o/r", &outcome()).is_err());
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|arg| (*arg).to_owned()).collect()
}

#[test]
fn run_checks_its_command_line_and_the_repository() {
    let host = Fake::default();
    for wrong in [args(&[]), args(&["plan"]), args(&["other", "x"])] {
        assert_eq!(run(&host, &wrong), Err(USAGE.to_owned()));
    }
    assert_eq!(
        run(&host, &args(&["bisect", "p.json"])),
        Err("p.json: cannot read".to_owned())
    );
    let mut bad = Fake::default();
    bad.files.insert("p.json".to_owned(), "{".to_owned());
    assert!(
        run(&bad, &args(&["bisect", "p.json"]))
            .unwrap_err()
            .starts_with("p.json: ")
    );
    let mut no_repo = Fake::default();
    no_repo
        .files
        .insert("p.json".to_owned(), serde_json::to_string(&plan_of(&[])).unwrap());
    assert_eq!(
        run(&no_repo, &args(&["bisect", "p.json"])),
        Err("GITHUB_REPOSITORY is not set".to_owned())
    );
    assert_eq!(
        run(&host, &args(&["plan", "5"])),
        Err("GITHUB_REPOSITORY is not set".to_owned())
    );
}

#[test]
fn bisect_without_files_finds_nothing_and_prints_the_outcome() {
    let mut host = Fake {
        repo: Some("o/r".to_owned()),
        ..Fake::default()
    };
    host.files
        .insert("p.json".to_owned(), serde_json::to_string(&plan_of(&[])).unwrap());
    run(&host, &args(&["bisect", "p.json"])).unwrap();
    let printed: Outcome = serde_json::from_str(&host.printed.borrow()[0]).unwrap();
    assert_eq!((printed.culprit, printed.steps.len()), (None, 0));
    assert_eq!(*host.calls.borrow(), Vec::<String>::new());
}

#[test]
fn bisect_names_the_first_failing_commit() {
    let mut host = checked(0, 10);
    host.repo = Some("o/r".to_owned());
    host.files
        .insert("p.json".to_owned(), serde_json::to_string(&plan_of(&["a.rs"])).unwrap());
    run(&host, &args(&["bisect", "p.json"])).unwrap();
    let printed: Outcome = serde_json::from_str(&host.printed.borrow()[0]).unwrap();
    assert_eq!(printed.culprit.as_deref(), Some("c1"));
    assert_eq!(printed.pull, None);
}

#[test]
fn issue_publishes_the_outcome_from_its_file() {
    let (title, body) = issue_text(&outcome());
    let post = format!("api -X POST repos/o/r/issues -f title={title} -f body={body} -f labels[]=blocks-ci");
    let mut host = Fake {
        repo: Some("o/r".to_owned()),
        answers: BTreeMap::from([(OPEN.to_owned(), "[]".to_owned()), (post.clone(), "{}".to_owned())]),
        ..Fake::default()
    };
    host.files
        .insert("o.json".to_owned(), serde_json::to_string(&outcome()).unwrap());
    run(&host, &args(&["issue", "o.json"])).unwrap();
    assert_eq!(host.calls.borrow().last(), Some(&post));
}

#[test]
fn the_api_reads_json_and_text_through_gh() {
    let host = Fake {
        answers: BTreeMap::from([
            ("api j".to_owned(), "{\"a\":1}".to_owned()),
            ("api t".to_owned(), "log".to_owned()),
        ]),
        ..Fake::default()
    };
    assert_eq!(Api(&host).get("j").unwrap(), json!({"a": 1}));
    assert_eq!(Api(&host).text("t").unwrap(), "log");
    assert!(Api(&host).get("t").unwrap_err().starts_with("gh api t: "));
    assert!(Api(&host).text("x").is_err());
}

/// A host that keeps every default method, so the defaults are what the real
/// system uses (only the programs are faked).
struct Defaults;

impl Host for Defaults {
    fn gh(&self, _: &[&str]) -> Result<Vec<u8>, String> {
        Err("no gh".to_owned())
    }

    fn checkout(&self, _: &str) -> bool {
        false
    }

    fn mutants(&self, _: &[String], _: &Path) -> Option<i32> {
        None
    }
}

#[test]
fn the_default_host_methods_reach_the_real_files_environment_and_temp_folder() {
    let folder = std::env::temp_dir().join(format!("culprit-defaults-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("a.txt");
    std::fs::write(&file, "floor 80\n").unwrap();
    assert_eq!(Defaults.read(&file).as_deref(), Some("floor 80\n"));
    assert_eq!(Defaults.read(&folder.join("missing.txt")), None);
    std::fs::remove_dir_all(&folder).unwrap();

    // A set variable is passed through as it is, a missing one is none.
    assert_eq!(Defaults.env("PATH"), std::env::var("PATH").ok());
    assert!(Defaults.env("PATH").is_some_and(|path| path.len() > 5));
    assert_eq!(Defaults.env("CULPRIT_SURELY_UNSET_VARIABLE"), None);

    assert_eq!(Defaults.scratch(), std::env::temp_dir().join("night-culprit-mutants"));
    assert_eq!(Defaults.print("night-culprit: default print"), Ok(()));
}
