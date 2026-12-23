use super::*;

fn message(id: u64, agent: bool) -> Message {
    Message {
        id,
        author_id: if agent { None } else { Some(7) },
        author: Some(if agent { "Robo" } else { "Ada" }.into()),
        body: format!("Nachricht {id}"),
        thread: None,
        at: "2026-12-20T00:00:00Z".into(),
        agent,
    }
}

#[test]
fn the_agent_is_no_person_and_is_never_hidden_as_an_author() {
    let mut messages = [message(1, false), message(2, true)];
    hide_authors(messages.iter_mut(), 99, false);
    assert_eq!((messages[0].author_id, messages[0].author.as_deref()), (None, None));
    assert_eq!(
        (messages[1].author_id, messages[1].author.as_deref(), messages[1].agent),
        (None, Some("Robo"), true)
    );
}

#[test]
fn a_message_says_whether_the_agent_wrote_it() {
    let plain = serde_json::to_value(message(1, false)).expect("json");
    let agent = serde_json::to_value(message(2, true)).expect("json");
    assert_eq!(plain["agent"], false);
    assert_eq!(agent["agent"], true);
}
