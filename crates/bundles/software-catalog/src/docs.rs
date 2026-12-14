//! `TechDocs` of an entity (#340, CAT-01): the Markdown documentation kept in
//! the entity's GitLab repository, by Backstage's convention. The
//! annotation `backstage.io/techdocs-ref: dir:<path>` names the folder of
//! `mkdocs.yml`; its `docs_dir` (default `docs`) holds the pages, its `nav`
//! the navigation (without one: every page, by path).
//!
//! No `MkDocs` build: the Markdown is read into a tree of allow-listed
//! elements ([`Node`]); raw HTML is shown as text, never as markup, and
//! only web addresses, pages and images of the docs folder become links or
//! pictures. A path leaving the docs folder is refused. A prebuilt site
//! (`url:`) is linked out ([V] Peter's open decision, recommended option).

use std::collections::{BTreeMap, BTreeSet};

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag as MdTag, TagEnd};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ulb_bundle_gitlab_sync::api::{self, Failure, Request, Transport};

use crate::entity::is_web_url;
use crate::{Entity, yaml};

/// The annotation that names an entity's docs.
pub const ANNOTATION: &str = "backstage.io/techdocs-ref";

/// Longest Markdown page read.
pub const MAX_PAGE_BYTES: usize = 512 * 1024;

/// Most files of a docs folder taken.
pub const MAX_FILES: usize = 2000;

/// Deepest nesting of elements kept; deeper content is flattened to text.
pub const MAX_DEPTH: usize = 32;

/// Picture types served from the docs folder (no SVG: it can carry script).
pub const IMAGE_TYPES: [(&str, &str); 5] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
];

/// Where an entity's docs are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocsRef {
    /// The folder of `mkdocs.yml` in the repository, `""` for the top.
    Dir { path: String },
    /// A prebuilt site: linked out.
    Url { url: String },
}

/// The docs reference of `entity`; `None` without the annotation, a
/// message for an annotation the catalog cannot follow.
#[must_use]
pub fn docs_ref(entity: &Entity) -> Option<Result<DocsRef, String>> {
    let text = entity
        .document
        .get("metadata")?
        .get("annotations")?
        .get(ANNOTATION)?
        .as_str()?;
    Some(match text.split_once(':') {
        Some(("dir", path)) => normalise("", path.trim()).map(|path| DocsRef::Dir { path }),
        Some(("url", url)) if is_web_url(url.trim()) => Ok(DocsRef::Url {
            url: url.trim().to_owned(),
        }),
        _ => Err(format!(
            "{ANNOTATION}: `{text}` is neither dir:<folder> nor url:<web address>"
        )),
    })
}

/// `relative` resolved against the folder `base` (both inside the
/// repository or docs folder, `/`-separated, no leading `/`).
///
/// # Errors
///
/// A path that leaves the top (`..` too far), is absolute, or holds a
/// backslash or a control character.
pub fn normalise(base: &str, relative: &str) -> Result<String, String> {
    if relative.starts_with('/') || relative.contains('\\') || relative.chars().any(char::is_control) {
        return Err(format!("`{relative}` is no relative path"));
    }
    let mut parts: Vec<&str> = base
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(format!("`{relative}` leaves the folder"));
                }
            }
            part => parts.push(part),
        }
    }
    Ok(parts.join("/"))
}

/// The folder part of a file path (`a/b.md` is `a`).
fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// One entry of the navigation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NavItem {
    /// A page of the docs folder.
    Page { title: String, path: String },
    /// A web address.
    Link { title: String, url: String },
    /// A titled group.
    Section { title: String, items: Vec<NavItem> },
}

/// A docs site: its name, the docs folder in the repository, navigation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Site {
    pub name: String,
    /// The docs folder in the repository, `""` for the top.
    pub docs_dir: String,
    pub nav: Vec<NavItem>,
    /// What did not read, one sentence each.
    pub problems: Vec<String>,
}

