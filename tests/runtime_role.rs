//! The runtime role (#147, WI-04, `okf/ops/database-roles.md`): the
//! application's login is a member of `ulb_runtime`, which owns no table,
//! may not touch the append-only trigger of `artifact_events` nor drop
//! anything, and holds exactly its rights on every table. The Compose smoke
//! in CI runs `tests/sql/runtime-role-check.sql` with the real login.

use laravel::db;
use laravel::testing::prelude::*;

/// What `ulb_runtime` may do on a table: `S`elect, `I`nsert, `U`pdate,
/// `D`elete, `T`runcate. A table guarded by an `*_append_only` trigger
/// (`artifact_events`, `bi_dashboard_versions`, any later one) only takes
/// reads and inserts, so its migration must revoke the rest.
fn expected(table: &str, append_only: bool) -> &'static str {
    match table {
        "artifact_events" => "SI",
        "ai_agent_turns" => "SI",
        "bi_pipeline_versions" => "SI",
        "bi_pipeline_deployments" => "SI",
        "migrations" => "S",
        _ if append_only => "SI",
        _ => "SIUD",
    }
}

/// Table, owner, append-only trigger, then SELECT, INSERT, UPDATE, DELETE,
/// TRUNCATE held by `ulb_runtime`.
type TableRights = (String, String, bool, bool, bool, bool, bool, bool);

#[laravel::test]
async fn the_runtime_role_holds_exactly_its_rights_on_every_table(_app: Application) {
    let rows: Vec<TableRights> = db::query!(
        "SELECT tablename::text, tableowner::text,
                EXISTS (SELECT 1 FROM pg_trigger t JOIN pg_proc p ON p.oid = t.tgfoid
                         WHERE t.tgrelid = format('public.%I', tablename)::regclass
                           AND p.proname LIKE '%append_only'),
                has_table_privilege('ulb_runtime', format('public.%I', tablename), 'SELECT'),
                has_table_privilege('ulb_runtime', format('public.%I', tablename), 'INSERT'),
                has_table_privilege('ulb_runtime', format('public.%I', tablename), 'UPDATE'),
                has_table_privilege('ulb_runtime', format('public.%I', tablename), 'DELETE'),
                has_table_privilege('ulb_runtime', format('public.%I', tablename), 'TRUNCATE')
           FROM pg_tables WHERE schemaname = 'public' ORDER BY tablename"
    )
    .select_as()
    .await
    .expect("tables");
    assert!(rows.len() > 20, "every table of the application: {}", rows.len());
    for (table, owner, append_only, select, insert, update, delete, truncate) in rows {
        let held: String = [
            (select, 'S'),
            (insert, 'I'),
            (update, 'U'),
            (delete, 'D'),
            (truncate, 'T'),
        ]
        .into_iter()
        .filter_map(|(held, letter)| held.then_some(letter))
        .collect();
        assert_eq!(held, expected(&table, append_only), "rights of ulb_runtime on {table}");
        assert_ne!(owner, "ulb_runtime", "{table} is owned by the runtime role");
    }
    let (superuser, login, create_role, create_db): (bool, bool, bool, bool) = db::query!(
        "SELECT rolsuper, rolcanlogin, rolcreaterole, rolcreatedb FROM pg_roles WHERE rolname = 'ulb_runtime'"
    )
    .select_one_as()
    .await
    .expect("role")
    .expect("ulb_runtime exists");
    assert_eq!((superuser, login, create_role, create_db), (false, false, false, false));
}

