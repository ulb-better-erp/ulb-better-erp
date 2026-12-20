//! Secrets of warehouse imports (PIPE-16, #767, slice 1;
//! `okf/architecture/bi-pipelines.md`).
//!
//! * **Write-only:** an author ([`AUTHOR`] on the root) creates, replaces
//!   and deletes a named secret; no answer ever carries its value
//!   (PIPE-16.1, 16.3).
//! * **At rest:** the value is encrypted with the application key, which
//!   the app reads from `APP_KEY_FILE` (PIPE-16.2).
//! * **Data class:** a secret has a class; only persons cleared for it on
//!   the root (`data_access::may_view`, the gate of every BI read) see,
//!   replace or delete it (PIPE-16.5). Hidden and missing secrets answer
//!   the same `404`; replacing a hidden one is refused like storing above
//!   the clearance, so a name tells no more than that it is taken.
//! * Airflow's handout at run time comes with the import nodes (slice 2).

use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;
use serde::Serialize;
use ulb_core::InformationClass;
use ulb_core::org::OrgTree;
use ulb_core::org::roles::Actor;
use ulb_core::zone::data_access::{self as access, Source};

use super::pipelines::AUTHOR;
use crate::org::load_tree;
use crate::zones::ZONE;

/// The longest value, in bytes.
pub const MAX_VALUE_BYTES: usize = 8192;

/// Where a value arrives on the REST and the MCP door: the input
/// middleware neither trims it nor turns an empty one into null there, so a
/// value is stored exactly as given (`crate::configure`).
pub const VALUE_FIELDS: [&str; 2] = ["secret_value", "params.arguments.secret_value"];

/// The pattern of a secret's name.
pub const NAME_PATTERN: &str = "^[a-z][a-z0-9_]{2,40}$";

/// The refusal of a class above the caller's clearance, also for
/// replacing a secret the caller may not see.
pub const ABOVE_CLEARANCE: &str = "this secret's class is above your clearance";

/// A secret for imports, without its value: the column `value` holds the
/// value encrypted with the application key (`laravel::crypt`), written
/// only by [`store`] and read only for the run that needs it, so loading
/// the model never decrypts it.
#[model(table = "bi_pipeline_secrets")]
pub struct BiPipelineSecret {
    pub id: u64,
    pub name: String,
    pub class: String,
    pub updated_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A secret shows its name, class and an account id; its value is
/// encrypted and never shown (PIPE-16).
impl ulb_core::Classified for BiPipelineSecret {
    const CLASS: InformationClass = InformationClass::V2;
}

/// What every answer shows of a secret: never its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SecretView {
    pub name: String,
    pub class: String,
    pub updated_by: u64,
    /// Unix seconds.
    pub updated_at: i64,
}

impl From<&BiPipelineSecret> for SecretView {
    fn from(secret: &BiPipelineSecret) -> Self {
        Self {
            name: secret.name.clone(),
            class: secret.class.clone(),
            updated_by: secret.updated_by,
            updated_at: secret.updated_at.as_second(),
        }
    }
}

/// Whether `name` matches [`NAME_PATTERN`] (the registry does not check
/// patterns of the input schema).
#[must_use]
pub fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && (3..=41).contains(&name.len())
        && chars.all(|char| char.is_ascii_lowercase() || char.is_ascii_digit() || char == '_')
}

/// The actor and the tree, when the caller holds [`AUTHOR`] on the root.
async fn author(user_id: u64) -> laravel::Result<Option<(Actor, OrgTree)>> {
    let tree = load_tree().await?;
    let actor = crate::roles::actor(user_id).await?;
    let holds = tree.root().is_some_and(|root| actor.holds(&tree, AUTHOR, root));
    Ok(holds.then_some((actor, tree)))
}

/// Whether `actor` is cleared for `class` on the root in this zone.
fn cleared(actor: &Actor, tree: &OrgTree, class: &str) -> bool {
    let (Some(root), Ok(class)) = (tree.root(), class.parse::<InformationClass>()) else {
        return false;
    };
    access::may_view(actor, tree, ZONE, &[Source { class, owner: root }])
}

