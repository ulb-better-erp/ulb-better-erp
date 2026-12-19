//! The page `/data-connections` (#369): the connection kinds with the
//! class each is cleared for, a pending raise, and the links of services
//! to each kind. Only for the holders of `data_access.connections.clear`
//! at the root (`403` for everyone else); the entry in the navigation is
//! theirs too. The forms call the commands over REST.

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use ulb_core::registry::CORE;

use super::{list, require_clear};
use crate::models::User;
use crate::registry::navigation::{GateFuture, NavGate};
use crate::registry::{NavEntry, Views};

inventory::submit! {
    NavEntry { bundle: CORE, path: "/data-connections", label: "Anbindungen", icon: "flow" }
}

inventory::submit! {
    NavGate { path: "/data-connections", visible: may_see }
}

/// The gate runs on every page a signed-in person opens, so it first asks
/// one cheap question: does any role of theirs carry the key at all? Only
/// then the full rule (key at the root, by the role rules) decides.
fn may_see(user_id: u64) -> GateFuture {
    Box::pin(async move {
        if !holds_key_somewhere(user_id).await.unwrap_or(false) {
            return false;
        }
        match User::find(user_id).await {
            Ok(Some(user)) => require_clear(&user).await.is_ok(),
            _ => false,
        }
    })
}

/// Whether a role assigned to `user_id` carries `data_access.connections.clear`
/// anywhere: necessary for holding it at the root, never sufficient.
async fn holds_key_somewhere(user_id: u64) -> laravel::Result<bool> {
    use crate::roles::{RoleAssignment, RolePermission};
    let roles: Vec<u64> = RolePermission::query()
        .filter(RolePermission::permission.eq(ulb_core::zone::data_access::CONNECTIONS_CLEAR))
        .get()
        .await?
        .into_iter()
        .map(|permission| permission.role_id)
        .collect();
    if roles.is_empty() {
        return Ok(false);
    }
    Ok(!RoleAssignment::query()
        .filter(RoleAssignment::user_id.eq(user_id))
        .filter(RoleAssignment::role_id.is_in(roles))
        .get()
        .await?
        .is_empty())
}

inventory::submit! {
    Views {
        bundle: CORE,
        prefix: "/data-connections",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", index);
            });
        },
        params: &[],
    }
}

/// `GET /data-connections`: the kinds with their links.
async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    require_clear(&user).await?;
    let connections = list(&user).await?;
    let links = super::links::all().await?;
    Ok(inertia::render(
        "data-connections/Index",
        props! {
            connections => connections["connections"].clone(),
            links => links,
        },
    ))
}
