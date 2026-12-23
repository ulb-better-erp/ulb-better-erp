//! The stored rows of the bundle `penpot-link` (#79). Models only: the
//! rules are in `ulb_bundle_penpot_link`, the information class in
//! `mod.rs`.

use laravel::model::model;
use laravel::time::Timestamp;

/// A link from a requirement to a Penpot design.
#[model(table = "penpot_links")]
pub struct PenpotLink {
    pub id: u64,
    pub requirement_id: u64,
    pub url: String,
    /// Penpot's file ID, lower case.
    pub file_id: String,
    pub title: String,
    /// An image of the requirement's space shown as the design's preview.
    pub preview_file_id: Option<u64>,
    pub created_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The prototype of a service draft's project (SLC-09.8): designs linked
/// to the requirements of the space that everyone who sees it reads.
async fn prototypes(space_id: u64) -> laravel::Result<crate::registry::tallies::Tally> {
    let space_id = space_id.cast_signed();
    let count: Option<i64> = laravel::db::query!(
        "SELECT count(*) FROM penpot_links p JOIN requirements r ON r.id = p.requirement_id
         WHERE r.space_id = {space_id}
           AND NOT EXISTS (SELECT 1 FROM v4_flags f WHERE f.artifact_prefix = 'REQ' AND f.artifact_number = r.id)
           AND NOT EXISTS (SELECT 1 FROM artifact_classes c
                           WHERE c.artifact_prefix = 'REQ' AND c.artifact_number = r.id AND c.class = 'V3')"
    )
    .scalar()
    .await?;
    let count = count.unwrap_or(0).cast_unsigned();
    Ok(crate::registry::tallies::Tally {
        done: count,
        total: count,
    })
}

inventory::submit! {
    crate::registry::tallies::SpaceTally {
        bundle: super::KEY,
        key: "prototype",
        tally: |space_id| Box::pin(prototypes(space_id)),
    }
}
