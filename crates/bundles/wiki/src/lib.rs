//! Bundle `wiki` (#34, first slice #35; CHT-08, GRD-04): the wiki of a team
//! space, stored in the GitLab group wiki of the team the space belongs to
//! (`okf/architecture/wiki.md`). GitLab is the store; the platform keeps a
//! copy of every page to show and edit, writes through the outbox and pulls
//! GitLab's changes. This crate decides; the application's glue
//! (`app::bundles::wiki`) stores the copy, checks the rights and sends the
//! requests built here through the transport of `gitlab-sync`.
//!
//! Requests follow GitLab's group wiki API (REST v4, `/groups/:id/wikis`,
//! Premium and Ultimate; GRD-03 gives Ultimate).

use serde::{Deserialize, Serialize};
use serde_json::json;
use ulb_bundle_gitlab_sync::api::{Failure, Method, Request, Transport, fetch};

/// The bundle's key, as registered and switched.
pub const KEY: &str = "wiki";

/// Longest title in characters, as GitLab stores it.
pub const MAX_TITLE: usize = 255;

/// Longest content in bytes. Laravel reads JSON bodies up to 2 MB; a page
/// of half a mebibyte of Markdown is a long book chapter.
pub const MAX_CONTENT: usize = 512 * 1024;

/// The format the platform writes; GitLab keeps another format of a page
/// made there, and the platform shows its text as it is.
pub const FORMAT: &str = "markdown";

/// Why a title or content is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Empty after trimming, or longer than [`MAX_TITLE`].
    TitleLength,
    /// A control character in the title.
    TitleControl,
    /// A path segment of the title is empty, `.` or `..`.
    TitleSegment,
    /// The content is longer than [`MAX_CONTENT`].
    ContentLength,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TitleLength => write!(f, "the title needs 1 to {MAX_TITLE} characters"),
            Self::TitleControl => write!(f, "the title must not hold control characters"),
            Self::TitleSegment => write!(f, "the title must not hold empty, `.` or `..` parts between `/`"),
            Self::ContentLength => write!(f, "the content may hold at most {MAX_CONTENT} bytes"),
        }
    }
}

/// A title as the platform accepts it: trimmed, 1 to [`MAX_TITLE`]
/// characters, no control characters. A `/` makes GitLab file the page in
/// a directory, so every part between `/` must be a name: not empty, not
/// `.` or `..` (GitLab's slug is a path).
///
/// # Errors
///
/// The rule it breaks.
pub fn check_title(title: &str) -> Result<String, Refusal> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE {
        return Err(Refusal::TitleLength);
    }
    if title.chars().any(char::is_control) {
        return Err(Refusal::TitleControl);
    }
    if title
        .split('/')
        .map(str::trim)
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(Refusal::TitleSegment);
    }
    Ok(title.to_owned())
}

/// Content as the platform accepts it: at most [`MAX_CONTENT`] bytes.
///
/// # Errors
///
/// [`Refusal::ContentLength`].
pub const fn check_content(content: &str) -> Result<(), Refusal> {
    if content.len() > MAX_CONTENT {
        Err(Refusal::ContentLength)
    } else {
        Ok(())
    }
}

/// The slug GitLab gives a page of `title`: spaces become `-`. Used only to
/// find a page the platform asked GitLab to create; the slug GitLab answers
/// is the one stored.
#[must_use]
pub fn slug_of(title: &str) -> String {
    title.trim().replace(' ', "-")
}

/// A slug as one URL path segment: GitLab takes `a%2Fb` for `a/b`. Every
/// byte but the unreserved ones is percent-encoded, so no slug reaches
/// another path or a query.
#[must_use]
pub fn encode_slug(slug: &str) -> String {
    ulb_bundle_gitlab_sync::api::encode_value(slug)
}

/// A page of a group wiki as GitLab answers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    /// The page's path in the wiki, unique there.
    pub slug: String,
    /// The title.
    pub title: String,
    /// The text; GitLab leaves it out of a list without `with_content`.
    #[serde(default)]
    pub content: String,
    /// `markdown`, `rdoc`, `asciidoc` or `org`.
    #[serde(default = "markdown")]
    pub format: String,
}

fn markdown() -> String {
    FORMAT.to_owned()
}

/// What the platform keeps of a page: what both sides can change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    /// The title.
    pub title: String,
    /// The text.
    pub content: String,
}

impl Page {
    /// Title and content.
    #[must_use]
    pub fn text(&self) -> Text {
        Text {
            title: self.title.clone(),
            content: self.content.clone(),
        }
    }
}

/// `GET /groups/:id/wikis?with_content=1`: every page of the group's wiki
/// with its text. GitLab answers the whole wiki at once.
#[must_use]
pub fn list(group: u64) -> Request {
    Request {
        query: vec![("with_content", "1".to_owned())],
        ..Request::new(format!("/groups/{group}/wikis"))
    }
}

/// `GET /groups/:id/wikis/:slug`: one page.
#[must_use]
pub fn show(group: u64, slug: &str) -> Request {
    Request::new(format!("/groups/{group}/wikis/{}", encode_slug(slug)))
}

/// `POST /groups/:id/wikis`: a new page.
#[must_use]
pub fn create(group: u64, text: &Text) -> Request {
    Request::write(
        Method::Post,
        format!("/groups/{group}/wikis"),
        json!({ "title": text.title, "content": text.content, "format": FORMAT }),
    )
}

/// `PUT /groups/:id/wikis/:slug`: new title and content of a page, kept in
/// its `format`. A new title moves the page to a new slug; GitLab answers it.
#[must_use]
pub fn update(group: u64, slug: &str, text: &Text, format: &str) -> Request {
    Request::write(
        Method::Put,
        format!("/groups/{group}/wikis/{}", encode_slug(slug)),
        json!({ "title": text.title, "content": text.content, "format": format }),
    )
}

