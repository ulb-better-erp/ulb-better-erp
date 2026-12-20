//! Airflow's token for the platform's API (#376, `compose.bi.yaml`):
//! `bi:airflow-token` issues the read-only token of a technical account and
//! writes it to the file Airflow reads, never to the screen.

use std::os::unix::fs::PermissionsExt as _;

use app::models::User;
use laravel::testing::prelude::*;

/// A fresh directory of the test's own: its files get the group of the
/// directory, as in Airflow's setgid directory (a shared `/tmp` may belong
/// to another group, such as on CI).
fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ulb-airflow-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    dir
}

fn temp_path(name: &str) -> String {
    temp_dir(name).join("ulb_api_token").to_string_lossy().into_owned()
}

fn clean(path: &str) {
    std::fs::remove_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
}

async fn deployed(app: &Application, token: &str) -> u16 {
    app.get("/api/bi/deployed-pipelines")
        .header("authorization", format!("Bearer {token}"))
        .header("accept", "application/json")
        .await
        .status()
        .as_u16()
}

#[laravel::test]
async fn the_token_goes_to_the_file_for_airflows_group_only(app: Application) {
    let path = temp_path("token");
    let run = app
        .command_args(["bi:airflow-token", "Airflow@BI.Example.test", "--file", &path])
        .await;
    run.assert_successful().assert_error_output_contains("written to");
    let token = std::fs::read_to_string(&path).unwrap();
    assert!(ulb_core::zone::reader::is_token(&token), "{token}");
    assert!(!run.output().contains(&token), "the token is never printed");
    assert!(!run.error_output().contains(&token), "the token is never printed");
    let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o440, "owner and group read, nobody writes");
    assert_eq!(
        deployed(&app, &token).await,
        200,
        "the token reads the deployed pipelines"
    );
    let account = User::first_where(User::email.eq("airflow@bi.example.test"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(account.name, "Airflow (BI)");

    // A second run replaces the token: the old one stops working.
    app.command_args(["bi:airflow-token", "airflow@bi.example.test", "--file", &path])
        .await
        .assert_successful();
    let renewed = std::fs::read_to_string(&path).unwrap();
    assert_ne!(renewed, token);
    assert_ne!(deployed(&app, &token).await, 200, "the old token no longer reads");
    assert_eq!(deployed(&app, &renewed).await, 200);
    clean(&path);
}

#[laravel::test]
async fn a_persons_account_gets_no_token_and_no_file(app: Application) {
    let staff = User::factory().create().await.unwrap();
    let path = temp_path("person");
    app.command_args(["bi:airflow-token", &staff.email, "--file", &path])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("is a person's account");
    assert!(!std::path::Path::new(&path).exists());
    clean(&path);
}

#[laravel::test]
async fn an_unwritable_file_fails_without_a_token_on_the_screen(app: Application) {
    let path = "/nonexistent-dir/ulb_api_token";
    let run = app
        .command_args(["bi:airflow-token", "airflow@bi.example.test", "--file", path])
        .await;
    run.assert_exit_code(1)
        .assert_error_output_contains("could not be written");
}

#[laravel::test]
async fn a_file_airflow_could_not_read_keeps_the_working_token(app: Application) {
    let path = temp_path("keep");
    app.command_args(["bi:airflow-token", "airflow@bi.example.test", "--file", &path])
        .await
        .assert_successful();
    let token = std::fs::read_to_string(&path).unwrap();
    clean(&path);

    // Unwritable: refused before a new token is issued.
    app.command_args([
        "bi:airflow-token",
        "airflow@bi.example.test",
        "--file",
        "/nonexistent-dir/ulb_api_token",
    ])
    .await
    .assert_exit_code(1);
    assert_eq!(deployed(&app, &token).await, 200, "the working token stays");

    // A directory without the setgid bit: the token would get the writer's
    // group, not the one Airflow reads through.
    let dir = foreign_group_dir("group");
    let file = dir.join("ulb_api_token").to_string_lossy().into_owned();
    app.command_args(["bi:airflow-token", "airflow@bi.example.test", "--file", &file])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("setgid");
    assert_eq!(deployed(&app, &token).await, 200, "the working token stays");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        0,
        "no draft with a token stays behind"
    );
    std::fs::remove_dir(&dir).unwrap();
}

/// A fresh directory whose group is not the group new files get.
fn foreign_group_dir(name: &str) -> std::path::PathBuf {
    use std::os::unix::fs::MetadataExt as _;
    let dir = temp_dir(name);
    let probe = dir.join("probe");
    std::fs::write(&probe, "").unwrap();
    let own = std::fs::metadata(&probe).unwrap().gid();
    std::fs::remove_file(&probe).unwrap();
    let groups = std::process::Command::new("id").arg("-G").output().unwrap();
    let candidates = String::from_utf8(groups.stdout).unwrap();
    let foreign = candidates
        .split_whitespace()
        .filter_map(|gid| gid.parse::<u32>().ok())
        .chain([4242])
        .filter(|gid| *gid != own)
        .find(|gid| std::os::unix::fs::chown(&dir, None, Some(*gid)).is_ok());
    assert!(foreign.is_some(), "no second group to give the directory");
    dir
}

#[laravel::test]
async fn a_failed_write_leaves_no_draft_with_the_token(app: Application) {
    // The target is a directory: the token cannot replace it.
    let path = temp_path("taken");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(format!("{path}/keep"), "").unwrap();
    app.command_args(["bi:airflow-token", "airflow@bi.example.test", "--file", &path])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("no longer works, run again");
    assert!(
        !std::path::Path::new(&format!("{path}.new")).exists(),
        "no draft with a token stays behind"
    );
    clean(&path);
}
