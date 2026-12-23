//! Navigation entries of bundles: a bundle's page without route
//! parameters (such as `/catalog`) registers an entry for the left
//! navigation with `inventory::submit!`, next to its views, so no shared
//! list names it (okf/architecture/shell.md). The shell shows the entries
//! of the bundles that are on for the instance, below its own.
//! `tests/navigation.rs` walks every page route: a page without parameters
//! has an entry (or the shell links it), a page of one space is a slot of
//! the space page; so no page is left that nobody can click to.

use serde_json::{Value, json};
use ulb_core::registry as rules;

/// One entry of the left navigation for a bundle's page.
#[derive(Debug)]
pub struct NavEntry {
    /// The bundle key; the entry is shown while the bundle is on for the instance.
    pub bundle: &'static str,
    /// The page, a route of the bundle's views without parameters, such as `/catalog`.
    pub path: &'static str,
    /// The German text of the entry.
    pub label: &'static str,
    /// The icon before the text (`resources/js/ui/Icon.tsx`).
    pub icon: &'static str,
}

inventory::collect!(NavEntry);

/// What a [`NavGate`] answers: whether the entry is shown to the user.
pub type GateFuture = std::pin::Pin<Box<dyn std::future::Future<Output = bool> + Send>>;

/// Limits the entry for `path` to the users `visible` says yes to (the
/// holders of a key, say). An entry without a gate is shown to everyone
/// signed in. The page itself must refuse the others too: the gate only
/// spares them a link that leads to a `403`. An error counts as "no".
#[derive(Debug)]
pub struct NavGate {
    /// The page, as in [`NavEntry::path`].
    pub path: &'static str,
    /// Whether the user with this id sees the entry.
    pub visible: fn(u64) -> GateFuture,
}

inventory::collect!(NavGate);

/// What a [`PortalSection`] loads for a user.
pub type SectionFuture = std::pin::Pin<Box<dyn std::future::Future<Output = laravel::Result<Value>> + Send>>;

/// A section another bundle adds to the stakeholder portal `/portal`, such
/// as the service ideas a person submitted (SLC-09.3): the portal shows it
/// while that bundle is on and needs no dependency on it.
#[derive(Debug)]
pub struct PortalSection {
    /// The bundle that fills it.
    pub bundle: &'static str,
    /// The key the page knows it by.
    pub key: &'static str,
    /// Its content for the user with this id.
    pub load: fn(u64) -> SectionFuture,
}

inventory::collect!(PortalSection);

/// The portal sections of the bundles that are on, by key, for `user_id`.
///
/// # Errors
///
/// A database error.
pub async fn portal_sections(user_id: u64) -> laravel::Result<serde_json::Map<String, Value>> {
    let switches = super::all_switches().await?;
    let mut out = serde_json::Map::new();
    for section in inventory::iter::<PortalSection> {
        if !rules::is_on(section.bundle, None, &switches, &super::depends_on) {
            continue;
        }
        // A failing section stays out; the portal and its other sections stay.
        match (section.load)(user_id).await {
            Ok(content) => {
                out.insert(section.key.to_owned(), content);
            }
            Err(error) => tracing::warn!(section = section.key, ?error, "portal section left out"),
        }
    }
    Ok(out)
}

/// Every registered entry, sorted by text.
#[must_use]
pub fn entries() -> Vec<&'static NavEntry> {
    let mut all: Vec<&'static NavEntry> = inventory::iter::<NavEntry>.into_iter().collect();
    all.sort_by_key(|entry| entry.label);
    all
}

/// The entries of the bundles that are on for the instance and that
/// `user_id` may see, for the shared prop `navigation`.
///
/// # Errors
///
/// A database error while reading the switches.
pub async fn shown(user_id: u64) -> laravel::Result<Vec<Value>> {
    let switches = super::all_switches().await?;
    let mut shown = Vec::new();
    for entry in entries() {
        if !rules::is_on(entry.bundle, None, &switches, &super::depends_on) {
            continue;
        }
        if let Some(gate) = inventory::iter::<NavGate>
            .into_iter()
            .find(|gate| gate.path == entry.path)
            && !(gate.visible)(user_id).await
        {
            continue;
        }
        shown.push(json!({ "href": entry.path, "label": entry.label, "icon": entry.icon }));
    }
    Ok(shown)
}