/// Every page of the wiki of `group`.
///
/// # Errors
///
/// When GitLab cannot be asked or refuses (a group without a wiki, or an
/// edition without group wikis, answers `404`).
pub async fn pages(transport: &impl Transport, group: u64) -> Result<Vec<Page>, Failure> {
    fetch(transport, &list(group)).await
}

/// What a delivery of a new page found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Created {
    /// GitLab's page: new, or the one an earlier delivery made.
    Page(Page),
    /// A page of that slug with another text exists in GitLab: made there
    /// or by another space's request. The platform does not overwrite it.
    Taken(Page),
}

/// Creates the page `text` in the wiki of `group`, unless an earlier
/// delivery already did: a page of the same slug with the same text is
/// that delivery's (the outbox delivers at least once).
///
/// # Errors
///
/// When GitLab cannot be asked or refuses.
pub async fn ensure_created(transport: &impl Transport, group: u64, text: &Text) -> Result<Created, Failure> {
    match fetch::<Page>(transport, &show(group, &slug_of(&text.title))).await {
        Ok(page) if page.text() == *text => Ok(Created::Page(page)),
        Ok(page) => Ok(Created::Taken(page)),
        Err(Failure::NotFound(_)) => fetch(transport, &create(group, text)).await.map(Created::Page),
        Err(failure) => Err(failure),
    }
}

/// Sends the new `text` of page `slug` of the wiki of `group`; GitLab's
/// page afterwards.
///
/// # Errors
///
/// When GitLab cannot be asked or refuses (`404`: the page is gone there).
pub async fn apply(
    transport: &impl Transport,
    group: u64,
    slug: &str,
    text: &Text,
    format: &str,
) -> Result<Page, Failure> {
    fetch(transport, &update(group, slug, text, format)).await
}

/// What the pull does with one page of GitLab, given the copy the platform
/// keeps of the same slug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pulled {
    /// No copy: a page made in GitLab.
    New,
    /// The copy differs and has no change of its own waiting: GitLab's text
    /// replaces it.
    Changed,
    /// The copy has a change waiting for GitLab: the outbox sends it, the
    /// pull leaves it alone (the later write wins, in GitLab).
    Waiting,
    /// Same text.
    Same,
}

/// What the pull does with `page`, given the stored copy (`stored`) and
/// whether a change of the platform waits for GitLab (`pending`).
#[must_use]
pub fn compare(stored: Option<&Text>, pending: bool, page: &Page) -> Pulled {
    match stored {
        None => Pulled::New,
        Some(_) if pending => Pulled::Waiting,
        Some(text) if *text == page.text() => Pulled::Same,
        Some(_) => Pulled::Changed,
    }
}

/// The stored slugs that GitLab no longer lists: pages deleted or moved
/// there. Slugs of pages with a change waiting are kept: the platform asked
/// GitLab for them and the outbox has not answered yet.
#[must_use]
pub fn gone<'a>(stored: &'a [(String, bool)], pages: &[Page]) -> Vec<&'a str> {
    stored
        .iter()
        .filter(|(slug, pending)| !pending && !pages.iter().any(|page| page.slug == *slug))
        .map(|(slug, _)| slug.as_str())
        .collect()
}

/// Whether a write that failed this way may succeed later: the rule of the
/// work items (GitLab away, busy, or the token being renewed).
#[must_use]
pub const fn worth_retrying(failure: &Failure) -> bool {
    ulb_bundle_gitlab_sync::items::worth_retrying(failure)
}

/// Most work items one page links, and most pages one work item is linked
/// to: a page names the work it documents, not a team's whole backlog.
pub const MAX_LINKS: u64 = 50;

/// Most files a page lists of its own, newest first, like a work item.
pub const MAX_FILES: u64 = 100;

/// Why a wiki page and a work item cannot be linked (#36, CHT-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRefusal {
    /// The work item belongs to another team than the page's space: its
    /// files and the page's would be shown to people of the other team.
    OtherTeam,
    /// The bundle `work-items` is switched off in the page's space.
    WorkItemsOff,
    /// The page links [`MAX_LINKS`] work items, or the work item is linked
    /// to [`MAX_LINKS`] pages, already.
    TooMany,
}

impl LinkRefusal {
    /// The HTTP status, the same on REST and MCP: `422` for a link that
    /// can never be made, `409` for one that the space's state refuses now.
    #[must_use]
    pub const fn status(self) -> u16 {
        match self {
            Self::OtherTeam => 422,
            Self::WorkItemsOff | Self::TooMany => 409,
        }
    }
}

impl std::fmt::Display for LinkRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OtherTeam => f.write_str("Das Arbeitspaket gehört nicht zum Team dieses Raums."),
            Self::WorkItemsOff => f.write_str("Arbeitspakete sind in diesem Raum ausgeschaltet."),
            Self::TooMany => write!(
                f,
                "Eine Seite verknüpft höchstens {MAX_LINKS} Arbeitspakete, ein Arbeitspaket höchstens {MAX_LINKS} Seiten."
            ),
        }
    }
}

/// Whether the page of the space of team `space_team` may be linked to a
/// work item of team `item_team`, while `work_items_on` says whether the
/// bundle `work-items` is on in the space. Only within one team: a link
/// shows each side's files on the other one level deep, so both sides must
/// be seen by the same people.
///
/// # Errors
///
/// The first [`LinkRefusal`] that applies.
pub const fn check_link(space_team: u64, item_team: u64, work_items_on: bool) -> Result<(), LinkRefusal> {
    if !work_items_on {
        return Err(LinkRefusal::WorkItemsOff);
    }
    if space_team != item_team {
        return Err(LinkRefusal::OtherTeam);
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
