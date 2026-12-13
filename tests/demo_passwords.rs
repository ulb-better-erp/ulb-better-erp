//! `demo:seed` and the passwords of the demo accounts: the shortest
//! password it takes, and which runs renew the password of an existing
//! account (only one with `--password-file`).

use std::ops::Deref;

use laravel::testing::prelude::*;

/// A password file, removed when dropped, also when an assertion fails.
struct PasswordFile(String);

impl Deref for PasswordFile {
    type Target = String;

    fn deref(&self) -> &String {
        &self.0
    }
}

impl Drop for PasswordFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn password_file(name: &str) -> PasswordFile {
    let path = std::env::temp_dir().join(format!("ulb-demo-pw-{name}-{}", std::process::id()));
    // Built at run time: a literal password reads as a hard-coded secret to CodeQL.
    std::fs::write(&path, format!("demo-{}-{}", std::process::id(), laravel::now())).unwrap();
    PasswordFile(path.to_string_lossy().into_owned())
}

/// A password file of exactly `chars` characters, built at run time.
fn password_of_length(name: &str, chars: usize) -> PasswordFile {
    let path = std::env::temp_dir().join(format!("ulb-demo-{name}-{}", std::process::id()));
    let password: String = format!("{}{}", std::process::id(), laravel::now())
        .chars()
        .cycle()
        .take(chars)
        .collect();
    std::fs::write(&path, password).unwrap();
    PasswordFile(path.to_string_lossy().into_owned())
}

#[laravel::test]
async fn demo_seed_takes_a_password_of_exactly_the_minimum_length(app: Application) {
    let short = password_of_length("eleven", 11);
    app.command_args([
        "demo:seed",
        "--only",
        "core-identity",
        "--password-file",
        short.as_str(),
    ])
    .await
    .assert_exit_code(1)
    .assert_error_output_contains("at least 12 characters");
    let exact = password_of_length("twelve", 12);
    app.command_args([
        "demo:seed",
        "--only",
        "core-identity",
        "--password-file",
        exact.as_str(),
    ])
    .await
    .assert_successful();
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
    std::fs::write(
        second.as_str(),
        format!("{}-other", std::fs::read_to_string(first.as_str()).unwrap()),
    )
    .unwrap();
    for (file, expected) in [(&first, &first), (&second, &second)] {
        app.command_args(["demo:seed", "--only", "core-identity", "--password-file", file.as_str()])
            .await
            .assert_successful();
        assert!(admin_has_password_of(expected).await, "a password file renews");
    }
    app.command_args(["demo:seed", "--only", "core-identity"])
        .await
        .assert_successful();
    assert!(
        admin_has_password_of(&second).await,
        "without a file the password stays"
    );
}