/// The site of `mkdocs` (the text of `mkdocs.yml`, if any) in the folder
/// `dir`, with `pages` (the Markdown files of the docs folder, relative to
/// it). A broken `mkdocs.yml` gives the default site and a problem.
#[must_use]
pub fn site(dir: &str, mkdocs: Option<&str>, fallback_name: &str, pages: &BTreeSet<String>) -> Site {
    let mut problems = Vec::new();
    let config = match mkdocs.map(yaml::load) {
        None => Value::Null,
        Some(Ok(documents)) => documents.into_iter().next().unwrap_or(Value::Null),
        Some(Err(error)) => {
            problems.push(format!("mkdocs.yml: {error}"));
            Value::Null
        }
    };
    let name = config
        .get("site_name")
        .and_then(Value::as_str)
        .unwrap_or(fallback_name)
        .to_owned();
    let docs = config.get("docs_dir").and_then(Value::as_str).unwrap_or("docs");
    let docs_dir = normalise(dir, docs).unwrap_or_else(|problem| {
        problems.push(format!("docs_dir: {problem}"));
        normalise(dir, "docs").unwrap_or_default()
    });
    let nav = match config.get("nav") {
        Some(Value::Array(items)) => nav_of(items, pages, &mut problems),
        _ => pages
            .iter()
            .map(|path| NavItem::Page {
                title: title_of_path(path),
                path: path.clone(),
            })
            .collect(),
    };
    Site {
        name,
        docs_dir,
        nav,
        problems,
    }
}

/// The nesting is bounded by the YAML reader's depth limit (`yaml::load`).
fn nav_of(items: &[Value], pages: &BTreeSet<String>, problems: &mut Vec<String>) -> Vec<NavItem> {
    let mut nav = Vec::new();
    for item in items.iter().take(MAX_FILES) {
        let (title, target) = match item {
            Value::String(path) => (None, Value::String(path.clone())),
            Value::Object(map) if map.len() == 1 => {
                let (title, target) = map
                    .iter()
                    .next()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .unwrap_or_default();
                (Some(title), target)
            }
            _ => {
                problems.push("nav: an entry is neither a page nor `title: page`".to_owned());
                continue;
            }
        };
        match target {
            Value::Array(children) => nav.push(NavItem::Section {
                title: title.unwrap_or_default(),
                items: nav_of(&children, pages, problems),
            }),
            Value::String(url) if is_web_url(&url) => nav.push(NavItem::Link {
                title: title.unwrap_or_else(|| url.clone()),
                url,
            }),
            Value::String(path) => match normalise("", &path) {
                Ok(path) if pages.contains(&path) => nav.push(NavItem::Page {
                    title: title.unwrap_or_else(|| title_of_path(&path)),
                    path,
                }),
                Ok(path) => problems.push(format!("nav: `{path}` is not in the docs folder")),
                Err(problem) => problems.push(format!("nav: {problem}")),
            },
            _ => problems.push("nav: an entry is neither a page nor `title: page`".to_owned()),
        }
    }
    nav
}

/// A page's title from its path: `getting-started.md` is `Getting started`.
#[must_use]
pub fn title_of_path(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.strip_suffix(".md").unwrap_or(file);
    let stem = if stem == "index" {
        folder_of(path)
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .unwrap_or("Start")
    } else {
        stem
    };
    let words = stem.replace(['-', '_'], " ");
    let mut chars = words.trim().chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// An element the docs pages may hold: nothing else is ever produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tag {
    P,
    H1,
    H2,
    H3,
    H4,
    H5,
    H6,
    Blockquote,
    Pre,
    Code,
    Ul,
    Ol,
    Li,
    Table,
    Thead,
    Tbody,
    Tr,
    Th,
    Td,
    Em,
    Strong,
    Del,
    A,
    Img,
    Hr,
    Br,
}

impl Tag {
    /// Every element, for the allow-list test.
    pub const ALL: [Self; 26] = [
        Self::P,
        Self::H1,
        Self::H2,
        Self::H3,
        Self::H4,
        Self::H5,
        Self::H6,
        Self::Blockquote,
        Self::Pre,
        Self::Code,
        Self::Ul,
        Self::Ol,
        Self::Li,
        Self::Table,
        Self::Thead,
        Self::Tbody,
        Self::Tr,
        Self::Th,
        Self::Td,
        Self::Em,
        Self::Strong,
        Self::Del,
        Self::A,
        Self::Img,
        Self::Hr,
        Self::Br,
    ];
}

/// Where a link goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    /// A page of the docs folder, maybe a heading on it.
    Page { path: String, anchor: Option<String> },
    /// A heading on this page.
    Anchor { id: String },
    /// An absolute `http`/`https` address.
    Web { url: String },
}

/// A piece of a page: text or an allow-listed element.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Node {
    Text(String),
    Element(Element),
}

/// An element with the few attributes the pages use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Element {
    pub tag: Tag,
    /// A heading's id, for anchors.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    /// A picture of the docs folder (path relative to it) and its text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
    pub children: Vec<Node>,
}

