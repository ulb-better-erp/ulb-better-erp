//! Demo set `chat`: a short conversation in the space chat of each of two
//! demo spaces, with one `@` mention (CHT-05). No thread: a thread needs an
//! artifact of another bundle.

use laravel::model::create;

use super::{ChatMention, ChatMessage, KEY};
use crate::identity::demo::account;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// Space, then author and text of each message in order. `{email}` in a
/// text mentions that demo account as `@Name`.
const CONVERSATIONS: [(&str, &[(&str, &str)]); 2] = [
    (
        "Katalogdienste",
        &[
            (
                "ben.schulz@example.org",
                "Guten Morgen! Der Import der Neuerwerbungen ist durch.",
            ),
            ("clara.hoffmann@example.org", "Danke, ich prüfe nachher die Dubletten."),
            (
                "ben.schulz@example.org",
                "Prima, {clara.hoffmann@example.org} sag Bescheid, wenn etwas auffällt.",
            ),
        ],
    ),
    (
        "Digitale Sammlungen",
        &[(
            "david.krueger@example.org",
            "Die neuen Scans der Handschriften liegen bereit.",
        )],
    ),
];

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-identity", "core-spaces"],
        description: "A short conversation in two space chats",
        seed: seed_chat,
    }
}

fn seed_chat(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        for (space, messages) in CONVERSATIONS {
            let space = crate::spaces::demo_space(space).await?;
            if ChatMessage::query()
                .filter(ChatMessage::space_id.eq(space.id))
                .count()
                .await?
                > 0
            {
                continue;
            }
            for (email, body) in messages {
                let author = account(email).await?;
                let (body, mentioned) = match body.split_once('{').zip(body.split_once('}')) {
                    Some(((before, _), (inner, after))) => {
                        let person = account(&inner[before.len() + 1..]).await?;
                        (format!("{before}@{}{after}", person.name), Some(person.id))
                    }
                    None => ((*body).to_owned(), None),
                };
                let message = create!(ChatMessage {
                    space_id: space.id,
                    author_id: Some(author.id),
                    thread: None::<String>,
                    body: body,
                    agent: false,
                    on_behalf_of: None::<u64>
                })
                .await?;
                if let Some(user_id) = mentioned {
                    create!(ChatMention {
                        message_id: message.id,
                        user_id: user_id,
                        read_at: None
                    })
                    .await?;
                }
            }
        }
        Ok(())
    })
}
