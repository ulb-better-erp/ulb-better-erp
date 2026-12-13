//! The rules of the wiki and its requests to GitLab's group wiki API, on
//! answers shaped as GitLab documents them.

use std::sync::Mutex;

use serde_json::{Value, json};
use ulb_bundle_gitlab_sync::api::{Failure, Method, Request, Response, Transport};

use super::*;

/// Answers by request key; records every request with its body.
struct Fake {
    answers: Vec<(String, u16, Value)>,
    seen: Mutex<Vec<(String, Option<Value>)>>,
}

impl Fake {
    fn new(answers: &[(&str, u16, Value)]) -> Self {
        Self {
            answers: answers
                .iter()
                .map(|(key, status, body)| ((*key).to_owned(), *status, body.clone()))
                .collect(),
            seen: Mutex::new(Vec::new()),
        }
    }

    fn seen(&self) -> Vec<(String, Option<Value>)> {
        self.seen.lock().map(|seen| seen.clone()).unwrap_or_default()
    }
}

impl Transport for Fake {
    fn send(&self, request: &Request) -> impl Future<Output = Result<Response, String>> + Send {
        let key = request.key();
        if let Ok(mut seen) = self.seen.lock() {
            seen.push((key.clone(), request.body.clone()));
        }
        let answer = self
            .answers
            .iter()
            .find(|(known, _, _)| *known == key)
            .map(|(_, status, body)| Response {
                status: *status,
                next_page: None,
                body: body.clone(),
            });
        async move { answer.ok_or_else(|| "connection refused".to_owned()) }
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime")
        .block_on(future)
}

fn page(slug: &str, title: &str, content: &str) -> Value {
    json!({ "slug": slug, "title": title, "content": content, "format": "markdown", "encoding": "UTF-8" })
}

fn text(title: &str, content: &str) -> Text {
    Text {
        title: title.to_owned(),
        content: content.to_owned(),
    }
}

#[test]
fn titles_are_trimmed_names_with_parts() {
    assert_eq!(check_title("  Betrieb  "), Ok("Betrieb".to_owned()));
    assert_eq!(check_title("Handbuch/Start"), Ok("Handbuch/Start".to_owned()));
    assert_eq!(check_title(&"ä".repeat(MAX_TITLE)), Ok("ä".repeat(MAX_TITLE)));
    assert_eq!(check_title(&"a".repeat(MAX_TITLE + 1)), Err(Refusal::TitleLength));
    assert_eq!(check_title("   "), Err(Refusal::TitleLength));
    assert_eq!(check_title("a\u{7}b"), Err(Refusal::TitleControl));
    for bad in ["/a", "a/", "a//b", "a/./b", "../a", "a/ .. /b", "."] {
        assert_eq!(check_title(bad), Err(Refusal::TitleSegment), "{bad}");
    }
}

#[test]
fn content_has_a_size_limit() {
    assert_eq!(check_content(""), Ok(()));
    assert_eq!(check_content(&"x".repeat(MAX_CONTENT)), Ok(()));
    assert_eq!(check_content(&"x".repeat(MAX_CONTENT + 1)), Err(Refusal::ContentLength));
}

#[test]
fn refusals_read_as_sentences() {
    assert_eq!(Refusal::TitleLength.to_string(), "the title needs 1 to 255 characters");
    assert_eq!(
        Refusal::TitleControl.to_string(),
        "the title must not hold control characters"
    );
    assert_eq!(
        Refusal::TitleSegment.to_string(),
        "the title must not hold empty, `.` or `..` parts between `/`"
    );
    assert_eq!(
        Refusal::ContentLength.to_string(),
        "the content may hold at most 524288 bytes"
    );
}

#[test]
fn slugs_follow_gitlab_and_stay_one_path_segment() {
    assert_eq!(slug_of(" Erste Schritte "), "Erste-Schritte");
    assert_eq!(slug_of("Handbuch/Start hier"), "Handbuch/Start-hier");
    assert_eq!(encode_slug("Handbuch/Start-hier"), "Handbuch%2FStart-hier");
    // No slug reaches another path, a query or a fragment.
    assert_eq!(encode_slug("../x?y#z"), "..%2Fx%3Fy%23z");
    assert_eq!(show(7, "../x?y").target(), "/api/v4/groups/7/wikis/..%2Fx%3Fy");
}

#[test]
fn requests_are_built_as_gitlab_documents_them() {
    assert_eq!(list(7).key(), "GET /api/v4/groups/7/wikis?with_content=1");
    assert_eq!(show(7, "Start").key(), "GET /api/v4/groups/7/wikis/Start");
    let created = create(7, &text("Start", "# Hallo"));
    assert_eq!(created.method, Method::Post);
    assert_eq!(created.key(), "POST /api/v4/groups/7/wikis");
    assert_eq!(
        created.body,
        Some(json!({ "title": "Start", "content": "# Hallo", "format": "markdown" }))
    );
    let updated = update(7, "a/b", &text("Neu", "x"), "asciidoc");
    assert_eq!(updated.method, Method::Put);
    assert_eq!(updated.key(), "PUT /api/v4/groups/7/wikis/a%2Fb");
    assert_eq!(
        updated.body,
        Some(json!({ "title": "Neu", "content": "x", "format": "asciidoc" })),
        "a page keeps the format GitLab gave it"
    );
}

#[test]
fn a_wiki_is_read_whole_and_a_page_without_content_or_format_is_read_too() {
    let fake = Fake::new(&[(
        "GET /api/v4/groups/7/wikis?with_content=1",
        200,
        json!([page("Start", "Start", "# Hallo"), { "slug": "Leer", "title": "Leer" }]),
    )]);
    let pages = block_on(pages(&fake, 7)).expect("pages");
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].text(), text("Start", "# Hallo"));
    assert_eq!(pages[1].content, "");
    assert_eq!(pages[1].format, FORMAT);
    let refused = Fake::new(&[("GET /api/v4/groups/7/wikis?with_content=1", 404, json!({}))]);
    assert_eq!(
        block_on(super::pages(&refused, 7)),
        Err(Failure::NotFound("/groups/7/wikis".to_owned()))
    );
}