/// Every forbidden statement fails with "insufficient privilege" as the
/// runtime role, and an ordinary write still works. One statement, so the
/// test's transaction stays usable until its end.
#[laravel::test]
async fn the_runtime_role_cannot_bypass_the_append_only_log(_app: Application) {
    db::query!("SET LOCAL ROLE ulb_runtime")
        .statement()
        .await
        .expect("role");
    db::query!(
        "DO $$ BEGIN
           BEGIN ALTER TABLE artifact_events DISABLE TRIGGER ALL;
             RAISE EXCEPTION 'allowed: DISABLE TRIGGER'; EXCEPTION WHEN insufficient_privilege THEN NULL; END;
           BEGIN DROP TRIGGER artifact_events_no_change ON artifact_events;
             RAISE EXCEPTION 'allowed: DROP TRIGGER'; EXCEPTION WHEN insufficient_privilege THEN NULL; END;
           BEGIN DROP TABLE artifact_events;
             RAISE EXCEPTION 'allowed: DROP TABLE'; EXCEPTION WHEN insufficient_privilege THEN NULL; END;
           BEGIN TRUNCATE artifact_events;
             RAISE EXCEPTION 'allowed: TRUNCATE'; EXCEPTION WHEN insufficient_privilege THEN NULL; END;
           BEGIN UPDATE artifact_events SET action = 'forged';
             RAISE EXCEPTION 'allowed: UPDATE'; EXCEPTION WHEN insufficient_privilege THEN NULL; END;
           BEGIN DELETE FROM artifact_events;
             RAISE EXCEPTION 'allowed: DELETE'; EXCEPTION WHEN insufficient_privilege THEN NULL; END;
           BEGIN DELETE FROM migrations;
             RAISE EXCEPTION 'allowed: DELETE FROM migrations'; EXCEPTION WHEN insufficient_privilege THEN NULL; END;
           BEGIN CREATE TABLE public.forged (id int);
             RAISE EXCEPTION 'allowed: CREATE TABLE'; EXCEPTION WHEN insufficient_privilege THEN NULL; END;
           INSERT INTO bundle_switches (bundle, space_id, enabled, created_at, updated_at)
             VALUES ('runtime-check', 0, false, now(), now());
         END $$"
    )
    .statement()
    .await
    .unwrap_or_else(|error| panic!("{error}"));
}

/// `migrate:safe --runtime-login` and `db:runtime-login` create a login of
/// `ulb_runtime` only; a membership in another role is taken away, and the
/// login cannot drop the log.
#[laravel::test]
async fn the_runtime_login_is_a_member_of_ulb_runtime_only(_app: Application) {
    let login = format!("ulb_app_test_{}", std::process::id());
    let fresh = fresh_password();
    let password = fresh.as_str();
    app::migrations::runtime_login::ensure(&login, password)
        .await
        .expect("first");
    db::query!("SELECT set_config('ulb.test_login', {login}, true)")
        .statement()
        .await
        .expect("setting");
    db::query!("DO $$ BEGIN EXECUTE format('GRANT ulb_maintenance TO %I', current_setting('ulb.test_login')); END $$")
        .statement()
        .await
        .expect("grant");
    app::migrations::runtime_login::ensure(&login, password)
        .await
        .expect("renewed");
    let (login_allowed, superuser): (bool, bool) =
        db::query!("SELECT rolcanlogin, rolsuper FROM pg_roles WHERE rolname = {login}")
            .select_one_as()
            .await
            .expect("query")
            .expect("login exists");
    assert_eq!((login_allowed, superuser), (true, false));
    let roles: Vec<(String,)> = db::query!(
        "SELECT r.rolname::text FROM pg_auth_members m JOIN pg_roles r ON r.oid = m.roleid
           JOIN pg_roles l ON l.oid = m.member WHERE l.rolname = {login} ORDER BY 1"
    )
    .select_as()
    .await
    .expect("memberships");
    assert_eq!(roles, vec![("ulb_runtime".to_owned(),)]);
    let refused = app::migrations::runtime_login::ensure("ulb_runtime", password).await;
    assert_eq!(refused.map_err(|error| error.status().as_u16()), Err(422));
    db::query!("SELECT set_config('role', {login}, true)")
        .statement()
        .await
        .expect("role");
    let error = db::query!("DROP TABLE artifact_events")
        .statement()
        .await
        .expect_err("the login owns nothing");
    assert!(error.to_string().contains("must be owner"), "{error}");
}

#[laravel::test]
async fn the_console_creates_the_runtime_login_from_a_password_file(app: Application) {
    let login = format!("ulb_app_console_{}", std::process::id());
    let file = std::env::temp_dir().join(format!("ulb-runtime-console-{}", std::process::id()));
    std::fs::write(&file, format!("{}\n", fresh_password())).expect("file");
    let path = file.to_string_lossy().into_owned();
    app.command_args(["db:runtime-login", &login, "--password-file", &path])
        .await
        .assert_successful();
    let exists: Option<(bool,)> = db::query!("SELECT rolcanlogin FROM pg_roles WHERE rolname = {login}")
        .select_one_as()
        .await
        .expect("query");
    assert_eq!(exists, Some((true,)));
    app.command_args(["db:runtime-login", "Bad-Name", "--password-file", &path])
        .await
        .assert_failed()
        .assert_error_output_contains("no plain role name");
    app.command_args(["db:runtime-login", &login, "--password-file", "/nonexistent/ulb-pw"])
        .await
        .assert_failed()
        .assert_error_output_contains("cannot read");
}

/// A password made at run time: 48 hex digits from the clock and the process.
fn fresh_password() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    format!("{nanos:032x}{:016x}", std::process::id())
}
