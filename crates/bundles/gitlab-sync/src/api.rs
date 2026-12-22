//! The requests the platform sends to GitLab's REST API v4, and how their
//! answers are read. Reads (`GET`) for the structure and the instance
//! (#18); writes (`POST`, `PUT`) of work items (#19) are sent only by the
//! outbox's handlers. The [`Transport`] sends a request; the application's
//! transport speaks HTTP with the token, the tests replay recorded answers.

use std::future::Future;

use serde::de::DeserializeOwned;
use serde_json::Value;

/// Items per page, GitLab's maximum.
pub const PER_PAGE: u32 = 100;

/// Pages read at most for one list: 10,000 items, far more groups or
/// projects than one department has. A longer list is refused rather than
/// read for minutes.
pub const MAX_PAGES: u32 = 100;

/// HTTP method of a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Reads.
    Get,
    /// Creates.
    Post,
    /// Changes.
    Put,
}

impl Method {
    /// Upper-case name, as HTTP writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
        }
    }
}

/// One request below `/api/v4`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The method.
    pub method: Method,
    /// Path below `/api/v4`, such as `/metadata`.
    pub path: String,
    /// Query parameters, in this order.
    pub query: Vec<(&'static str, String)>,
    /// JSON body of a write.
    pub body: Option<Value>,
}

impl Request {
    /// A `GET` without query parameters.
    #[must_use]
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            method: Method::Get,
            path: path.into(),
            query: Vec::new(),
            body: None,
        }
    }

    /// A write with a JSON body.
    #[must_use]
    pub fn write(method: Method, path: impl Into<String>, body: Value) -> Self {
        Self {
            method,
            path: path.into(),
            query: Vec::new(),
            body: Some(body),
        }
    }

    /// Method and target, such as `GET /api/v4/metadata`: how recorded
    /// answers are found.
    #[must_use]
    pub fn key(&self) -> String {
        format!("{} {}", self.method.as_str(), self.target())
    }

    /// Path and query below the instance's base URL, such as
    /// `/api/v4/groups/7/projects?per_page=100&page=1`. Query values are
    /// percent-encoded ([`encode_value`]).
    #[must_use]
    pub fn target(&self) -> String {
        let query: Vec<String> = self
            .query
            .iter()
            .map(|(name, value)| format!("{name}={}", encode_value(value)))
            .collect();
        if query.is_empty() {
            format!("/api/v4{}", self.path)
        } else {
            format!("/api/v4{}?{}", self.path, query.join("&"))
        }
    }

    /// The full URL below the instance's base URL.
    #[must_use]
    pub fn url(&self, base: &str) -> String {
        format!("{base}{}", self.target())
    }

    /// The same request for page `page` of a list.
    #[must_use]
    pub fn page(&self, page: u32) -> Self {
        let mut query = self.query.clone();
        query.push(("per_page", PER_PAGE.to_string()));
        query.push(("page", page.to_string()));
        Self { query, ..self.clone() }
    }
}

/// The instance's metadata: version and edition (GRD-03 needs Ultimate,
/// an enterprise edition).
#[must_use]
pub fn metadata() -> Request {
    Request::new("/metadata")
}

/// The group with the full path `path`.
#[must_use]
pub fn group(path: &str) -> Request {
    Request::new(format!("/groups/{}", encode_path(path)))
}

/// Every group below the group `id`, at any depth (a list).
#[must_use]
pub fn descendant_groups(id: u64) -> Request {
    Request::new(format!("/groups/{id}/descendant_groups"))
}

/// Every project that is not archived in the group `id` and its subgroups
/// (a list).
#[must_use]
pub fn projects(id: u64) -> Request {
    Request {
        query: vec![
            ("include_subgroups", "true".to_owned()),
            ("archived", "false".to_owned()),
        ],
        ..Request::new(format!("/groups/{id}/projects"))
    }
}

/// A name as one URL path segment: GitLab takes `ulb%2Fit` for `ulb/it`.
/// Every byte but the unreserved ones of RFC 3986 is percent-encoded
/// (#1003), so a `?`, `#` or `%` of a file or branch name cannot move a
/// request to another resource, query or ref.
#[must_use]
pub fn encode_path(path: &str) -> String {
    encode_value(path)
}

