//! `demo:keycloak-realm` (okf/ops/keycloak-demo.md): the realm holds the
//! local demo accounts, each linked to its Keycloak user by subject, never
//! by address; an account linked elsewhere keeps its link and stays out.

use app::models::User;
use laravel::auth::social::Provider;
use laravel::model::{create, update};
use laravel::testing::prelude::*;

#[laravel::test]
async fn the_realm_links_the_demo_accounts_by_subject(app: Application) -> laravel::Result<()> {
    let local = create!(User::factory() { email: "local@demo.example.test" }).await?;
    let mut elsewhere = create!(User::factory() { email: "elsewhere@demo.example.test" }).await?;
    update!(elsewhere {
        provider: &Provider::from("oidc"),
        provider_id: "someone-at-another-provider",
    })
    .await?;
    let disabled = create!(User::factory().disabled() { email: "disabled@demo.example.test" }).await?;

    let dir = std::env::temp_dir().join(format!("ulb-keycloak-realm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    app.command_args(["demo:keycloak-realm", "--dir", &dir.to_string_lossy()])
        .await
        .assert_successful()
        .assert_error_output_contains("Keycloak demo password (shown once)");

    let realm: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("ulb-demo-realm.json")).unwrap()).unwrap();
    let emails: Vec<&str> = realm["users"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|user| user["email"].as_str())
        .collect();
    assert!(emails.contains(&"local@demo.example.test"), "{emails:?}");
    assert!(!emails.contains(&"elsewhere@demo.example.test"), "{emails:?}");
    assert!(!emails.contains(&disabled.email.as_str()), "{emails:?}");

    let linked = User::find(local.id).await?.unwrap();
    let subject = format!("00000000-0000-4000-8000-{:012x}", local.id);
    assert_eq!(linked.provider_id.as_deref(), Some(subject.as_str()));
    let kept = User::find(elsewhere.id).await?.unwrap();
    assert_eq!(kept.provider_id.as_deref(), Some("someone-at-another-provider"));

    // A second run keeps the secret and the password and prints no password.
    let secret = std::fs::read_to_string(dir.join("client_secret")).unwrap();
    app.command_args(["demo:keycloak-realm", "--dir", &dir.to_string_lossy()])
        .await
        .assert_successful()
        .assert_error_output_missing("shown once");
    assert_eq!(std::fs::read_to_string(dir.join("client_secret")).unwrap(), secret);
    std::fs::remove_dir_all(&dir).unwrap();
    Ok(())
}
