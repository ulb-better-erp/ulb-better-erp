//! The demo data contract (`okf/ops/demo-and-maintenance.md`) for every
//! bundle and core part at once: each bundle has a demo set, `demo:seed`
//! runs twice without a change, and it leaves no table empty that
//! `demo-exempt.txt` does not name (a ratchet that only shrinks). What it
//! seeds is pinned too: the rows each set adds to each table
//! (`tests/fixtures/demo-rows/`, one file per set, so a new bundle edits
//! only its own file) and what each set promises to show
//! (`tests/fixtures/demo-promises/`, one SQL file per set).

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

/// Rows of every table of the application's schema. `role_permissions`
/// counts without the rows of the two root roles that follow the
/// `PermissionEntry` inventory (see [`DERIVED_ROLES`]): those grow with
/// every bundle's permission keys, which made the pinned count a file every
/// bundle edited (`okf/ops/demo-and-maintenance.md`).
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
    let roles = DERIVED_ROLES.map(|name| format!("'{name}'")).join(", ");
    let mut counts = BTreeMap::new();
    for name in names.split(',').filter(|name| !name.is_empty()) {
        let sql = if name == "role_permissions" {
            format!(
                "SELECT count(*) FROM role_permissions WHERE role_id NOT IN \
                 (SELECT id FROM roles WHERE name IN ({roles}))"
            )
        } else {
            format!("SELECT count(*) FROM \"{}\"", name.replace('"', "\"\""))
        };
        let count = db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(sql.clone())).scalar::<i64>().await)
            .await
            .unwrap()
            .unwrap_or(0);
        counts.insert(name.to_owned(), count);
    }
    counts
}

/// The root roles whose permissions are the inventory's
/// (`roles::give_root_role`): Administration holds every key, Leitung
/// every key that is not root-only. Checked against the inventory instead
/// of a pinned count.
const DERIVED_ROLES: [&str; 2] = [app::roles::ADMINISTRATION, app::roles::LEAD];

/// The root roles hold exactly what the `PermissionEntry` inventory gives
/// them, nothing more and nothing less.
async fn assert_derived_roles_follow_the_inventory() {
    let all: Vec<&str> = app::roles::permissions().iter().map(|entry| entry.key).collect();
    let not_root: Vec<&str> = app::roles::permissions()
        .iter()
        .filter(|entry| !entry.root_only)
        .map(|entry| entry.key)
        .collect();
    for (role, expected) in [(app::roles::ADMINISTRATION, all), (app::roles::LEAD, not_root)] {
        let sql = format!(
            "SELECT coalesce(string_agg(p.permission, ',' ORDER BY p.permission), '') FROM role_permissions p \
             JOIN roles r ON r.id = p.role_id WHERE r.name = '{role}'"
        );
        let held: String =
            db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(sql.clone())).scalar::<String>().await)
                .await
                .unwrap()
                .unwrap_or_default();
        let held: Vec<&str> = held.split(',').filter(|key| !key.is_empty()).collect();
        let mut expected = expected;
        expected.sort_unstable();
        assert_eq!(
            held, expected,
            "demo role `{role}` holds other keys than the inventory gives it"
        );
    }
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

const PINNED_ROWS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/demo-rows");
const PROMISES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/demo-promises");

/// The files of `dir`, by name without `.extension`, with their text.
fn fixtures(dir: &str, extension: &str) -> BTreeMap<String, String> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let stem = name
                .strip_suffix(extension)
                .unwrap_or_else(|| panic!("{dir}/{name}: only `*{extension}` files belong here"))
                .to_owned();
            (stem, std::fs::read_to_string(&path).unwrap())
        })
        .collect()
}

/// The rows each set adds to each table, in run order: `before` and
/// `after` are the counts around the set's run.
fn added(before: &BTreeMap<String, i64>, after: &BTreeMap<String, i64>) -> BTreeMap<String, i64> {
    after
        .iter()
        .filter(|(table, _)| table.as_str() != "migrations")
        .map(|(table, rows)| (table.clone(), rows - before.get(table).copied().unwrap_or(0)))
        .filter(|(_, rows)| *rows != 0)
        .collect()
}

