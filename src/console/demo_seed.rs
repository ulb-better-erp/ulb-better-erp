//! `demo:seed`: the demo data of every bundle and core part
//! (`crate::registry::demo`, `okf/ops/demo-and-maintenance.md`). Never run
//! by the start or by `migrate`; refused outside local, testing and demo.

use std::path::PathBuf;

use laravel::console::{Console, command};

use crate::identity::demo::{ACCOUNTS_HINT, ADMIN};
use crate::identity::user_create::{MIN_PASSWORD_CHARS, read_password_file};
use crate::models::User;
use crate::registry::demo::{self, DemoContext};

/// Fill this installation with demo data: every bundle and core part brings
/// its own set. Runs again without harm. Only with APP_ENV local, testing or demo.
#[command("demo:seed")]
pub async fn demo_seed(
    /// Only these sets (and the sets they need), comma-separated keys.
    #[arg(long, value_delimiter = ',')]
    only: Vec<String>,
    /// A file holding the password of every demo account, existing ones
    /// included; without it the accounts this run creates get a new random
    /// password, printed once, and existing ones keep theirs.
    #[arg(long)]
    password_file: Option<PathBuf>,
    /// List the sets in run order and write nothing.
    #[arg(long)]
    list: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let sets = match demo::selection(&only) {
        Ok(sets) => sets,
        Err(problem) => {
            console.error(problem);
            return Ok(1);
        }
    };
    if list {
        for set in &sets {
            console.line(format!("{:<20} {}", set.key, set.description));
        }
        return Ok(0);
    }
    if let Err(problem) = demo::check_environment(laravel::config().app.env.as_str()) {
        console.error(problem);
        return Ok(1);
    }
    let (password, generated) = match password_file {
        Some(path) => (read_password_file(&path).await?, false),
        None => (random_password()?, true),
    };
    if password.chars().count() < MIN_PASSWORD_CHARS {
        console.error(format!("The password needs at least {MIN_PASSWORD_CHARS} characters."));
        return Ok(1);
    }
    let context = DemoContext {
        password: laravel::hash::make(&password).await?,
        renew_passwords: !generated,
    };
    // One run at a time, all or nothing: two runs at once (Playwright
    // workers each seed in `beforeAll`) both created the same demo accounts
    // and the second failed on the unique address (#339).
    let fresh = laravel::db::transaction(async |tx| {
        let key = demo::DEMO_LOCK;
        laravel::db::query!(tx, "SELECT pg_advisory_xact_lock({key})")
            .statement()
            .await?;
        let fresh = User::first_where(User::email.eq(ADMIN)).await?.is_none();
        demo::run(&sets, &context).await?;
        Ok::<_, laravel::Error>(fresh)
    })
    .await?;
    let keys: Vec<&str> = sets.iter().map(|set| set.key).collect();
    console.success(format!("Demo data of {} sets: {}.", sets.len(), keys.join(", ")));
    console.success(format!("Demo accounts: {ACCOUNTS_HINT}"));
    if generated && fresh {
        console.success(format!("Demo password (shown once): {password}"));
    } else if generated {
        console.success("The demo accounts keep their password; --password-file sets a new one.");
    }
    Ok(0)
}

/// 24 characters of `a-z` and `2-9`, from the system's random source.
fn random_password() -> laravel::Result<String> {
    const ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let bytes = ulb_core::secrets::random32().map_err(|error| laravel::abort_with(500, error.to_string()))?;
    Ok(bytes
        .iter()
        .take(24)
        .map(|byte| char::from(ALPHABET[usize::from(*byte) % ALPHABET.len()]))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_passwords_are_long_enough_and_differ() {
        let first = random_password().unwrap();
        assert_eq!(first.chars().count(), 24);
        assert!(first.chars().count() >= MIN_PASSWORD_CHARS);
        assert_ne!(first, random_password().unwrap());
    }

    #[test]
    fn random_passwords_use_the_whole_alphabet() {
        let text: String = (0..4).map(|_| random_password().unwrap()).collect();
        assert!(
            text.chars().all(|c| c.is_ascii_lowercase() || ('2'..='9').contains(&c)),
            "{text}"
        );
        let distinct: std::collections::BTreeSet<char> = text.chars().collect();
        // 96 draws from 32 characters: fewer than 9 distinct ones is all but impossible.
        assert!(distinct.len() > 8, "{distinct:?}");
    }
}
