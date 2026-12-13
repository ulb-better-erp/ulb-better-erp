//! The stored copy of the wiki pages (#35). Model only: the rules are in
//! `ulb_bundle_wiki`, the information class in `mod.rs`.

use laravel::model::model;
use laravel::time::Timestamp;

/// One page of the wiki of space `space_id`, a copy of the page `slug` of
/// the GitLab group wiki of group `group_id`. The slug is empty while the
/// outbox has not created the page in GitLab (`sync_state` `pending`).
/// `version` counts the changes of the copy.
#[model(table = "wiki_pages")]
pub struct WikiPage {
    pub id: u64,
    pub space_id: u64,
    pub group_id: u64,
    pub slug: Option<String>,
    pub title: String,
    pub content: String,
    pub format: String,
    pub version: u64,
    pub sync_state: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