/// The secrets `user_id` may see, by name; none without [`AUTHOR`].
///
/// # Errors
///
/// A database error.
pub async fn index(user_id: u64) -> laravel::Result<Vec<SecretView>> {
    let Some((actor, tree)) = author(user_id).await? else {
        return Ok(Vec::new());
    };
    let secrets = BiPipelineSecret::query().order_by(BiPipelineSecret::name).get().await?;
    Ok(secrets
        .iter()
        .filter(|secret| cleared(&actor, &tree, &secret.class))
        .map(SecretView::from)
        .collect())
}

/// The highest class `actor` is cleared for on the root; `None` when not
/// even V1 (no root).
fn ceiling(actor: &Actor, tree: &OrgTree) -> Option<&'static str> {
    ["V3", "V2", "V1"].into_iter().find(|class| cleared(actor, tree, class))
}

/// Creates the secret `name` or replaces its class and value, in one
/// statement: a replace happens only while the stored class is within the
/// caller's clearance, so neither a concurrent create nor a concurrent
/// raise of the class can be overwritten.
///
/// # Errors
///
/// `403` without [`AUTHOR`], for a class above the clearance or replacing a
/// secret above it; `422` for a name off [`NAME_PATTERN`], a class that is
/// no label or an empty or too long value; a database error.
pub async fn store(user_id: u64, name: &str, class: &str, value: &str) -> laravel::Result<SecretView> {
    let Some((actor, tree)) = author(user_id).await? else {
        return Err(laravel::abort(403));
    };
    check_input(name, class, value)?;
    let Some(ceiling) = ceiling(&actor, &tree).filter(|ceiling| class <= *ceiling) else {
        return Err(laravel::abort_with(403, ABOVE_CLEARANCE));
    };
    let ciphertext = laravel::crypt::encrypt_string(value)?;
    let now = laravel::now().timestamp();
    let stored: Option<i64> = db::query!(
        "INSERT INTO bi_pipeline_secrets (name, class, value, updated_by, created_at, updated_at)
         VALUES ({name}, {class}, {ciphertext}, {user_id}, {now}, {now})
         ON CONFLICT (name) DO UPDATE SET class = EXCLUDED.class, value = EXCLUDED.value,
             updated_by = EXCLUDED.updated_by, updated_at = EXCLUDED.updated_at
         WHERE bi_pipeline_secrets.class <= {ceiling}
         RETURNING id"
    )
    .scalar()
    .await?;
    if stored.is_none() {
        return Err(laravel::abort_with(403, ABOVE_CLEARANCE));
    }
    Ok(SecretView {
        name: name.to_owned(),
        class: class.to_owned(),
        updated_by: user_id,
        updated_at: now.as_second(),
    })
}

/// `422` for a name off [`NAME_PATTERN`], a class that is no label, or an
/// empty or too long value. Never names the value.
fn check_input(name: &str, class: &str, value: &str) -> laravel::Result<()> {
    if !valid_name(name) {
        return Err(laravel::abort_with(
            422,
            "a name starts with a small letter, then 2 to 40 small letters, digits or underscores",
        ));
    }
    if !["V1", "V2", "V3"].contains(&class) {
        return Err(laravel::abort_with(422, "the class is one of V1, V2 and V3"));
    }
    if value.is_empty() || value.len() > MAX_VALUE_BYTES {
        return Err(laravel::abort_with(
            422,
            format!("a value holds 1 to {MAX_VALUE_BYTES} bytes"),
        ));
    }
    Ok(())
}

/// Deletes the secret `name`, in one statement that also checks its class.
///
/// # Errors
///
/// `403` without [`AUTHOR`]; `404` when missing or above the clearance; a
/// database error.
pub async fn destroy(user_id: u64, name: &str) -> laravel::Result<String> {
    let Some((actor, tree)) = author(user_id).await? else {
        return Err(laravel::abort(403));
    };
    let ceiling = ceiling(&actor, &tree).ok_or_else(|| laravel::abort(404))?;
    let deleted: Option<i64> =
        db::query!("DELETE FROM bi_pipeline_secrets WHERE name = {name} AND class <= {ceiling} RETURNING id")
            .scalar()
            .await?;
    deleted.map(|_| name.to_owned()).ok_or_else(|| laravel::abort(404))
}
