//! The catalog read from GitLab (#337, CAT-02): the `catalog-info.yaml` at
//! the top of a project's default branch, through the requests and the
//! transport of the bundle `gitlab-sync` (on which this bundle depends).
//!
//! One request per project and run: the top of the repository tree names
//! the file's blob id. Only a blob id the catalog has not read yet costs a
//! second request, for the blob itself. The size is checked before the
//! content is decoded, and the content goes through the YAML reader's
//! limits.
//!
//! Which projects are read (those of linked teams) and what becomes of the
//! entities (stored, orphaned) is the glue's part.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ulb_bundle_gitlab_sync::api::{self, Failure, Request, Transport};

use crate::entity::is_web_url;
use crate::yaml::{MAX_BYTES, YamlError};
use crate::{Entity, FILE_NAME, FileRead, read_file};

/// Prefix of the source of entities read from a GitLab project.
pub const SOURCE_PREFIX: &str = "gitlab:";

/// The source name of project `project`.
#[must_use]
pub fn source_of(project: u64) -> String {
    format!("{SOURCE_PREFIX}{project}")
}

/// The entries at the top of the default branch of `project` (a list).
#[must_use]
pub fn tree(project: u64) -> Request {
    Request::new(format!("/projects/{project}/repository/tree"))
}

/// The blob `sha` of `project`, its content as base64.
#[must_use]
pub fn blob(project: u64, sha: &str) -> Request {
    Request::new(format!("/projects/{project}/repository/blobs/{sha}"))
}