/// `table rows` per line, sorted by table: one set's pinned file.
fn rows_file(rows: &BTreeMap<String, i64>) -> String {
    rows.iter().map(|(table, rows)| format!("{table} {rows}\n")).collect()
}

fn parse_rows_file(set: &str, text: &str) -> BTreeMap<String, i64> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (table, rows) = line
                .split_once(' ')
                .unwrap_or_else(|| panic!("demo-rows/{set}.txt: `{line}` is not `table rows`"));
            let rows = rows
                .trim()
                .parse()
                .unwrap_or_else(|_| panic!("demo-rows/{set}.txt: `{line}`: not a number"));
            (table.to_owned(), rows)
        })
        .collect()
}

/// A demo set that loses a row (an existence check that matches too
/// much, a skipped branch) or grows one changes its pinned file. One file
/// per set (`tests/fixtures/demo-rows/<set>.txt`), so a bundle that adds
/// demo rows edits only its own file, even in tables other sets fill too
/// (found 2026-12-16: one file per table made every bundle edit
/// `role_permissions.txt` and `workflows.txt`). After a deliberate change,
/// `DEMO_ROWS=write cargo test --test demo` rewrites the files; review
/// their diff.
fn assert_rows_as_pinned(sets: &BTreeMap<&str, BTreeMap<String, i64>>) {
    if std::env::var("DEMO_ROWS").as_deref() == Ok("write") {
        let _ = std::fs::remove_dir_all(PINNED_ROWS);
        std::fs::create_dir_all(PINNED_ROWS).unwrap();
        for (set, rows) in sets {
            std::fs::write(format!("{PINNED_ROWS}/{set}.txt"), rows_file(rows)).unwrap();
        }
    }
    let pinned: BTreeMap<String, BTreeMap<String, i64>> = fixtures(PINNED_ROWS, ".txt")
        .into_iter()
        .map(|(set, text)| {
            let rows = parse_rows_file(&set, &text);
            (set, rows)
        })
        .collect();
    let mut differ: Vec<String> = Vec::new();
    for (set, rows) in sets {
        let Some(pinned) = pinned.get(*set) else {
            differ.push(format!("{set}: no file demo-rows/{set}.txt"));
            continue;
        };
        for table in rows.keys().chain(pinned.keys()) {
            if rows.get(table) != pinned.get(table) {
                differ.push(format!(
                    "{set}: {table}: pinned {:?}, seeded {:?}",
                    pinned.get(table),
                    rows.get(table)
                ));
            }
        }
    }
    differ.extend(
        pinned
            .keys()
            .filter(|set| !sets.contains_key(set.as_str()))
            .map(|set| format!("demo-rows/{set}.txt: no such demo set")),
    );
    differ.dedup();
    assert!(
        differ.is_empty(),
        "demo:seed rows differ from tests/fixtures/demo-rows (DEMO_ROWS=write rewrites them): {differ:?}"
    );
}

/// Every file of `tests/fixtures/demo-promises/` is one SQL query that
/// answers `true` while the demo data shows what its set promises.
async fn assert_promises_kept() {
    let sets: Vec<&str> = demo::ordered().unwrap().iter().map(|set| set.key).collect();
    for (set, sql) in fixtures(PROMISES, ".sql") {
        assert!(
            sets.contains(&set.as_str()),
            "demo-promises/{set}.sql: no demo set `{set}`"
        );
        let query: String = sql
            .lines()
            .filter(|line| !line.starts_with("--"))
            .collect::<Vec<_>>()
            .join("\n");
        let kept = db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(query.clone())).scalar::<bool>().await)
            .await
            .unwrap();
        assert_eq!(kept, Some(true), "demo-promises/{set}.sql is broken:\n{sql}");
    }
}

