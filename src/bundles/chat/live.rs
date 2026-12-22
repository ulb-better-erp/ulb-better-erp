//! Live delivery (CHT-01 "within 1 s"): every new message is published on
//! the private channel of its space, `private-spaces.{id}.chat`, under the
//! name `chat.message`. Published immediately, not through the queue, so
//! no worker delay lies between writing and reading; a failed publish is
//! logged and the message stays stored (readers see it on the next load).

use laravel::event::Event;
use laravel::prelude::*;
use ulb_bundle_chat::rules::Message;

use crate::models::User;
use crate::registry::{all_switches, depends_on};

/// A message was written; its payload is the message as the timeline
/// shows it. The channel pattern is `rules::channel` (test
/// `a_new_message_is_published_on_the_space_channel`).
#[derive(Debug, Event)]
#[event(broadcast(name = "chat.message", private = "spaces.{space_id}.chat", immediately))]
pub struct MessagePosted {
    pub(crate) space_id: u64,
    pub id: u64,
    pub author_id: Option<u64>,
    pub author: Option<String>,
    pub body: String,
    pub thread: Option<String>,
    pub at: String,
    pub agent: bool,
}

/// Publishes `message`; a failure is logged, never returned, since the
/// message is stored already.
pub async fn publish(space_id: u64, message: Message) {
    let Message {
        id,
        author_id,
        author,
        body,
        thread,
        at,
        agent,
    } = message;
    let event = MessagePosted {
        space_id,
        id,
        author_id,
        author,
        body,
        thread,
        at,
        agent,
    };
    if let Err(error) = event.dispatch().await {
        tracing::warn!(%error, space_id, "chat: publishing a message failed");
    }
}

/// Whether `user` may subscribe to the chat channel of `space_id`: the
/// rule of reading the chat (sees the space, bundle on for it), and since
/// the payload names the author, seeing the persons of the space's team
/// (RCH-02). Others read with hidden authors and reload (`ChatPanel`).
///
/// # Errors
///
/// A database error.
pub async fn authorize_channel(user: &User, space_id: u64) -> laravel::Result<bool> {
    let Some(space) = crate::spaces::find_visible(user.id, space_id).await? else {
        return Ok(false);
    };
    Ok(
        ulb_core::registry::is_on(super::KEY, Some(space_id), &all_switches().await?, &depends_on)
            && super::sees_authors(user.id, &space).await?,
    )
}

/// The channel check of `spaces.{space_id}.chat` (`src/routes/channels.rs`).
///
/// # Errors
///
/// A database error.
pub async fn channel(Authenticated(user): Authenticated<User>, Params(space_id): Params<u64>) -> laravel::Result<bool> {
    authorize_channel(&user, space_id).await
}
