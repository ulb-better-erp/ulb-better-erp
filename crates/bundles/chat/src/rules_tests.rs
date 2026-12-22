use super::*;

fn message(id: u64, thread: Option<&str>) -> Message {
    Message {
        id,
        author_id: Some(7),
        author: Some("Ada".into()),
        body: format!("Nachricht {id}"),
        thread: thread.map(str::to_owned),
        at: "2026-12-10T06:00:00Z".into(),
        agent: false,
    }
}

#[test]
fn a_body_is_trimmed_and_neither_empty_nor_too_long() {
    assert_eq!(check_body("  Hallo \n"), Ok("Hallo".to_owned()));
    assert_eq!(check_body(" \t\n"), Err(ChatError::Empty));
    assert_eq!(check_body(""), Err(ChatError::Empty));
    let longest = "ä".repeat(MAX_BODY_CHARS);
    assert_eq!(check_body(&longest), Ok(longest.clone()));
    let too_long = format!("{longest}x");
    assert_eq!(check_body(&too_long), Err(ChatError::TooLong(MAX_BODY_CHARS + 1)));
    // Spaces around do not count against the limit.
    assert_eq!(check_body(&format!("  {longest}  ")), Ok(longest));
}

#[test]
fn errors_speak_german_with_the_numbers() {
    assert_eq!(ChatError::Empty.to_string(), "Die Nachricht ist leer.");
    assert_eq!(
        ChatError::TooLong(4001).to_string(),
        "Die Nachricht hat 4001 Zeichen, höchstens 4000 sind erlaubt."
    );
    assert_eq!(
        ChatError::NotAnArtifact("x".into()).to_string(),
        "„x“ ist keine Artefakt-ID."
    );
}

#[test]
fn a_thread_key_is_an_artifact_id() {
    assert_eq!(check_thread("WI-405").map(|id| id.to_string()), Ok("WI-405".to_owned()));
    assert_eq!(check_thread(" ORG-3 ").map(|id| id.to_string()), Ok("ORG-3".to_owned()));
    for bad in ["", "WI", "WI-0", "WI-01", "wi-4", "UX-05", "WI-4 x"] {
        assert_eq!(
            check_thread(bad),
            Err(ChatError::NotAnArtifact(bad.to_owned())),
            "{bad}"
        );
    }
}

#[test]
fn page_sizes_stay_between_one_and_the_maximum() {
    assert_eq!(page_size(None, MAX_PAGE), DEFAULT_PAGE);
    assert_eq!(page_size(Some(0), MAX_PAGE), 1);
    assert_eq!(page_size(Some(1), MAX_PAGE), 1);
    assert_eq!(page_size(Some(MAX_PAGE), MAX_PAGE), MAX_PAGE);
    assert_eq!(page_size(Some(MAX_PAGE + 1), MAX_PAGE), MAX_PAGE);
    assert_eq!(page_size(None, 10), 10);
}

#[test]
fn the_channel_names_the_space() {
    assert_eq!(channel(42), "spaces.42.chat");
    assert_eq!(channel(u64::MAX), format!("spaces.{}.chat", u64::MAX));
}

#[test]
fn threads_are_one_block_at_their_latest_message() {
    let messages = [
        message(1, None),
        message(2, Some("WI-4")),
        message(3, None),
        message(4, Some("ORG-1")),
        message(5, Some("WI-4")),
        message(6, None),
    ];
    let page = timeline(&messages, DEFAULT_PAGE);
    assert!(!page.more);
    let shape: Vec<(u64, Option<(&str, usize)>)> = page
        .entries
        .iter()
        .map(|entry| match entry {
            Entry::Message(message) => (message.id, None),
            Entry::Thread { artifact, count, last } => (last.id, Some((artifact.as_str(), *count))),
        })
        .collect();
    assert_eq!(
        shape,
        [
            (1, None),
            (3, None),
            (4, Some(("ORG-1", 1))),
            (5, Some(("WI-4", 2))),
            (6, None)
        ]
    );
}

#[test]
fn the_order_of_the_input_does_not_matter() {
    let mut messages = vec![
        message(5, Some("WI-4")),
        message(1, None),
        message(2, Some("WI-4")),
        message(3, None),
    ];
    let forward = timeline(&messages, DEFAULT_PAGE);
    messages.reverse();
    assert_eq!(timeline(&messages, DEFAULT_PAGE), forward);
    let Entry::Thread { last, count, .. } = &forward.entries[2] else {
        panic!("{forward:?}");
    };
    assert_eq!((last.id, *count), (5, 2));
}

#[test]
fn a_page_keeps_the_newest_entries_and_says_whether_older_exist() {
    let messages: Vec<Message> = (1..=5).map(|id| message(id, None)).collect();
    let page = timeline(&messages, 2);
    assert!(page.more);
    let ids: Vec<u64> = page.entries.iter().map(Entry::position).collect();
    assert_eq!(ids, [4, 5]);
    let exact = timeline(&messages, 5);
    assert!(!exact.more);
    assert_eq!(exact.entries.len(), 5);
    let empty = timeline(&[], 5);
    assert_eq!(
        empty,
        Timeline {
            entries: vec![],
            more: false
        }
    );
}

