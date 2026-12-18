use laravel::testing::prelude::*;

fn fresh_dir(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!("ulb-console-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.to_string_lossy().into_owned()
}

#[laravel::test]
async fn secrets_init_writes_once_and_then_keeps_the_files(app: Application) {
    let dir = fresh_dir("once");
    app.command_args(["secrets:init", "--dir", &dir])
        .await
        .assert_successful()
        .assert_output_contains("created app_key")
        .assert_output_contains("created database_url")
        .assert_output_contains("created db_password");
    let url = std::fs::read_to_string(format!("{dir}/database_url")).unwrap();
    assert!(
        url.starts_with("postgres://ulb:") && url.ends_with("@db:5432/ulb"),
        "{url}"
    );
    // Only the app image reads the application key (#598).
    assert_eq!(mode_of(&format!("{dir}/app_key")), 0o400);
    assert_eq!(mode_of(&format!("{dir}/db_password")), 0o444);
    app.command_args(["secrets:init", "--dir", &dir])
        .await
        .assert_successful()
        .assert_no_output();
    std::fs::remove_dir_all(&dir).unwrap();
}

fn mode_of(path: &str) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// An installation written before #598, every file 0444: the next start
/// closes them, says which, and writes nothing new.
#[laravel::test]
async fn secrets_init_tightens_files_written_before_598(app: Application) {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let dir = fresh_dir("tighten");
    app.command_args(["secrets:init", "--dir", &dir])
        .await
        .assert_successful();
    for name in ulb_core::secrets::FILES {
        let path = format!("{dir}/{name}");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
    }
    let group = std::fs::metadata(format!("{dir}/app_key")).unwrap().gid();
    app.command_args(["secrets:init", "--dir", &dir, "--shared-group", &group.to_string()])
        .await
        .assert_successful()
        .assert_output_contains("tightened app_key")
        .assert_output_contains("tightened redis_password")
        .assert_output_missing("tightened db_password")
        .assert_output_missing("created");
    assert_eq!(mode_of(&format!("{dir}/app_key")), 0o400);
    assert_eq!(mode_of(&format!("{dir}/redis_password")), 0o440);
    assert_eq!(mode_of(&format!("{dir}/db_password")), 0o444);
    app.command_args(["secrets:init", "--dir", &dir, "--shared-group", &group.to_string()])
        .await
        .assert_successful()
        .assert_no_output();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[laravel::test]
async fn secrets_init_takes_host_and_database_name(app: Application) {
    let dir = fresh_dir("names");
    app.command_args(["secrets:init", "--dir", &dir, "--db-host", "pg", "--db-name", "erp"])
        .await
        .assert_successful();
    let url = std::fs::read_to_string(format!("{dir}/database_url")).unwrap();
    assert!(
        url.starts_with("postgres://erp:") && url.ends_with("@pg:5432/erp"),
        "{url}"
    );
    // The runtime login of #147 reaches the same database.
    let runtime = std::fs::read_to_string(format!("{dir}/runtime_database_url")).unwrap();
    assert!(
        runtime.starts_with("postgres://erp_app:") && runtime.ends_with("@pg:5432/erp"),
        "{runtime}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[laravel::test]
async fn secrets_init_refuses_half_a_database_secret(app: Application) {
    let dir = fresh_dir("half");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(format!("{dir}/db_password"), "x").unwrap();
    app.command_args(["secrets:init", "--dir", &dir])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("only one of db_password and database_url");
    std::fs::remove_dir_all(&dir).unwrap();
}

// Port 8000 is free in the test job; the success path needs a server and
// runs in the Compose smoke of the job "Image".
#[laravel::test]
async fn healthcheck_fails_without_a_server(app: Application) {
    app.command("healthcheck").await.assert_exit_code(1);
}

/// The scheduler runs exactly the tasks of `tests/fixtures/schedule.txt`,
/// each at its pace: a task whose registration goes missing stops polling
/// or delivering without any other test noticing.
#[laravel::test]
async fn the_schedule_runs_exactly_the_declared_tasks(app: Application) {
    let listed = app.command_args(["schedule:list", "--json"]).await;
    listed.assert_successful();
    let tasks: Vec<serde_json::Value> = serde_json::from_str(listed.output()).expect("schedule:list --json");
    let mut actual: Vec<String> = tasks
        .iter()
        .map(|task| {
            let repeat = task["repeat_seconds"]
                .as_u64()
                .map_or_else(|| "-".to_owned(), |seconds| seconds.to_string());
            format!(
                "{} {} {repeat}",
                task["expression"].as_str().unwrap_or("?"),
                task["command"].as_str().unwrap_or("?")
            )
        })
        .collect();
    let declared =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/schedule.txt")).unwrap();
    let mut expected: Vec<String> = declared
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect();
    actual.sort();
    expected.sort();
    assert_eq!(actual, expected);
}