#[test]
fn a_new_page_is_created_with_its_text() {
    let new = text("Erste Schritte", "Willkommen");
    let fake = Fake::new(&[
        ("GET /api/v4/groups/7/wikis/Erste-Schritte", 404, json!({})),
        (
            "POST /api/v4/groups/7/wikis",
            201,
            page("Erste-Schritte", "Erste Schritte", "Willkommen"),
        ),
    ]);
    let created = block_on(ensure_created(&fake, 7, &new)).expect("created");
    assert_eq!(
        created,
        Created::Page(serde_json::from_value(page("Erste-Schritte", "Erste Schritte", "Willkommen")).unwrap())
    );
    assert_eq!(fake.seen().len(), 2);
    assert_eq!(fake.seen()[1].1, create(7, &new).body);
}

#[test]
fn a_repeated_delivery_finds_its_page_and_creates_none() {
    let new = text("Erste Schritte", "Willkommen");
    let again = Fake::new(&[(
        "GET /api/v4/groups/7/wikis/Erste-Schritte",
        200,
        page("Erste-Schritte", "Erste Schritte", "Willkommen"),
    )]);
    assert!(matches!(
        block_on(ensure_created(&again, 7, &new)),
        Ok(Created::Page(_))
    ));
    assert_eq!(again.seen().len(), 1);
}

#[test]
fn a_page_of_gitlab_with_that_slug_is_left_as_it_is_and_gitlab_away_creates_nothing() {
    let new = text("Erste Schritte", "Willkommen");
    let taken = Fake::new(&[(
        "GET /api/v4/groups/7/wikis/Erste-Schritte",
        200,
        page("Erste-Schritte", "Erste Schritte", "Anderer Text"),
    )]);
    assert!(
        matches!(block_on(ensure_created(&taken, 7, &new)), Ok(Created::Taken(page)) if page.content == "Anderer Text")
    );
    assert_eq!(taken.seen().len(), 1, "nothing written");

    // GitLab away: the failure, nothing created.
    let away = Fake::new(&[]);
    assert!(matches!(
        block_on(ensure_created(&away, 7, &new)),
        Err(Failure::Unreachable(_))
    ));
    assert_eq!(away.seen().len(), 1);
}