/// Whether `id` is a Git object id (SHA-1 or SHA-256, hex): the only text
/// from GitLab's answer that goes into the next request's path.
#[must_use]
pub fn is_object_id(id: &str) -> bool {
    matches!(id.len(), 40 | 64) && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[derive(Debug, Deserialize)]
struct TreeEntry {
    id: String,
    name: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Blob {
    size: u64,
    encoding: String,
    content: String,
}

/// What a project's file holds now.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum Outcome {
    /// The blob the catalog read last: nothing to do.
    Unchanged,
    /// A new blob, read: its entities and the documents it refused.
    Read { blob: String, read: FileRead },
    /// No `catalog-info.yaml` at the top of the default branch (or an
    /// empty repository).
    Missing,
    /// A new blob that cannot be read: too large, not text, no YAML, or
    /// not one document accepted.
    Broken { blob: String, problem: String },
}

/// Reads the file of `project`; `known` is the blob id read last.
///
/// # Errors
///
/// A [`Failure`] of GitLab (no answer, refused, another status), or an
/// answer of another shape: the catalog keeps what it has.
pub async fn read_project(transport: &impl Transport, project: u64, known: Option<&str>) -> Result<Outcome, Failure> {
    let Some(entry) = file_entry(transport, project).await? else {
        return Ok(Outcome::Missing);
    };
    if known == Some(entry.id.as_str()) {
        return Ok(Outcome::Unchanged);
    }
    let found: Blob = api::fetch(transport, &blob(project, &entry.id)).await?;
    Ok(decode(entry.id, &found))
}

/// The tree entry of the file at the top of the default branch; `None`
/// without one (or in an empty repository).
async fn file_entry(transport: &impl Transport, project: u64) -> Result<Option<TreeEntry>, Failure> {
    let entries: Vec<TreeEntry> = match api::fetch_all(transport, &tree(project)).await {
        Ok(entries) => entries,
        // GitLab's answer for a repository without a commit.
        Err(Failure::NotFound(_)) => return Ok(None),
        Err(failure) => return Err(failure),
    };
    let Some(entry) = entries
        .into_iter()
        .find(|entry| entry.kind == "blob" && entry.name == FILE_NAME)
    else {
        return Ok(None);
    };
    if !is_object_id(&entry.id) {
        return Err(Failure::Invalid(format!(
            "tree of project {project}: {:?} is no blob id",
            entry.id
        )));
    }
    Ok(Some(entry))
}

/// The text of the file at the top of the default branch now (#339: the
/// base of a change); `None` without one.
///
/// # Errors
///
/// A [`Failure`] of GitLab, or [`Failure::Invalid`] for a file that is too
/// large or no text.
pub async fn current_text(transport: &impl Transport, project: u64) -> Result<Option<String>, Failure> {
    let Some(entry) = file_entry(transport, project).await? else {
        return Ok(None);
    };
    let found: Blob = api::fetch(transport, &blob(project, &entry.id)).await?;
    text_of(&found).map(Some).map_err(Failure::Invalid)
}

fn decode(blob: String, found: &Blob) -> Outcome {
    match text_of(found).and_then(|text| read_file(&text).map_err(|error| error.to_string())) {
        Err(problem) => Outcome::Broken { blob, problem },
        Ok(read) => match (read.entities.is_empty(), read.problems.first()) {
            (true, Some((document, problem))) => Outcome::Broken {
                blob,
                problem: format!("no document accepted; document {document}: {problem}"),
            },
            _ => Outcome::Read { blob, read },
        },
    }
}

/// The blob's text: the size is checked before decoding and again after.
fn text_of(found: &Blob) -> Result<String, String> {
    let bytes = found.decode(MAX_BYTES)?;
    String::from_utf8(bytes).map_err(|_| "the file is not UTF-8 text".to_owned())
}

/// A blob as GitLab sends it (also the docs' pages and pictures, #340).
pub(crate) type RawBlob = Blob;

impl Blob {
    /// The content, the size checked before decoding and after.
    pub(crate) fn decode(&self, most: usize) -> Result<Vec<u8>, String> {
        let too_large = || YamlError::TooLarge.to_string();
        if usize::try_from(self.size).map_or(true, |size| size > most) {
            return Err(too_large());
        }
        if self.encoding != "base64" {
            return Err(format!("GitLab sent the file as {:?}, not base64", self.encoding));
        }
        let compact: String = self
            .content
            .chars()
            .filter(|character| !character.is_ascii_whitespace())
            .collect();
        let bytes = STANDARD
            .decode(compact)
            .map_err(|_| "GitLab sent no base64".to_owned())?;
        if bytes.len() > most {
            return Err(too_large());
        }
        Ok(bytes)
    }
}

/// Backstage's annotations of where an entity was read, for the file at
/// the top of the default branch of the project at `web_url`.
#[must_use]
pub fn locations(web_url: &str) -> Vec<(&'static str, String)> {
    let base = web_url.trim_end_matches('/');
    let file = format!("{base}/-/blob/HEAD/{FILE_NAME}");
    vec![
        ("backstage.io/managed-by-location", format!("url:{file}")),
        ("backstage.io/managed-by-origin-location", format!("url:{file}")),
        ("backstage.io/view-url", file),
        ("backstage.io/edit-url", format!("{base}/-/edit/HEAD/{FILE_NAME}")),
        ("backstage.io/source-location", format!("url:{base}/-/tree/HEAD/")),
    ]
}

/// The location annotations set on `entity` as Backstage sets them: the
/// two `managed-by` annotations always, the others unless the file names
/// its own. Nothing when `web_url` is no web URL.
pub fn annotate(entity: &mut Entity, web_url: &str) {
    if !is_web_url(web_url) {
        return;
    }
    let Some(metadata) = entity.document.get_mut("metadata").and_then(Value::as_object_mut) else {
        return;
    };
    let annotations = metadata
        .entry("annotations")
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(annotations) = annotations.as_object_mut() else {
        return;
    };
    for (key, value) in locations(web_url) {
        if key.starts_with("backstage.io/managed-by") || !annotations.contains_key(key) {
            annotations.insert(key.to_owned(), Value::String(value));
        }
    }
}

#[cfg(test)]
#[path = "gitlab_tests.rs"]
mod tests;