impl Element {
    const fn new(tag: Tag) -> Self {
        Self {
            tag,
            id: None,
            target: None,
            image: None,
            alt: None,
            children: Vec::new(),
        }
    }
}

/// A rendered page: its title (the first heading, else from the path).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Page {
    pub path: String,
    pub title: String,
    pub nodes: Vec<Node>,
}

/// Whether `path` is a picture the docs may show.
#[must_use]
pub fn image_type(path: &str) -> Option<&'static str> {
    let extension = path.rsplit_once('.')?.1.to_ascii_lowercase();
    IMAGE_TYPES
        .iter()
        .find(|(known, _)| *known == extension)
        .map(|(_, mime)| *mime)
}

/// Whether `path` is a Markdown page (`.md`, any case).
#[must_use]
pub fn is_page(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("md"))
}

/// The anchor id of a heading text, as `MkDocs` makes it.
#[must_use]
pub fn slug(text: &str) -> String {
    let mut slug = String::new();
    for character in text.trim().to_lowercase().chars() {
        if character.is_alphanumeric() || character == '_' {
            slug.push(character);
        } else if (character.is_whitespace() || character == '-') && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

/// Where a link of the page `page` goes, if anywhere the docs allow.
#[must_use]
pub fn target_of(destination: &str, page: &str, files: &BTreeSet<String>) -> Option<Target> {
    let destination = destination.trim();
    if is_web_url(destination) {
        return Some(Target::Web {
            url: destination.to_owned(),
        });
    }
    if let Some(id) = destination.strip_prefix('#') {
        return Some(Target::Anchor { id: id.to_owned() });
    }
    let (path, anchor) = destination
        .split_once('#')
        .map_or((destination, None), |(path, anchor)| (path, Some(anchor.to_owned())));
    if path.contains(':') || path.is_empty() {
        return None;
    }
    let resolved = normalise(folder_of(page), path).ok()?;
    let candidates = [
        resolved.clone(),
        format!("{resolved}.md"),
        format!(
            "{}index.md",
            if resolved.is_empty() {
                String::new()
            } else {
                format!("{resolved}/")
            }
        ),
    ];
    candidates
        .into_iter()
        .find(|candidate| is_page(candidate) && files.contains(candidate))
        .map(|path| Target::Page { path, anchor })
}

/// The picture a page's image names, if it is one of the docs folder.
#[must_use]
pub fn image_of(source: &str, page: &str, files: &BTreeSet<String>) -> Option<String> {
    let source = source.trim();
    if source.contains(':') || source.starts_with('/') {
        return None;
    }
    let path = source.split(['#', '?']).next().unwrap_or(source);
    let resolved = normalise(folder_of(page), path).ok()?;
    (image_type(&resolved).is_some() && files.contains(&resolved)).then_some(resolved)
}

struct Builder<'f> {
    page: &'f str,
    files: &'f BTreeSet<String>,
    stack: Vec<Element>,
    out: Vec<Node>,
    /// Ends to skip: elements not kept (deeper than [`MAX_DEPTH`]).
    skipped: Vec<bool>,
    title: Option<String>,
}

impl Builder<'_> {
    fn push(&mut self, node: Node) {
        let text = |node: &Node| match node {
            Node::Text(text) => Some(text.clone()),
            Node::Element(_) => None,
        };
        if let Some(open) = self.stack.last_mut() {
            if open.tag == Tag::Img {
                // An image's content is its text, never markup.
                if let Some(text) = text(&node) {
                    open.alt.get_or_insert_with(String::new).push_str(&text);
                }
                return;
            }
            if let (Some(Node::Text(last)), Node::Text(more)) = (open.children.last_mut(), &node) {
                last.push_str(more);
                return;
            }
            open.children.push(node);
        } else {
            self.out.push(node);
        }
    }

    fn open(&mut self, element: Option<Element>) {
        match element {
            Some(element) if self.stack.len() < MAX_DEPTH => {
                self.stack.push(element);
                self.skipped.push(false);
            }
            _ => self.skipped.push(true),
        }
    }

    fn close(&mut self) {
        if self.skipped.pop() != Some(false) {
            return;
        }
        let Some(mut element) = self.stack.pop() else { return };
        if matches!(element.tag, Tag::H1 | Tag::H2 | Tag::H3 | Tag::H4 | Tag::H5 | Tag::H6) {
            let text = plain(&element.children);
            if self.title.is_none() && element.tag == Tag::H1 {
                self.title = Some(text.clone());
            }
            element.id = Some(slug(&text));
        }
        self.push(Node::Element(element));
    }

    fn start(&mut self, tag: MdTag<'_>) {
        let element = match tag {
            MdTag::Paragraph => Some(Element::new(Tag::P)),
            MdTag::Heading { level, .. } => Some(Element::new(match level {
                HeadingLevel::H1 => Tag::H1,
                HeadingLevel::H2 => Tag::H2,
                HeadingLevel::H3 => Tag::H3,
                HeadingLevel::H4 => Tag::H4,
                HeadingLevel::H5 => Tag::H5,
                HeadingLevel::H6 => Tag::H6,
            })),
            MdTag::BlockQuote(_) => Some(Element::new(Tag::Blockquote)),
            MdTag::CodeBlock(_) => Some(Element::new(Tag::Pre)),
            MdTag::List(Some(_)) => Some(Element::new(Tag::Ol)),
            MdTag::List(None) => Some(Element::new(Tag::Ul)),
            MdTag::Item => Some(Element::new(Tag::Li)),
            MdTag::Table(_) => Some(Element::new(Tag::Table)),
            MdTag::TableHead => {
                // The head's cells come without a row of their own.
                self.open(Some(Element::new(Tag::Thead)));
                Some(Element::new(Tag::Tr))
            }
            MdTag::TableRow => Some(Element::new(Tag::Tr)),
            MdTag::TableCell => Some(Element::new(if self.stack.iter().any(|open| open.tag == Tag::Thead) {
                Tag::Th
            } else {
                Tag::Td
            })),
            MdTag::Emphasis => Some(Element::new(Tag::Em)),
            MdTag::Strong => Some(Element::new(Tag::Strong)),
            MdTag::Strikethrough => Some(Element::new(Tag::Del)),
            MdTag::Link { dest_url, .. } => {
                let mut link = Element::new(Tag::A);
                link.target = target_of(&dest_url, self.page, self.files);
                Some(link)
            }
            MdTag::Image { dest_url, .. } => {
                let mut image = Element::new(Tag::Img);
                image.image = image_of(&dest_url, self.page, self.files);
                Some(image)
            }
            // Anything else keeps its content as the parent's.
            _ => None,
        };
        self.open(element);
    }

    fn end(&mut self, end: TagEnd) {
        if end == TagEnd::TableHead {
            // Its row, itself; rows after the head are the body.
            self.close();
            self.close();
            self.open(Some(Element::new(Tag::Tbody)));
            return;
        }
        if end == TagEnd::Table && self.stack.last().is_some_and(|open| open.tag == Tag::Tbody) {
            self.close();
        }
        self.close();
    }

    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(end) => self.end(end),
            Event::Text(text) => self.push(Node::Text(text.into_string())),
            Event::Code(code) => {
                let mut element = Element::new(Tag::Code);
                element.children.push(Node::Text(code.into_string()));
                self.push(Node::Element(element));
            }
            // Raw HTML is shown as written, never as markup; comments vanish.
            Event::Html(html) | Event::InlineHtml(html) => {
                if !html.trim_start().starts_with("<!--") {
                    self.push(Node::Text(html.into_string()));
                }
            }
            Event::SoftBreak => self.push(Node::Text(" ".to_owned())),
            Event::HardBreak => self.push(Node::Element(Element::new(Tag::Br))),
            Event::Rule => self.push(Node::Element(Element::new(Tag::Hr))),
            Event::FootnoteReference(text) | Event::InlineMath(text) | Event::DisplayMath(text) => {
                self.push(Node::Text(text.into_string()));
            }
            Event::TaskListMarker(done) => self.push(Node::Text(if done { "[x] " } else { "[ ] " }.to_owned())),
        }
    }
}

