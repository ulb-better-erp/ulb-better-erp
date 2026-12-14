//! `demo:keycloak-realm` (okf/ops/keycloak-demo.md): the Keycloak realm of
//! a demo instance, generated from its local demo accounts, so that the
//! demo signs in through a real OpenID Connect provider with the same
//! people as the quick switch. Demo, local and testing only; production
//! uses the organisation's own provider through the `OIDC_*` settings.

use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;

use laravel::console::{Console, command};
use serde_json::{Value, json};

use laravel::auth::social::Provider;
use laravel::model::update;

use crate::identity::OIDC;
use crate::identity::environments::LOCAL_ACCOUNT_ENVIRONMENTS;
use crate::models::User;

/// Name of the realm; part of the `OIDC_*` addresses in `compose.keycloak.yaml`.
pub const REALM: &str = "ulb-demo";
/// The client the platform signs in as.
pub const CLIENT_ID: &str = "ulb-better-erp";
/// File names in `--dir`.
pub const REALM_FILE: &str = "ulb-demo-realm.json";
pub const CLIENT_SECRET_FILE: &str = "client_secret";
pub const PASSWORD_FILE: &str = "demo_password";

/// One person of the realm: `subject` is the Keycloak user id, which the
/// provider sends as `sub` and the account is linked to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub subject: String,
    pub email: String,
    pub name: String,
}

/// The fixed Keycloak user id of account `id`: a valid UUID, so the same
/// account gets the same subject in every regenerated realm.
#[must_use]
pub fn subject(id: u64) -> String {
    format!("00000000-0000-4000-8000-{id:012x}")
}

/// The realm import of Keycloak: one confidential client whose only
/// redirect is the platform's callback, one user per person with a
/// verified address and `password`. No self-registration.
#[must_use]
pub fn realm(app_url: &str, client_secret: &str, password: &str, people: &[Person]) -> Value {
    let base = app_url.trim_end_matches('/');
    let users: Vec<Value> = people
        .iter()
        .map(|person| {
            let name = person.name.trim();
            let (first, last) = name.rsplit_once(' ').unwrap_or((name, "Demo"));
            json!({
                "id": person.subject,
                "username": person.email,
                "email": person.email,
                "emailVerified": true,
                "enabled": true,
                "firstName": if first.is_empty() { person.email.as_str() } else { first },
                "lastName": last,
                "credentials": [{ "type": "password", "value": password, "temporary": false }],
            })
        })
        .collect();
    json!({
        "realm": REALM,
        "enabled": true,
        "sslRequired": "external",
        "registrationAllowed": false,
        "resetPasswordAllowed": false,
        "loginWithEmailAllowed": true,
        "clients": [{
            "clientId": CLIENT_ID,
            "enabled": true,
            "protocol": "openid-connect",
            "publicClient": false,
            "clientAuthenticatorType": "client-secret",
            "secret": client_secret,
            "standardFlowEnabled": true,
            "directAccessGrantsEnabled": false,
            "implicitFlowEnabled": false,
            "serviceAccountsEnabled": false,
            "redirectUris": [format!("{base}/auth/oidc/callback")],
            "webOrigins": [base],
        }],
        "users": users,
    })
}

/// Reads `dir/name`, or writes `make()` there first (mode `mode`, never
/// over a file that appeared meanwhile). The flag says whether it was new.
fn read_or_create(dir: &Path, name: &str, mode: u32, make: impl Fn() -> String) -> std::io::Result<(String, bool)> {
    let path = dir.join(name);
    match std::fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => return Ok((text.trim().to_owned(), false)),
        Ok(_) | Err(_) => {}
    }
    let value = make();
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&path)?
        .write_all(value.as_bytes())?;
    Ok((value, true))
}

/// 32 characters of `a-z` and `2-9` from the system's random source.
fn random_text() -> String {
    const ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
    ulb_core::secrets::random32()
        .map(|bytes| {
            bytes
                .iter()
                .map(|byte| char::from(ALPHABET[usize::from(*byte) % ALPHABET.len()]))
                .collect()
        })
        .unwrap_or_default()
}