#[laravel::test]
async fn demo_seed_runs_twice_and_fills_every_table(app: Application) {
    // Set by set in run order, to see what each set adds; the full
    // command then runs twice on top and must change nothing.
    let context = demo::DemoContext {
        password: laravel::hash::make(&format!("demo-{}-{}", std::process::id(), laravel::now()))
            .await
            .unwrap(),
        renew_passwords: true,
    };
    let mut before = row_counts().await;
    let mut sets = BTreeMap::new();
    for set in demo::ordered().unwrap() {
        demo::run(&[set], &context).await.unwrap();
        let after = row_counts().await;
        sets.insert(set.key, added(&before, &after));
        before = after;
    }
    assert_rows_as_pinned(&sets);
    assert_derived_roles_follow_the_inventory().await;
    assert_promises_kept().await;
    let file = password_file("twice");
    app.command_args(["demo:seed", "--password-file", &file])
        .await
        .assert_successful()
        .assert_error_output_contains("Demo data of");
    let first = row_counts().await;
    let changed: Vec<String> = before
        .iter()
        .filter(|(table, rows)| first.get(*table) != Some(rows))
        .map(|(table, rows)| format!("{table}: {rows} -> {:?}", first.get(table)))
        .collect();
    assert!(
        changed.is_empty(),
        "demo:seed after the sets changed row counts: {changed:?}"
    );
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
        // Its counted rows leave out the derived roles, which are never empty.
        .filter(|(table, _)| table.as_str() != "role_permissions")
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

/// Two runs at once (each Playwright worker seeds) must not both create the
/// demo accounts: a run holds the demo lock until it commits, so the other
/// waits and finds the rows (#339). The test transaction keeps the lock, so
/// it is visible here after the run.
#[laravel::test]
async fn demo_seed_holds_the_demo_lock_until_it_commits(app: Application) {
    let file = password_file("lock");
    app.command_args(["demo:seed", "--only", "core-identity", "--password-file", &file])
        .await
        .assert_successful();
    std::fs::remove_file(&file).unwrap();
    let key = app::registry::demo::DEMO_LOCK;
    let held: Option<i64> = laravel::db::query!(
        "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND pid = pg_backend_pid()
             AND ((classid::bigint << 32) | objid::bigint) = {key}"
    )
    .scalar()
    .await
    .expect("locks");
    assert_eq!(held, Some(1));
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

/// A file with `password`, removed by the caller.
fn password_file_with(name: &str, password: &str) -> String {
    let path = std::env::temp_dir().join(format!("ulb-demo-{name}-{}", std::process::id()));
    std::fs::write(&path, password).unwrap();
    path.to_string_lossy().into_owned()
}

async fn admin_signs_in_with(password: &str) -> bool {
    let admin = app::models::User::first_where(app::models::User::email.eq("admin@example.org"))
        .await
        .unwrap()
        .expect("admin");
    laravel::hash::check(password, admin.password.as_ref().expect("password")).await
}

/// A password file sets the demo accounts' password, also on a second run;
/// a run without one (a new random password) keeps it. The shortest
/// password allowed (12 characters) is accepted.
#[laravel::test]
async fn demo_seed_renews_passwords_only_from_a_file(app: Application) {
    // Built at run time: a literal password reads as a hard-coded secret to CodeQL.
    let first = format!("{:0>12}", std::process::id());
    let second = format!("{first}-{}", laravel::now());
    let first_file = password_file_with("first", &first);
    app.command_args(["demo:seed", "--only", "core-identity", "--password-file", &first_file])
        .await
        .assert_successful();
    assert!(admin_signs_in_with(&first).await);

    app.command_args(["demo:seed", "--only", "core-identity"])
        .await
        .assert_successful();
    assert!(
        admin_signs_in_with(&first).await,
        "a run without a file keeps the password"
    );

    let second_file = password_file_with("second", &second);
    app.command_args(["demo:seed", "--only", "core-identity", "--password-file", &second_file])
        .await
        .assert_successful();
    std::fs::remove_file(&first_file).unwrap();
    std::fs::remove_file(&second_file).unwrap();
    assert!(admin_signs_in_with(&second).await, "a file renews the password");
}

/// The demo administrator becomes a member of the root unit even when the
/// root has other members already.
#[laravel::test]
async fn the_demo_admin_joins_the_root_beside_its_other_members(app: Application) {
    use app::models::User;
    use app::org::OrgUnitMember;
    app.command_args(["demo:seed", "--only", "core-org"])
        .await
        .assert_successful();
    let root = app::org::load_tree().await.unwrap().root().expect("root");
    let other = User::first_where(User::email.eq("anna.weber@example.org"))
        .await
        .unwrap()
        .expect("anna");
    laravel::model::create!(OrgUnitMember {
        org_unit_id: root,
        user_id: other.id
    })
    .await
    .unwrap();
    app.command_args(["demo:seed", "--only", "core-roles"])
        .await
        .assert_successful();
    let admin = User::first_where(User::email.eq("admin@example.org"))
        .await
        .unwrap()
        .expect("admin");
    let members = OrgUnitMember::query()
        .filter(OrgUnitMember::org_unit_id.eq(root) & OrgUnitMember::user_id.eq(admin.id))
        .count()
        .await
        .unwrap();
    assert_eq!(members, 1);
}

/// A demo team may hold a space under another name already (the e2e setup
/// names it "Raum Team 1.1.1"; a team holds one space). Every demo set
/// still seeds, into that space: they find a demo space by its team.
#[laravel::test]
async fn demo_seed_uses_the_space_a_demo_team_already_has(app: Application) {
    app.command_args(["demo:seed", "--only", "core-org"])
        .await
        .assert_successful();
    let team = app::org::unit_by_ref("Team 1.1.1").await.unwrap().expect("team");
    let own = app::spaces::create_space(team.id, "Raum Team 1.1.1", ulb_core::InformationClass::V2)
        .await
        .unwrap();
    let file = password_file("own-space");
    app.command_args(["demo:seed", "--password-file", &file])
        .await
        .assert_successful();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(app::spaces::demo_space("Katalogdienste").await.unwrap().id, own.id);
    let sql = format!("SELECT count(*) FROM tickets WHERE space_id = {}", own.id);
    let tickets = db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(sql.clone())).scalar::<i64>().await)
        .await
        .unwrap()
        .unwrap_or(0);
    assert!(tickets > 0, "the demo tickets went to the team's space");
}