/// The text of `nodes`, markup left out.
#[must_use]
pub fn plain(nodes: &[Node]) -> String {
    nodes
        .iter()
        .map(|node| match node {
            Node::Text(text) => text.clone(),
            Node::Element(element) => element.alt.clone().unwrap_or_else(|| plain(&element.children)),
        })
        .collect()
}

/// The page `path` (relative to the docs folder) of `markdown`; links and
/// pictures resolved against `files` (the docs folder's files).
#[must_use]
pub fn render(path: &str, markdown: &str, files: &BTreeSet<String>) -> Page {
    let mut builder = Builder {
        page: path,
        files,
        stack: Vec::new(),
        out: Vec::new(),
        skipped: Vec::new(),
        title: None,
    };
    let text = if markdown.len() > MAX_PAGE_BYTES {
        let mut end = MAX_PAGE_BYTES;
        while !markdown.is_char_boundary(end) {
            end -= 1;
        }
        &markdown[..end]
    } else {
        markdown
    };
    for event in Parser::new_ext(text, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH) {
        builder.event(event);
    }
    while !builder.stack.is_empty() {
        builder.close();
    }
    Page {
        path: path.to_owned(),
        title: builder.title.unwrap_or_else(|| title_of_path(path)),
        nodes: builder.out,
    }
}