/// Whether `path` (a [`Request`]'s path) names exactly the resource it
/// spells (#1003): only `/`, unreserved bytes and `%XX` escapes, starting
/// with `/`, and no segment that is empty or a dot segment, also not an
/// escaped one such as `%2e%2E`, which URL parsers resolve like `..`.
#[must_use]
pub fn path_is_plain(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    rest.split('/').all(|segment| {
        let dots = segment.to_ascii_lowercase().replace("%2e", ".");
        !segment.is_empty() && dots != "." && dots != ".." && is_escaped(segment)
    })
}

/// Whether `segment` has only unreserved bytes and complete `%XX` escapes.
fn is_escaped(segment: &str) -> bool {
    let bytes = segment.as_bytes();
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte == b'%' {
            let hex = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_hexdigit);
            if !(hex(index + 1) && hex(index + 2)) {
                return false;
            }
            index += 3;
        } else if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            index += 1;
        } else {
            return false;
        }
    }
    true
}

/// A query value with every byte but the unreserved ones of RFC 3986
/// percent-encoded, such as a time stamp's `:` and `+`.
#[must_use]
pub fn encode_value(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// GitLab's answer to one request.
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    /// HTTP status.
    pub status: u16,
    /// The header `x-next-page`, when it names a page.
    pub next_page: Option<u32>,
    /// The JSON body; `Null` when it was empty or no JSON.
    pub body: Value,
}

impl Response {
    /// Reads the header `x-next-page`: empty on the last page.
    #[must_use]
    pub fn next_page_of(header: Option<&str>) -> Option<u32> {
        header.and_then(|value| value.trim().parse().ok())
    }
}

/// Why a request did not give what was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// No answer: connection refused, timeout, TLS, a redirect.
    Unreachable(String),
    /// `401` or `403`: the token is wrong, expired or lacks a scope.
    Refused(u16),
    /// `404` for the named path: the group does not exist or the token
    /// does not see it.
    NotFound(String),
    /// Any other status that is no success.
    Status(u16),
    /// A success whose body does not have the expected shape.
    Invalid(String),
    /// A list longer than [`MAX_PAGES`] pages.
    TooLong(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(problem) => write!(f, "GitLab cannot be reached: {problem}"),
            Self::Refused(status) => write!(f, "GitLab refused the token ({status})"),
            Self::NotFound(path) => write!(f, "GitLab knows no {path}, or the token does not see it"),
            Self::Status(status) => write!(f, "GitLab answered {status}"),
            Self::Invalid(problem) => write!(f, "GitLab answered unexpectedly: {problem}"),
            Self::TooLong(path) => write!(f, "{path} has more than {MAX_PAGES} pages"),
        }
    }
}

/// Sends one request to GitLab.
pub trait Transport: Sync {
    /// Sends `request`; `Err` only when no answer came.
    fn send(&self, request: &Request) -> impl Future<Output = Result<Response, String>> + Send;
}

/// The body of a successful answer.
///
/// # Errors
///
/// The [`Failure`] its status means.
pub fn success(request: &Request, response: Response) -> Result<Value, Failure> {
    match response.status {
        200..=299 => Ok(response.body),
        401 | 403 => Err(Failure::Refused(response.status)),
        404 => Err(Failure::NotFound(request.path.clone())),
        status => Err(Failure::Status(status)),
    }
}

/// Reads a body as `T`.
///
/// # Errors
///
/// [`Failure::Invalid`] with serde's message.
pub fn parse<T: DeserializeOwned>(request: &Request, body: Value) -> Result<T, Failure> {
    serde_json::from_value(body).map_err(|error| Failure::Invalid(format!("{}: {error}", request.path)))
}

/// One request, its body read as `T`.
///
/// # Errors
///
/// When no answer came, the status is no success, or the body is no `T`.
pub async fn fetch<T: DeserializeOwned>(transport: &impl Transport, request: &Request) -> Result<T, Failure> {
    let response = transport.send(request).await.map_err(Failure::Unreachable)?;
    parse(request, success(request, response)?)
}

