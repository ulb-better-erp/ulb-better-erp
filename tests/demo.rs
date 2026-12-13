//! The demo data contract (`okf/ops/demo-and-maintenance.md`) for every
//! bundle and core part at once: each bundle has a demo set, `demo:seed`
//! runs twice without a change, and it leaves no table empty that
//! `demo-exempt.txt` does not name (a ratchet that only shrinks).

use std::collections::BTreeMap;

use app::registry::demo;
use laravel::db;
use laravel::testing::prelude::*;

#[test]
fn every_bundle_brings_a_demo_set() {
    let sets: Vec<&str> = demo::ordered().unwrap().iter().map(|set| set.key).collect();
    let missing: Vec<&str> = app::registry::bundles()
        .iter()
        .map(|bundle| bundle.key)
        .filter(|key| !sets.contains(key))
        .collect();
    assert!(
        missing.is_empty(),
        "bundles without a demo set (register a `DemoSet` with the bundle key): {missing:?}"
    );
}

#[test]
fn every_demo_set_belongs_to_a_bundle_or_a_core_part() {
    let bundles: Vec<&str> = app::registry::bundles().iter().map(|bundle| bundle.key).collect();
    for set in demo::ordered().unwrap() {
        assert!(
            set.key.starts_with(demo::CORE_PREFIX) || bundles.contains(&set.key),
            "demo set `{}` is neither `core-<part>` nor a bundle key",
            set.key
        );
        assert!(!set.description.is_empty(), "demo set `{}` has no description", set.key);
    }
}

#[test]
fn a_selection_brings_what_it_needs() {
    let keys: Vec<&str> = demo::selection(&["core-spaces".to_owned()])
        .unwrap()
        .iter()
        .map(|set| set.key)
        .collect();
    assert_eq!(keys, ["core-identity", "core-org", "core-spaces"]);
    let error = demo::selection(&["nothing".to_owned()]).unwrap_err();
    assert!(error.contains("unknown demo set `nothing`"), "{error}");
}

fn password_file(name: &str) -> String {
    let path = std::env::temp_dir().join(format!("ulb-demo-{name}-{}", std::process::id()));
    // Built at run time: a literal password reads as a hard-coded secret to CodeQL.
    std::fs::write(&path, format!("demo-{}-{}", std::process::id(), laravel::now())).unwrap();
    path.to_string_lossy().into_owned()
}

/// Rows of every table of the application's schema.
async fn row_counts() -> BTreeMap<String, i64> {
    let names: String = db::transaction(async |tx| {
        tx.query(
            "SELECT string_agg(table_name::text, ',' ORDER BY table_name) FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_type = 'BASE TABLE'",
        )
        .scalar::<String>()
        .await
    })
    .await
    .unwrap()
    .unwrap_or_default();
    let mut counts = BTreeMap::new();
    for name in names.split(',').filter(|name| !name.is_empty()) {
        let sql = format!("SELECT count(*) FROM \"{}\"", name.replace('"', "\"\""));
        let count = db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(sql.clone())).scalar::<i64>().await)
            .await
            .unwrap()
            .unwrap_or(0);
        counts.insert(name.to_owned(), count);
    }
    counts
}

fn exempt() -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/demo-exempt.txt")).unwrap();
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (table, reason) = line.split_once('#').unwrap_or((line, ""));
            assert!(
                !reason.trim().is_empty(),
                "demo-exempt.txt: `{line}` needs a reason after `#`"
            );
            (table.trim().to_owned(), reason.trim().to_owned())
        })
        .collect()
}

#[laravel::test]
async fn demo_seed_runs_twice_and_fills_every_table(app: Application) {
    let file = password_file("twice");
    app.command_args(["demo:seed", "--password-file", &file])
        .await
        .assert_successful()
        .assert_error_output_contains("Demo data of");
    let first = row_counts().await;
    app.command_args(["demo:seed", "--password-file", &file])
        .await
        .assert_successful();
    let second = row_counts().await;
    std::fs::remove_file(&file).unwrap();
    let changed: Vec<String> = first
        .iter()
        .filter(|(table, rows)| second.get(*table) != Some(rows))
        .map(|(table, rows)| format!("{table}: {rows} -> {:?}", second.get(table)))
        .collect();
    assert!(changed.is_empty(), "a second demo:seed changed row counts: {changed:?}");

    let exempt = exempt();
    let empty: Vec<&String> = first
        .iter()
        .filter(|(table, rows)| **rows == 0 && !exempt.contains_key(*table))
        .map(|(table, _)| table)
        .collect();
    assert!(
        empty.is_empty(),
        "tables left empty by demo:seed; give their bundle or core part demo data: {empty:?}"
    );
    let filled: Vec<&String> = exempt
        .keys()
        .filter(|table| first.get(*table).is_some_and(|rows| *rows > 0) && table.as_str() != "migrations")
        .collect();
    assert!(
        filled.is_empty(),
        "demo:seed fills these tables now; remove them from demo-exempt.txt: {filled:?}"
    );
    let unknown: Vec<&String> = exempt.keys().filter(|table| !first.contains_key(*table)).collect();
    assert!(
        unknown.is_empty(),
        "demo-exempt.txt names tables that do not exist: {unknown:?}"
    );
}