/// A name that is no demo space is refused, not guessed.
#[laravel::test]
async fn an_unknown_demo_space_is_missing(_app: Application) {
    let refused = app::spaces::demo_space("Nirgendwo").await;
    assert!(refused.is_err());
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

/// The artifact types of role Leitung's approval rules without a space.
async fn lead_rules_of_every_space() -> Vec<String> {
    let sql = "SELECT coalesce(string_agg(a.artifact_type, ',' ORDER BY a.artifact_type), '') FROM approval_rules a \
               JOIN roles r ON r.id = a.role_id WHERE r.name = 'Leitung' AND a.space_id IS NULL";
    let text = db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(sql)).scalar::<String>().await)
        .await
        .unwrap()
        .unwrap_or_default();
    text.split(',')
        .filter(|kind| !kind.is_empty())
        .map(str::to_owned)
        .collect()
}

#[laravel::test]
async fn demo_seed_brings_back_the_service_decision_rule_beside_others(app: Application) {
    let file = password_file("decision-rule");
    app.command_args(["demo:seed", "--password-file", &file])
        .await
        .assert_successful();
    let seeded = lead_rules_of_every_space().await;
    assert!(seeded.iter().any(|kind| kind == "SV") && seeded.len() > 1, "{seeded:?}");
    // Someone removed the services' rule; the other rules of the same
    // role stay. A new seed adds the missing one and nothing else.
    db::transaction(async |tx| {
        tx.query("DELETE FROM approval_rules WHERE artifact_type = 'SV'")
            .statement()
            .await
    })
    .await
    .unwrap();
    app.command_args(["demo:seed", "--password-file", &file])
        .await
        .assert_successful();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(lead_rules_of_every_space().await, seeded);
}