#[test]
fn a_change_is_sent_to_the_page_and_gitlab_answers_its_new_slug() {
    let fake = Fake::new(&[("PUT /api/v4/groups/7/wikis/Alt", 200, page("Neu", "Neu", "Text"))]);
    let answered = block_on(apply(&fake, 7, "Alt", &text("Neu", "Text"), FORMAT)).expect("page");
    assert_eq!(answered.slug, "Neu");
    let gone = Fake::new(&[("PUT /api/v4/groups/7/wikis/Alt", 404, json!({}))]);
    assert!(matches!(
        block_on(apply(&gone, 7, "Alt", &text("Neu", "Text"), FORMAT)),
        Err(Failure::NotFound(_))
    ));
}

#[test]
fn the_pull_takes_gitlabs_text_unless_a_change_of_the_platform_waits() {
    let gitlab: Page = serde_json::from_value(page("Start", "Start", "neu")).unwrap();
    assert_eq!(compare(None, false, &gitlab), Pulled::New);
    assert_eq!(compare(None, true, &gitlab), Pulled::New);
    assert_eq!(compare(Some(&text("Start", "alt")), false, &gitlab), Pulled::Changed);
    assert_eq!(compare(Some(&text("Anders", "neu")), false, &gitlab), Pulled::Changed);
    assert_eq!(compare(Some(&text("Start", "alt")), true, &gitlab), Pulled::Waiting);
    assert_eq!(compare(Some(&text("Start", "neu")), true, &gitlab), Pulled::Waiting);
    assert_eq!(compare(Some(&text("Start", "neu")), false, &gitlab), Pulled::Same);
}

#[test]
fn pages_gone_from_gitlab_are_found_but_waiting_ones_are_kept() {
    let pages: Vec<Page> = vec![serde_json::from_value(page("Bleibt", "Bleibt", "")).unwrap()];
    let stored = vec![
        ("Bleibt".to_owned(), false),
        ("Weg".to_owned(), false),
        ("Wartet".to_owned(), true),
    ];
    assert_eq!(gone(&stored, &pages), vec!["Weg"]);
    assert_eq!(gone(&stored, &[]), vec!["Bleibt", "Weg"]);
}

#[test]
fn only_failures_that_can_pass_are_retried() {
    assert!(worth_retrying(&Failure::Unreachable("x".into())));
    assert!(worth_retrying(&Failure::Refused(401)));
    assert!(worth_retrying(&Failure::Status(503)));
    assert!(worth_retrying(&Failure::Status(429)));
    assert!(!worth_retrying(&Failure::Status(400)));
    assert!(!worth_retrying(&Failure::NotFound("/x".into())));
    assert!(!worth_retrying(&Failure::Invalid("x".into())));
}

#[test]
fn the_key_is_the_bundles() {
    assert_eq!(KEY, "wiki");
}

#[test]
fn a_link_stays_within_the_team_of_the_space_and_needs_work_items_on() {
    assert_eq!(check_link(7, 7, true), Ok(()));
    assert_eq!(check_link(7, 8, true), Err(LinkRefusal::OtherTeam));
    assert_eq!(check_link(7, 7, false), Err(LinkRefusal::WorkItemsOff));
    assert_eq!(check_link(7, 8, false), Err(LinkRefusal::WorkItemsOff));
}

#[test]
fn link_refusals_have_a_status_and_a_german_text() {
    assert_eq!(LinkRefusal::OtherTeam.status(), 422);
    assert_eq!(LinkRefusal::WorkItemsOff.status(), 409);
    assert_eq!(LinkRefusal::TooMany.status(), 409);
    assert_eq!(
        LinkRefusal::OtherTeam.to_string(),
        "Das Arbeitspaket gehört nicht zum Team dieses Raums."
    );
    assert_eq!(
        LinkRefusal::WorkItemsOff.to_string(),
        "Arbeitspakete sind in diesem Raum ausgeschaltet."
    );
    assert_eq!(
        LinkRefusal::TooMany.to_string(),
        "Eine Seite verknüpft höchstens 50 Arbeitspakete, ein Arbeitspaket höchstens 50 Seiten."
    );
    assert_eq!((MAX_LINKS, MAX_FILES), (50, 100));
}