#[derive(Debug, Deserialize)]
struct TreeEntry {
    id: String,
    path: String,
    #[serde(rename = "type")]
    kind: String,
}

/// Every file below `dir` of the default branch (a list).
#[must_use]
pub fn tree_below(project: u64, dir: &str) -> Request {
    let mut query = vec![("recursive", "true".to_owned())];
    if !dir.is_empty() {
        query.push(("path", dir.to_owned()));
    }
    Request {
        query,
        ..Request::new(format!("/projects/{project}/repository/tree"))
    }
}

/// The files of a docs site as GitLab has them now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Files {
    /// Blob id of `mkdocs.yml` in the docs reference's folder.
    pub mkdocs: Option<String>,
    /// Pages and pictures by path below the repository's top, blob ids.
    pub blobs: BTreeMap<String, String>,
}

/// The files below `dir`: `mkdocs.yml` and the pages and pictures, at most
/// [`MAX_FILES`].
///
/// # Errors
///
/// A [`Failure`] of GitLab; an empty repository has no files.
pub async fn files(transport: &impl Transport, project: u64, dir: &str) -> Result<Files, Failure> {
    let entries: Vec<TreeEntry> = match api::fetch_all(transport, &tree_below(project, dir)).await {
        Ok(entries) => entries,
        Err(Failure::NotFound(_)) => Vec::new(),
        Err(failure) => return Err(failure),
    };
    let mkdocs_path = normalise(dir, "mkdocs.yml").unwrap_or_default();
    let mut files = Files {
        mkdocs: None,
        blobs: BTreeMap::new(),
    };
    for entry in entries {
        if entry.kind != "blob" || !crate::gitlab::is_object_id(&entry.id) {
            continue;
        }
        if entry.path == mkdocs_path {
            files.mkdocs = Some(entry.id);
        } else if (is_page(&entry.path) || image_type(&entry.path).is_some()) && files.blobs.len() < MAX_FILES {
            files.blobs.insert(entry.path, entry.id);
        }
    }
    Ok(files)
}

impl Files {
    /// The files of the docs folder `docs_dir`, by path relative to it.
    #[must_use]
    pub fn in_docs(&self, docs_dir: &str) -> BTreeMap<String, String> {
        let prefix = if docs_dir.is_empty() {
            String::new()
        } else {
            format!("{docs_dir}/")
        };
        self.blobs
            .iter()
            .filter_map(|(path, blob)| path.strip_prefix(&prefix).map(|rest| (rest.to_owned(), blob.clone())))
            .collect()
    }
}

/// The text of blob `blob` of `project`, at most [`MAX_PAGE_BYTES`].
///
/// # Errors
///
/// A [`Failure`] of GitLab, or [`Failure::Invalid`] for a blob that is too
/// large or no text.
pub async fn text(transport: &impl Transport, project: u64, blob: &str) -> Result<String, Failure> {
    let bytes = bytes(transport, project, blob, MAX_PAGE_BYTES).await?;
    String::from_utf8(bytes).map_err(|_| Failure::Invalid(format!("blob {blob} is no UTF-8 text")))
}

/// The bytes of blob `blob` of `project`, at most `most`.
///
/// # Errors
///
/// A [`Failure`] of GitLab, or [`Failure::Invalid`] for a blob over `most`.
pub async fn bytes(transport: &impl Transport, project: u64, blob: &str, most: usize) -> Result<Vec<u8>, Failure> {
    if !crate::gitlab::is_object_id(blob) {
        return Err(Failure::Invalid(format!("`{blob}` is no blob id")));
    }
    let found: crate::gitlab::RawBlob = api::fetch(transport, &crate::gitlab::blob(project, blob)).await?;
    found.decode(most).map_err(Failure::Invalid)
}

/// `bytes` as base64, as the cache keeps a blob.
#[must_use]
pub fn encode(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The bytes of a cached blob.
///
/// # Errors
///
/// A message for text that is no base64.
pub fn decode(text: &str) -> Result<Vec<u8>, String> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .map_err(|_| "the cached blob is no base64".to_owned())
}

#[cfg(test)]
#[path = "docs_tests.rs"]
mod tests;