#[laravel::test]
async fn demo_seed_lists_its_sets_without_writing(app: Application) {
    app.command_args(["demo:seed", "--list"])
        .await
        .assert_successful()
        .assert_output_contains("core-identity")
        .assert_output_contains("gitlab-sync");
    assert_eq!(app::models::User::query().count().await.unwrap(), 0);
}

#[laravel::test]
async fn demo_seed_without_a_password_file_prints_a_new_password_once(app: Application) {
    app.command_args(["demo:seed", "--only", "core-identity"])
        .await
        .assert_successful()
        .assert_error_output_contains("Demo password (shown once)");
    app.command_args(["demo:seed", "--only", "core-identity"])
        .await
        .assert_successful()
        .assert_error_output_contains("keep their password");
}

#[laravel::test]
async fn demo_seed_refuses_an_unknown_set(app: Application) {
    app.command_args(["demo:seed", "--only", "nothing"])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("unknown demo set `nothing`");
}

#[laravel::test]
async fn demo_seed_refuses_a_short_password(app: Application) {
    let path = std::env::temp_dir().join(format!("ulb-demo-short-{}", std::process::id()));
    std::fs::write(&path, "short").unwrap();
    app.command_args(["demo:seed", "--password-file", &path.to_string_lossy()])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("at least 12 characters");
    std::fs::remove_file(&path).unwrap();
    assert_eq!(app::models::User::query().count().await.unwrap(), 0);
}

/// A password file of exactly `chars` characters, built at run time.
fn password_of_length(name: &str, chars: usize) -> String {
    let path = std::env::temp_dir().join(format!("ulb-demo-{name}-{}", std::process::id()));
    let password: String = format!("{}{}", std::process::id(), laravel::now())
        .chars()
        .cycle()
        .take(chars)
        .collect();
    std::fs::write(&path, password).unwrap();
    path.to_string_lossy().into_owned()
}

#[laravel::test]
async fn demo_seed_takes_a_password_of_exactly_the_minimum_length(app: Application) {
    let short = password_of_length("eleven", 11);
    app.command_args(["demo:seed", "--only", "core-identity", "--password-file", &short])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("at least 12 characters");
    let exact = password_of_length("twelve", 12);
    app.command_args(["demo:seed", "--only", "core-identity", "--password-file", &exact])
        .await
        .assert_successful();
    std::fs::remove_file(&short).unwrap();
    std::fs::remove_file(&exact).unwrap();
}

/// Whether the demo administrator signs in with the password in `file`.
async fn admin_has_password_of(file: &str) -> bool {
    let secret = std::fs::read_to_string(file).unwrap();
    let admin = app::identity::demo::account(app::identity::demo::ADMIN).await.unwrap();
    laravel::hash::check(&secret, admin.password.as_ref().unwrap()).await
}

#[laravel::test]
async fn only_a_password_file_renews_the_passwords_of_existing_demo_accounts(app: Application) {
    let (first, second) = (password_file("renew-first"), password_file("renew-second"));
    // Different contents: the file names differ, the clock may not.
    std::fs::write(&second, format!("{}-other", std::fs::read_to_string(&first).unwrap())).unwrap();
    for (file, expected) in [(&first, &first), (&second, &second)] {
        app.command_args(["demo:seed", "--only", "core-identity", "--password-file", file])
            .await
            .assert_successful();
        assert!(admin_has_password_of(expected).await, "a password file renews");
    }
    app.command_args(["demo:seed", "--only", "core-identity"])
        .await
        .assert_successful();
    assert!(admin_has_password_of(&second).await, "without a file the password stays");
    std::fs::remove_file(&first).unwrap();
    std::fs::remove_file(&second).unwrap();
}