/// Every item of a list, page by page, following `x-next-page`.
///
/// # Errors
///
/// As [`fetch`], and [`Failure::TooLong`] after [`MAX_PAGES`] pages.
pub async fn fetch_all<T: DeserializeOwned>(transport: &impl Transport, request: &Request) -> Result<Vec<T>, Failure> {
    let mut items = Vec::new();
    let mut page = 1;
    loop {
        if page > MAX_PAGES {
            return Err(Failure::TooLong(request.path.clone()));
        }
        let paged = request.page(page);
        let response = transport.send(&paged).await.map_err(Failure::Unreachable)?;
        let next = response.next_page;
        let batch: Vec<T> = parse(&paged, success(&paged, response)?)?;
        items.extend(batch);
        match next {
            Some(next) if next > page => page = next,
            _ => return Ok(items),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recorded::{Recorded, block_on};
    use serde_json::json;

    #[test]
    fn methods_and_query_values_are_written_as_http_wants_them() {
        assert_eq!(Method::Get.as_str(), "GET");
        assert_eq!(Method::Put.as_str(), "PUT");
        assert_eq!(Method::Post.as_str(), "POST");
        assert_eq!(metadata().key(), "GET /api/v4/metadata");
        let write = Request::write(Method::Put, "/projects/1/issues/2", json!({ "title": "x" }));
        assert_eq!(write.key(), "PUT /api/v4/projects/1/issues/2");
        assert_eq!(write.body, Some(json!({ "title": "x" })));
        assert_eq!(
            encode_value("2026-12-10T08:15:30.123+01:00"),
            "2026-12-10T08%3A15%3A30.123%2B01%3A00"
        );
        assert_eq!(encode_value("ulb:WI-7 a~b_c"), "ulb%3AWI-7%20a~b_c");
    }

    /// Decodes `%XX` escapes.
    fn decode(text: &str) -> Vec<u8> {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b'%' {
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).expect("hex");
                out.push(u8::from_str_radix(hex, 16).expect("escape"));
                index += 3;
            } else {
                out.push(bytes[index]);
                index += 1;
            }
        }
        out
    }

    #[test]
    fn encode_path_leaves_only_unreserved_bytes() {
        let every_char: Vec<String> = (0..=0x2FF_u32)
            .filter_map(char::from_u32)
            .map(String::from)
            .chain(["x?ref=b#.py", "..%2F..%2Fx", "a\r\nb", "&ref=x", "ü€😀"].map(str::to_owned))
            .collect();
        for raw in &every_char {
            let encoded = encode_path(raw);
            assert!(
                is_escaped(&encoded),
                "{raw:?} gives only unreserved bytes and escapes: {encoded}"
            );
            assert_eq!(decode(&encoded), raw.as_bytes(), "{raw:?} decodes back");
        }
        assert_eq!(encode_path("ulb/it"), "ulb%2Fit");
    }

    #[test]
    fn a_plain_path_names_exactly_what_it_spells() {
        for plain in [
            "/metadata",
            "/groups/ulb%2Fit",
            "/projects/1/files/a%3Fb%23c",
            "/a/.b/c..",
            "/~x",
        ] {
            assert!(path_is_plain(plain), "{plain}");
        }
        for odd in [
            "",
            "metadata",
            "/",
            "/a//b",
            "/a/",
            "/a/./b",
            "/a/../b",
            "/a/%2e%2E/b",
            "/a/%2E/b",
            "/a/.%2e",
            "/a?b",
            "/a#b",
            "/a b",
            "/a%2",
            "/a%zz",
            "/a%",
            "/ä",
            "/a\\b",
            "/a;b",
        ] {
            assert!(!path_is_plain(odd), "{odd:?}");
        }
    }

    #[test]
    fn requests_are_built_as_gitlab_documents_them() {
        assert_eq!(
            metadata().url("https://git.example.test"),
            "https://git.example.test/api/v4/metadata"
        );
        assert_eq!(metadata().target(), "/api/v4/metadata");
        assert_eq!(group("ulb/it").path, "/groups/ulb%2Fit");
        assert_eq!(descendant_groups(7).path, "/groups/7/descendant_groups");
        let page = projects(7).page(2);
        assert_eq!(page.path, "/groups/7/projects");
        assert_eq!(
            page.query,
            vec![
                ("include_subgroups", "true".to_owned()),
                ("archived", "false".to_owned()),
                ("per_page", "100".to_owned()),
                ("page", "2".to_owned()),
            ]
        );
    }

    #[test]
    fn the_next_page_header_is_read() {
        assert_eq!(Response::next_page_of(Some("2")), Some(2));
        assert_eq!(Response::next_page_of(Some(" 3 ")), Some(3));
        assert_eq!(Response::next_page_of(Some("")), None);
        assert_eq!(Response::next_page_of(None), None);
    }

    fn answer(status: u16) -> Response {
        Response {
            status,
            next_page: None,
            body: json!({ "ok": status }),
        }
    }

    #[test]
    fn statuses_map_to_failures() {
        let request = metadata();
        assert_eq!(success(&request, answer(200)), Ok(json!({ "ok": 200 })));
        assert_eq!(success(&request, answer(204)), Ok(json!({ "ok": 204 })));
        assert_eq!(success(&request, answer(401)), Err(Failure::Refused(401)));
        assert_eq!(success(&request, answer(403)), Err(Failure::Refused(403)));
        assert_eq!(
            success(&request, answer(404)),
            Err(Failure::NotFound("/metadata".to_owned()))
        );
        assert_eq!(success(&request, answer(300)), Err(Failure::Status(300)));
        assert_eq!(success(&request, answer(502)), Err(Failure::Status(502)));
    }

    #[test]
    fn failures_read_as_sentences() {
        let all = [
            (
                Failure::Unreachable("refused".into()),
                "GitLab cannot be reached: refused",
            ),
            (Failure::Refused(401), "GitLab refused the token (401)"),
            (
                Failure::NotFound("/groups/x".into()),
                "GitLab knows no /groups/x, or the token does not see it",
            ),
            (Failure::Status(500), "GitLab answered 500"),
            (Failure::Invalid("x".into()), "GitLab answered unexpectedly: x"),
            (
                Failure::TooLong("/groups/1/projects".into()),
                "/groups/1/projects has more than 100 pages",
            ),
        ];
        for (failure, text) in all {
            assert_eq!(failure.to_string(), text);
        }
    }

    #[test]
    fn a_list_is_read_over_all_pages() {
        let recorded = Recorded::load("healthy");
        let projects: Vec<Value> = block_on(fetch_all(&recorded, &projects(10))).unwrap();
        assert_eq!(projects.len(), 4, "two pages");
        assert_eq!(
            recorded.seen(),
            vec![
                "GET /api/v4/groups/10/projects?include_subgroups=true&archived=false&per_page=100&page=1",
                "GET /api/v4/groups/10/projects?include_subgroups=true&archived=false&per_page=100&page=2",
            ]
        );
    }

    #[test]
    fn a_page_that_points_back_ends_the_list() {
        let recorded = Recorded::new(vec![(
            "GET /api/v4/groups/1/descendant_groups?per_page=100&page=1",
            Response {
                status: 200,
                next_page: Some(1),
                body: json!([]),
            },
        )]);
        let groups: Vec<Value> = block_on(fetch_all(&recorded, &descendant_groups(1))).unwrap();
        assert_eq!(groups, Vec::<Value>::new());
        assert_eq!(recorded.seen().len(), 1);
    }

    #[test]
    fn an_endless_list_is_cut_off() {
        let pages: Vec<(String, Response)> = (1..=MAX_PAGES + 1)
            .map(|page| {
                (
                    format!("GET /api/v4/groups/1/descendant_groups?per_page=100&page={page}"),
                    Response {
                        status: 200,
                        next_page: Some(page + 1),
                        body: json!([]),
                    },
                )
            })
            .collect();
        let recorded = Recorded::new(pages);
        let result: Result<Vec<Value>, Failure> = block_on(fetch_all(&recorded, &descendant_groups(1)));
        assert_eq!(result, Err(Failure::TooLong("/groups/1/descendant_groups".to_owned())));
        assert_eq!(recorded.seen().len(), MAX_PAGES as usize);
    }

    #[test]
    fn bodies_of_another_shape_and_lost_answers_fail() {
        let recorded = Recorded::new(vec![(
            "GET /api/v4/groups/1/descendant_groups?per_page=100&page=1",
            Response {
                status: 200,
                next_page: None,
                body: json!({ "not": "a list" }),
            },
        )]);
        let result: Result<Vec<Value>, Failure> = block_on(fetch_all(&recorded, &descendant_groups(1)));
        assert!(matches!(result, Err(Failure::Invalid(problem)) if problem.starts_with("/groups/1/descendant_groups")));
        let result: Result<Vec<Value>, Failure> = block_on(fetch_all(&recorded, &descendant_groups(2)));
        assert!(matches!(result, Err(Failure::Unreachable(_))));
        let result: Result<Value, Failure> = block_on(fetch(&recorded, &metadata()));
        assert!(matches!(result, Err(Failure::Unreachable(_))));
    }
}
