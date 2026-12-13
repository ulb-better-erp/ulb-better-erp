//! Demo data (`okf/ops/demo-and-maintenance.md`): every feature bundle and
//! every core part brings its own demo set, registered with
//! `inventory::submit!` next to its code like its commands. `ulb demo:seed`
//! runs them in dependency order; nothing runs them on its own, and they
//! refuse every `APP_ENV` but the ones of [`DEMO_ENVIRONMENTS`].
//!
//! Rules every set keeps (checked by `tests/demo.rs` for all sets at once):
//! * it runs again without harm: every record is found or created by a
//!   natural key, so a second run changes no row count;
//! * invented names and `example` addresses only (GEN-01);
//! * every feature bundle has one, named by its bundle key;
//! * after all sets, every table holds a row unless `demo-exempt.txt`
//!   names it, and every table it names is still empty (a ratchet).

use std::future::Future;
use std::pin::Pin;

use laravel::hash::PasswordHash;

use crate::identity::environments::LOCAL_ACCOUNT_ENVIRONMENTS;

/// The `APP_ENV` names in which demo data may be written: the same as for
/// local accounts, because demo accounts sign in with a password.
pub const DEMO_ENVIRONMENTS: [&str; 3] = LOCAL_ACCOUNT_ENVIRONMENTS;

/// Prefix of the keys of core parts' sets (`core-org`); a bundle's set
/// carries the bundle key.
pub const CORE_PREFIX: &str = "core-";

/// What a set's seed returns.
pub type DemoFuture<'a> = Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>>;

/// A set's seed function.
pub type DemoSeed = for<'a> fn(&'a DemoContext) -> DemoFuture<'a>;

/// What every set may use.
#[derive(Debug, Clone)]
pub struct DemoContext {
    /// Hash of the one password of the demo accounts.
    pub password: PasswordHash,
    /// Whether existing demo accounts get it too (`--password-file`);
    /// otherwise only the accounts this run creates.
    pub renew_passwords: bool,
}

/// One demo set of a bundle or of a core part.
#[derive(Debug)]
pub struct DemoSet {
    /// The bundle key, or `core-<part>` for a part of the core.
    pub key: &'static str,
    /// Keys of the sets whose records this set uses.
    pub depends_on: &'static [&'static str],
    /// One line for `demo:seed --list`.
    pub description: &'static str,
    /// Finds or creates the records.
    pub seed: DemoSeed,
}

inventory::collect!(DemoSet);

impl ulb_core::Bundle for DemoSet {
    fn key(&self) -> ulb_core::BundleKey {
        self.key
    }

    fn depends_on(&self) -> &[ulb_core::BundleKey] {
        self.depends_on
    }
}

/// Every registered set in the order it runs: dependencies first.
///
/// # Errors
///
/// A duplicate or invalid key, a missing dependency or a cycle.
pub fn ordered() -> Result<Vec<&'static DemoSet>, String> {
    let all: Vec<&'static DemoSet> = inventory::iter::<DemoSet>.into_iter().collect();
    order(&all)
}

/// `sets` in dependency order.
///
/// # Errors
///
/// A duplicate or invalid key, a missing dependency or a cycle.
pub fn order(sets: &[&'static DemoSet]) -> Result<Vec<&'static DemoSet>, String> {
    let entries: Vec<&dyn ulb_core::Bundle> = sets.iter().map(|set| *set as &dyn ulb_core::Bundle).collect();
    let keys = ulb_core::resolve(&entries).map_err(|error| format!("demo sets: {error}"))?;
    Ok(keys
        .into_iter()
        .filter_map(|key| sets.iter().copied().find(|set| set.key == key))
        .collect())
}

/// The sets `only` names and everything they need, in run order; all sets
/// when `only` is empty.
///
/// # Errors
///
/// An unknown key, or what [`ordered`] refuses.
pub fn selection(only: &[String]) -> Result<Vec<&'static DemoSet>, String> {
    let all = ordered()?;
    if only.is_empty() {
        return Ok(all);
    }
    let mut wanted: Vec<&str> = Vec::new();
    let mut stack: Vec<&str> = Vec::new();
    for key in only {
        let set = all
            .iter()
            .find(|set| set.key == key)
            .ok_or_else(|| format!("unknown demo set `{key}`; `demo:seed --list` names them"))?;
        stack.push(set.key);
    }
    while let Some(key) = stack.pop() {
        if wanted.contains(&key) {
            continue;
        }
        wanted.push(key);
        if let Some(set) = all.iter().find(|set| set.key == key) {
            stack.extend(set.depends_on.iter().copied());
        }
    }
    Ok(all.into_iter().filter(|set| wanted.contains(&set.key)).collect())
}

/// Whether demo data may be written in `app_env`.
///
/// # Errors
///
/// The message to refuse with.
pub fn check_environment(app_env: &str) -> Result<(), String> {
    if DEMO_ENVIRONMENTS.contains(&app_env) {
        return Ok(());
    }
    Err(format!(
        "Demo data only with APP_ENV {}, not `{app_env}`.",
        DEMO_ENVIRONMENTS.join(", ")
    ))
}

/// Key of the PostgreSQL advisory lock held while seeding; spells
/// `ulb_demo`, far from the small keys of the write locks.
pub const DEMO_LOCK: i64 = 0x756c_625f_6465_6d6f;

/// Runs `sets` in the given order, one run at a time: two runs at once (the
/// e2e projects seed in parallel) would both find a demo row missing and
/// insert it twice.
///
/// # Errors
///
/// The first set that fails, named.
pub async fn run(sets: &[&'static DemoSet], context: &DemoContext) -> laravel::Result<()> {
    laravel::db::transaction(async |tx| {
        let key = DEMO_LOCK;
        laravel::db::query!(tx, "SELECT pg_advisory_xact_lock({key})")
            .statement()
            .await?;
        for set in sets {
            (set.seed)(context)
                .await
                .map_err(|error| laravel::abort_with(500, format!("demo set `{}`: {error}", set.key)))?;
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing(_: &DemoContext) -> DemoFuture<'_> {
        Box::pin(async { Ok(()) })
    }

    static BASE: DemoSet = DemoSet {
        key: "core-base",
        depends_on: &[],
        description: "",
        seed: nothing,
    };
    static TOP: DemoSet = DemoSet {
        key: "top-set",
        depends_on: &["core-base"],
        description: "",
        seed: nothing,
    };
    static LOOSE: DemoSet = DemoSet {
        key: "loose",
        depends_on: &["missing"],
        description: "",
        seed: nothing,
    };

    #[test]
    fn dependencies_run_first() {
        let keys: Vec<&str> = order(&[&TOP, &BASE]).unwrap().iter().map(|set| set.key).collect();
        assert_eq!(keys, ["core-base", "top-set"]);
    }

    #[test]
    fn a_missing_dependency_is_refused() {
        let error = order(&[&LOOSE]).unwrap_err();
        assert!(error.starts_with("demo sets: "), "{error}");
        assert!(error.contains("missing"), "{error}");
    }

    #[test]
    fn demo_data_only_in_local_test_and_demo_environments() {
        for env in ["local", "testing", "demo"] {
            assert_eq!(check_environment(env), Ok(()), "{env}");
        }
        for env in ["production", "staging", "Demo", ""] {
            let error = check_environment(env).unwrap_err();
            assert!(error.contains(&format!("not `{env}`")), "{error}");
        }
    }
}
