//! Counts that a bundle tells about a space and notes it adds to the space
//! page, without the reader depending on that bundle (SLC-09.6 to
//! SLC-09.8). The service catalog reads how far a draft's project is (the
//! board's done work items), its user stories (requirements) and its
//! prototype (Penpot designs); the space page shows the draft whose
//! project the space is. A bundle that is off for the space tells
//! nothing.

use serde_json::Value;
use ulb_core::registry as rules;

/// Done and all of something, such as work items in a done column.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize)]
pub struct Tally {
    pub done: u64,
    pub total: u64,
}

/// What a tally or a note loads.
pub type TallyFuture = std::pin::Pin<Box<dyn std::future::Future<Output = laravel::Result<Tally>> + Send>>;
pub type NoteFuture = std::pin::Pin<Box<dyn std::future::Future<Output = laravel::Result<Option<Value>>> + Send>>;

/// A count a bundle keeps for a space, such as its done work items.
#[derive(Debug)]
pub struct SpaceTally {
    /// The bundle that counts.
    pub bundle: &'static str,
    /// What it counts: `progress`, `user_stories` or `prototype`.
    pub key: &'static str,
    /// The count for the space with this id.
    pub tally: fn(u64) -> TallyFuture,
}

inventory::collect!(SpaceTally);

/// A note a bundle adds to the page of a space for a viewer.
#[derive(Debug)]
pub struct SpaceNote {
    /// The bundle that adds it.
    pub bundle: &'static str,
    /// The key the page knows it by.
    pub key: &'static str,
    /// Its content for `(user_id, space_id)`; `None` shows nothing.
    pub load: fn(u64, u64) -> NoteFuture,
}

inventory::collect!(SpaceNote);

async fn on(bundle: &str, space_id: u64) -> laravel::Result<bool> {
    let switches = super::all_switches().await?;
    Ok(rules::is_on(bundle, Some(space_id), &switches, &super::depends_on))
}

/// The tally `key` of `space_id`; `None` while no bundle that keeps it is
/// on for the space.
///
/// # Errors
///
/// A database error.
pub async fn tally(key: &str, space_id: u64) -> laravel::Result<Option<Tally>> {
    for entry in inventory::iter::<SpaceTally> {
        if entry.key == key && on(entry.bundle, space_id).await? {
            return Ok(Some((entry.tally)(space_id).await?));
        }
    }
    Ok(None)
}

/// The notes of the bundles that are on for `space_id`, by key, for
/// `user_id`.
///
/// # Errors
///
/// A database error.
pub async fn notes(user_id: u64, space_id: u64) -> laravel::Result<serde_json::Map<String, Value>> {
    let mut out = serde_json::Map::new();
    for note in inventory::iter::<SpaceNote> {
        if on(note.bundle, space_id).await?
            && let Some(content) = (note.load)(user_id, space_id).await?
        {
            out.insert(note.key.to_owned(), content);
        }
    }
    Ok(out)
}