/// Write the Keycloak realm of this demo instance into `--dir`.
#[command("demo:keycloak-realm")]
async fn keycloak_realm(
    /// Directory Keycloak imports from; also holds the client secret and the demo password.
    #[arg(long, default_value = "/run/ulb-keycloak")]
    dir: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    let config = laravel::config();
    let env = config.app.env.clone();
    if !LOCAL_ACCOUNT_ENVIRONMENTS.contains(&env.as_str()) {
        console.error(format!(
            "The Keycloak realm of a demo only with APP_ENV {}, not `{env}`.",
            LOCAL_ACCOUNT_ENVIRONMENTS.join(", ")
        ));
        return Ok(1);
    }
    let dir = Path::new(&dir);
    let io = |error: std::io::Error| laravel::abort_with(500, format!("{}: {error}", dir.display()));
    std::fs::create_dir_all(dir).map_err(io)?;
    // 0o444: Keycloak and the platform read these as other users; demo values only.
    let (secret, _) = read_or_create(dir, CLIENT_SECRET_FILE, 0o444, random_text).map_err(io)?;
    let (password, new_password) = read_or_create(dir, PASSWORD_FILE, 0o444, random_text).map_err(io)?;
    let accounts = User::query()
        .filter(User::password.is_not_null() & User::disabled_at.is_null())
        .order_by(User::id)
        .get()
        .await?;
    let provider = Provider::from(OIDC);
    let mut people = Vec::new();
    for mut user in accounts {
        // Linked explicitly by this demo command, never by address (I4 in
        // okf/architecture/identity.md): an account with another link keeps it.
        let subject = subject(user.id);
        if user.provider.is_none() {
            update!(user {
                provider: &provider,
                provider_id: &subject,
            })
            .await?;
        } else if user.provider_id.as_deref() != Some(subject.as_str()) {
            continue;
        }
        people.push(Person {
            subject,
            email: user.email,
            name: user.name,
        });
    }
    let text = serde_json::to_string_pretty(&realm(&config.app.url, &secret, &password, &people))
        .map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let realm_path = dir.join(REALM_FILE);
    let _ = std::fs::remove_file(&realm_path);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o444)
        .open(&realm_path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(io)?;
    console.success(format!("Keycloak realm {REALM} with {} demo accounts.", people.len()));
    if new_password {
        console.success(format!("Keycloak demo password (shown once): {password}"));
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people() -> Vec<Person> {
        vec![
            Person {
                subject: subject(1),
                email: "admin@demo.example".to_owned(),
                name: "Ada Admin".to_owned(),
            },
            Person {
                subject: subject(42),
                email: "solo@demo.example".to_owned(),
                name: "Solo".to_owned(),
            },
        ]
    }

    #[test]
    fn the_realm_has_one_confidential_client_with_only_the_callback() {
        // Built at run time: a literal here reads as a hard-coded password to CodeQL.
        let (secret, password) = (random_text(), random_text());
        let realm = realm("https://demo.example.test/", &secret, &password, &people());
        assert_eq!(realm["realm"], REALM);
        assert_eq!(realm["registrationAllowed"], false);
        let clients = realm["clients"].as_array().unwrap();
        assert_eq!(clients.len(), 1);
        assert_eq!(clients[0]["clientId"], CLIENT_ID);
        assert_eq!(clients[0]["publicClient"], false);
        assert_eq!(clients[0]["secret"], secret.as_str());
        assert_eq!(clients[0]["directAccessGrantsEnabled"], false);
        assert_eq!(
            clients[0]["redirectUris"],
            json!(["https://demo.example.test/auth/oidc/callback"])
        );
    }

    #[test]
    fn every_person_is_a_verified_user_with_the_demo_password() {
        let (secret, password) = (random_text(), random_text());
        let realm = realm("http://localhost:8000", &secret, &password, &people());
        let users = realm["users"].as_array().unwrap();
        assert_eq!(users.len(), 2);
        assert_eq!(users[0]["id"], "00000000-0000-4000-8000-000000000001");
        assert_eq!(users[1]["id"], "00000000-0000-4000-8000-00000000002a");
        assert_eq!(users[0]["email"], "admin@demo.example");
        assert_eq!(users[0]["username"], "admin@demo.example");
        assert_eq!(users[0]["emailVerified"], true);
        assert_eq!(users[0]["firstName"], "Ada");
        assert_eq!(users[0]["lastName"], "Admin");
        assert_eq!(users[1]["firstName"], "Solo");
        assert_eq!(users[1]["lastName"], "Demo");
        assert_eq!(users[1]["credentials"][0]["value"], password.as_str());
        assert_eq!(users[1]["credentials"][0]["temporary"], false);
    }

    #[test]
    fn a_secret_file_is_created_once_and_then_kept() {
        let dir = std::env::temp_dir().join(format!("ulb-kc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (first, new) = read_or_create(&dir, "x", 0o444, || "one".to_owned()).unwrap();
        assert_eq!((first.as_str(), new), ("one", true));
        let (again, new) = read_or_create(&dir, "x", 0o444, || "two".to_owned()).unwrap();
        assert_eq!((again.as_str(), new), ("one", false));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn random_texts_are_long_and_differ() {
        let first = random_text();
        assert_eq!(first.chars().count(), 32);
        assert_ne!(first, random_text());
    }
}
