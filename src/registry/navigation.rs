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

/// Every registered entry, sorted by text.
#[must_use]
pub fn entries() -> Vec<&'static NavEntry> {
    let mut all: Vec<&'static NavEntry> = inventory::iter::<NavEntry>.into_iter().collect();
    all.sort_by_key(|entry| entry.label);
    all
}

/// The entries of the bundles that are on for the instance, for the
/// shared prop `navigation`.
///
/// # Errors
///
/// A database error while reading the switches.
pub async fn shown() -> laravel::Result<Vec<Value>> {
    let switches = super::all_switches().await?;
    Ok(entries()
        .into_iter()
        .filter(|entry| rules::is_on(entry.bundle, None, &switches, &super::depends_on))
        .map(|entry| json!({ "href": entry.path, "label": entry.label, "icon": entry.icon }))
        .collect())
}