#[test]
fn entries_serialize_with_their_kind() {
    let page = timeline(&[message(1, None), message(2, Some("WI-4"))], DEFAULT_PAGE);
    let json = serde_json::to_value(&page).unwrap();
    assert_eq!(json["more"], false);
    assert_eq!(json["entries"][0]["kind"], "message");
    assert_eq!(json["entries"][0]["id"], 1);
    assert_eq!(json["entries"][0]["thread"], serde_json::Value::Null);
    assert_eq!(json["entries"][0]["author"], "Ada");
    assert_eq!(json["entries"][1]["kind"], "thread");
    assert_eq!(json["entries"][1]["artifact"], "WI-4");
    assert_eq!(json["entries"][1]["count"], 1);
    assert_eq!(json["entries"][1]["last"]["id"], 2);
}

#[test]
fn a_page_of_partial_loads_equals_the_timeline_over_all_messages() {
    // Plain messages 1, 3, 6, 7; thread WI-4 at 2 and 5; thread ORG-1 at 4.
    let all = [
        message(1, None),
        message(2, Some("WI-4")),
        message(3, None),
        message(4, Some("ORG-1")),
        message(5, Some("WI-4")),
        message(6, None),
        message(7, None),
    ];
    for limit in 1..=6 {
        // What the database loads: the newest limit + 1 of each kind.
        let mut plain: Vec<Entry> = [7, 6, 3, 1]
            .into_iter()
            .take(limit + 1)
            .map(|id| Entry::Message(message(id, None)))
            .collect();
        let threads = [("WI-4", 2, 5), ("ORG-1", 1, 4)];
        plain.extend(
            threads
                .into_iter()
                .take(limit + 1)
                .map(|(artifact, count, last)| Entry::Thread {
                    artifact: artifact.to_owned(),
                    count,
                    last: message(last, Some(artifact)),
                }),
        );
        assert_eq!(page(plain, limit), timeline(&all, limit), "limit {limit}");
    }
}

#[test]
fn authors_are_hidden_from_who_does_not_see_the_team() {
    let mut page = timeline(&[message(1, None), message(2, Some("WI-4"))], DEFAULT_PAGE);
    let all = page.clone();
    hide_authors(page.messages_mut(), 9, true);
    assert_eq!(page, all);
    hide_authors(page.messages_mut(), 7, false);
    assert_eq!(page, all, "the author sees their own name");
    hide_authors(page.messages_mut(), 9, false);
    for message in page.messages_mut() {
        assert_eq!((message.author_id, message.author.as_deref()), (None, None));
        assert!(message.body.starts_with("Nachricht"));
    }
    assert_eq!(page.messages_mut().count(), 2);
}

fn team() -> Vec<(u64, String)> {
    vec![
        (1, "Ada".to_owned()),
        (2, "Grace Hopper".to_owned()),
        (3, "Alan".to_owned()),
    ]
}

#[test]
fn mentions_name_team_members_in_the_text() {
    assert_eq!(
        check_mentions(&[2, 3], 1, &team(), "@Grace Hopper und @Alan, bitte"),
        Ok(vec![2, 3])
    );
    assert_eq!(check_mentions(&[], 1, &team(), "ohne"), Ok(vec![]));
}

#[test]
fn duplicate_and_own_mentions_are_dropped() {
    assert_eq!(check_mentions(&[3, 1, 3], 1, &team(), "@Alan @Ada"), Ok(vec![3]));
}

#[test]
fn a_mention_outside_the_team_or_the_text_is_refused() {
    assert_eq!(
        check_mentions(&[9], 1, &team(), "@Fremd"),
        Err(ChatError::NotMentionable)
    );
    assert_eq!(
        check_mentions(&[2], 1, &team(), "Grace Hopper ohne at"),
        Err(ChatError::MentionNotInText("Grace Hopper".to_owned()))
    );
    assert_eq!(
        ChatError::MentionNotInText("Alan".to_owned()).to_string(),
        "„@Alan“ fehlt im Text."
    );
}

#[test]
fn at_most_ten_persons_per_message() {
    let many: Vec<(u64, String)> = (2..=13).map(|id| (id, format!("P{id}x"))).collect();
    let text = many
        .iter()
        .map(|(_, name)| format!("@{name}"))
        .collect::<Vec<_>>()
        .join(" ");
    let ids: Vec<u64> = many.iter().map(|(id, _)| *id).collect();
    assert_eq!(check_mentions(&ids[..10], 1, &many, &text).map(|ids| ids.len()), Ok(10));
    assert_eq!(
        check_mentions(&ids[..11], 1, &many, &text),
        Err(ChatError::TooManyMentions)
    );
    assert_eq!(
        ChatError::TooManyMentions.to_string(),
        "Höchstens 10 Personen lassen sich in einer Nachricht erwähnen."
    );
}

#[test]
fn a_mention_mail_names_the_space_and_links_the_chat_only() {
    let (subject, text) = mention_mail("Katalog\r\nBcc: x@example.org", "https://erp.example/chat/spaces/4");
    assert_eq!(subject, "Erwähnung im Chat: KatalogBcc: x@example.org");
    assert!(!subject.contains('\n') && !subject.contains('\r'));
    assert!(text.contains("Raums „KatalogBcc: x@example.org“ erwähnt"));
    assert!(text.contains("Zum Chat: https://erp.example/chat/spaces/4\n"));
    assert!(text.starts_with("Guten Tag,"));
    assert!(text.ends_with("automatisch erstellt."));
}
