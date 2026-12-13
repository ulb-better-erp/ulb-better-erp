//! The method of each artifact type (#45, ANF-06): RACI for requirements
//! and services, DACI for decision points [D]. A type without a setting
//! uses RACI; the method names the parts, it never changes who approves.

use laravel::db;
use serde::Serialize;
use ulb_bundle_approvals::Method;

use super::{ApprovalMethod, MANAGE, approvable};
use crate::org::load_tree;

/// The method of one artifact type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MethodView {
    /// The prefix, such as `TK`.
    pub artifact_type: &'static str,
    /// German name of the type.
    pub label: &'static str,
    /// `raci` or `daci`.
    pub method: &'static str,
}

/// The method of artifact type `prefix`: its setting, else RACI.
///
/// # Errors
///
/// A database error.
pub async fn method_of(prefix: &str) -> laravel::Result<Method> {
    Ok(ApprovalMethod::first_where(ApprovalMethod::artifact_type.eq(prefix))
        .await?
        .and_then(|row| Method::parse(&row.method))
        .unwrap_or(Method::Raci))
}

/// The method of every type that can be approved, sorted by prefix.
///
/// # Errors
///
/// A database error.
pub async fn methods() -> laravel::Result<Vec<MethodView>> {
    let mut all = Vec::new();
    for prefix in approvable() {
        all.push(MethodView {
            artifact_type: prefix,
            label: crate::references::type_of(prefix).map_or(prefix, |kind| kind.label),
            method: method_of(prefix).await?.key(),
        });
    }
    Ok(all)
}

/// `user_id` sets the method of artifact type `prefix` to `method` (a key).
/// One statement, so two managers at once leave the later setting.
///
/// # Errors
///
/// `403` without [`MANAGE`] on the root; `422` for a type that cannot be
/// approved or an unknown method; a database error.
pub async fn set_method(user_id: u64, prefix: &str, method: &str) -> laravel::Result<MethodView> {
    let tree = load_tree().await?;
    let root = tree
        .root()
        .ok_or_else(|| laravel::abort_with(500, "the organisation has no root"))?;
    crate::roles::require(user_id, &tree, MANAGE, root).await?;
    let prefix = prefix.trim();
    let prefix = approvable()
        .into_iter()
        .find(|known| *known == prefix)
        .ok_or_else(|| laravel::abort_with(422, format!("documents of type `{prefix}` cannot be approved")))?;
    let method = Method::parse(method.trim())
        .ok_or_else(|| laravel::abort_with(422, "the method is raci or daci"))?
        .key();
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO approval_methods (artifact_type, method, created_at, updated_at)
         VALUES ({prefix}, {method}, {now}, {now})
         ON CONFLICT (artifact_type) DO UPDATE SET method = EXCLUDED.method, updated_at = EXCLUDED.updated_at"
    )
    .update()
    .await?;
    Ok(MethodView {
        artifact_type: prefix,
        label: crate::references::type_of(prefix).map_or(prefix, |kind| kind.label),
        method,
    })
}
