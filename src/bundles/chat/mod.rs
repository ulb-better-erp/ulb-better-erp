//! Bundle `chat` (#29, slice #30, CHT-01, CHT-02; `okf/architecture/chat.md`):
//! a chat per space and a thread per artifact. The pure rules (message text,
//! thread keys, the timeline with threads as blocks, the channel name) are
//! in the crate `ulb-bundle-chat`; this module stores messages, offers them
//! as registry commands (REST and MCP), publishes each new message on the
//! space's private channel and shows the chat page of a space.
//!
//! Who reads a space's chat and writes in it: everyone who sees the space
//! (`spaces::require_visible`, else `404`); read-only accounts only read
//! (registry). A thread needs an artifact the writer sees (references).

mod app;
mod classes;
mod commands;
mod demo;
pub(crate) mod live;
mod mentions;
mod models;
mod page;

use std::future::Future;

use laravel::db;
use ulb_bundle_chat::rules::{self, Entry, Message, Timeline};

pub use live::{MessagePosted, authorize_channel, channel};
pub use models::{ChatMention, ChatMessage};

use crate::models::User;
use crate::registry::BundleEntry;
use crate::spaces::Space;

/// RCH-02: whether `viewer_id` sees the persons of the space's team, and
/// so every author in its chat ([`rules::hide_authors`]).
///
/// # Errors
///
/// A database error.
pub async fn sees_authors(viewer_id: u64, space: &Space) -> laravel::Result<bool> {
    crate::org::sees_persons_in(viewer_id, Some(space.team_id)).await
}

/// Whether the thread of `artifact` is kept from the current command's
/// answer: only for a language model (`v4_flags::through_model`, #1073),
/// which gets no text kept under an artifact that is flagged as possibly
/// V4 or classed above its door. People read a thread with its space, so
/// outside a model's call nothing is kept back. The answer depends on the
/// flag and the door, not on what else `user_id` may see.
///
/// # Errors
///
/// A database error.
pub async fn kept_from_model(user_id: u64, artifact: &str) -> laravel::Result<bool> {
    if !crate::v4_flags::for_model() {
        return Ok(false);
    }
    let Ok(id) = rules::check_thread(artifact) else {
        return Ok(true);
    };
    let hidden = crate::v4_flags::hidden(user_id, id.prefix(), &[id.number()]).await?;
    Ok(hidden.contains(&id.number()))
}

/// What runs after a person's message is stored (the agent answers a
/// mention, CHT-09.1): the message, written by the person `author_id`.
pub struct AfterMessage {
    /// Called with the stored message.
    pub run: for<'a> fn(&'a ChatMessage) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send + 'a>>,
}

inventory::collect!(AfterMessage);

/// Runs every [`AfterMessage`] hook; a hook never fails the message.
pub(crate) async fn after_message(message: &ChatMessage) {
    for hook in inventory::iter::<AfterMessage> {
        (hook.run)(message).await;
    }
}

/// The bundle's key.
pub const KEY: &str = "chat";

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &[],
        description: "Chat per space with a thread per artifact (CHT-01)",
    }
}

/// The largest id PostgreSQL's `bigint` holds; `before` beyond it means "all".
const MAX_ID: u64 = i64::MAX.unsigned_abs();

/// The exclusive upper id bound of a page.
fn below(before: Option<u64>) -> u64 {
    before.unwrap_or(MAX_ID).min(MAX_ID)
}

/// Names of the authors, by account id.
async fn authors(ids: &[u64]) -> laravel::Result<Vec<(u64, String)>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(User::query()
        .filter(User::id.is_in(ids.to_vec()))
        .get()
        .await?
        .into_iter()
        .map(|user| (user.id, user.name))
        .collect())
}

/// The rows as the rules see them, with their authors' names.
pub(crate) async fn messages(rows: Vec<ChatMessage>) -> laravel::Result<Vec<Message>> {
    let mut ids: Vec<u64> = rows.iter().filter_map(|row| row.author_id).collect();
    ids.sort_unstable();
    ids.dedup();
    let names = authors(&ids).await?;
    // The agent's name is its configured one (it has no account).
    let agent_name = if rows.iter().any(|row| row.agent) {
        crate::bundles::ai_agent::settings::load().await?.name
    } else {
        String::new()
    };
    Ok(rows
        .into_iter()
        .map(|row| {
            if row.agent {
                return message_of(row, agent_name.clone());
            }
            let author = names
                .iter()
                .find(|(id, _)| Some(*id) == row.author_id)
                .map(|(_, name)| name.clone())
                .unwrap_or_default();
            message_of(row, author)
        })
        .collect())
}

pub(crate) fn message_of(row: ChatMessage, author: String) -> Message {
    Message {
        id: row.id,
        author_id: row.author_id,
        author: Some(author),
        body: row.body,
        thread: row.thread,
        at: row.created_at.to_string(),
        agent: row.agent,
    }
}

/// The newest `limit` entries of the space's timeline placed before the
/// message id `before` (all with `None`): at most `limit + 1` messages
/// outside threads and `limit + 1` threads are loaded, so a busy space
/// costs two small indexed queries ([`rules::page`]). A thread counts all
/// its messages and sits at its latest one, so it appears on the page of
/// that message.
///
/// # Errors
///
/// A database error.
pub async fn timeline(space_id: u64, limit: usize, before: Option<u64>) -> laravel::Result<Timeline> {
    let take = i64::try_from(limit + 1).unwrap_or(i64::MAX);
    let below = below(before);
    let plain = ChatMessage::query()
        .filter(ChatMessage::space_id.eq(space_id) & ChatMessage::thread.is_null() & ChatMessage::id.lt(below))
        .order_by(ChatMessage::id.desc())
        .limit(u64::try_from(limit + 1).unwrap_or(u64::MAX))
        .get()
        .await?;
    let space = i64::try_from(space_id).unwrap_or(i64::MAX);
    let below = i64::try_from(below).unwrap_or(i64::MAX);
    let rows = db::query!(
        "SELECT thread, COUNT(*) AS count, MAX(id) AS last FROM chat_messages
         WHERE space_id = {space} AND thread IS NOT NULL
         GROUP BY thread HAVING MAX(id) < {below} ORDER BY MAX(id) DESC LIMIT {take}"
    )
    .select()
    .await?;
    let mut threads: Vec<(String, usize, u64)> = Vec::with_capacity(rows.len());
    for row in &rows {
        let count: i64 = row.try_get("count")?;
        let last: i64 = row.try_get("last")?;
        threads.push((
            row.try_get("thread")?,
            usize::try_from(count).unwrap_or(usize::MAX),
            u64::try_from(last).unwrap_or_default(),
        ));
    }
    let lasts: Vec<u64> = threads.iter().map(|(_, _, last)| *last).collect();
    let last_rows = if lasts.is_empty() {
        Vec::new()
    } else {
        ChatMessage::query().filter(ChatMessage::id.is_in(lasts)).get().await?
    };
    let mut entries: Vec<Entry> = messages(plain).await?.into_iter().map(Entry::Message).collect();
    let last_messages = messages(last_rows).await?;
    for (artifact, count, last) in threads {
        if let Some(message) = last_messages.iter().find(|message| message.id == last) {
            entries.push(Entry::Thread {
                artifact,
                count,
                last: message.clone(),
            });
        }
    }
    Ok(rules::page(entries, limit))
}

/// The newest `limit` messages of the thread `artifact` in the space
/// before the message id `before` (all with `None`), oldest first, and
/// whether older ones exist.
///
/// # Errors
///
/// A database error.
pub async fn thread(
    space_id: u64,
    artifact: &str,
    limit: usize,
    before: Option<u64>,
) -> laravel::Result<(Vec<Message>, bool)> {
    let below = below(before);
    let mut rows = ChatMessage::query()
        .filter(ChatMessage::space_id.eq(space_id) & ChatMessage::thread.eq(artifact) & ChatMessage::id.lt(below))
        .order_by(ChatMessage::id.desc())
        .limit(u64::try_from(limit + 1).unwrap_or(u64::MAX))
        .get()
        .await?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    rows.reverse();
    Ok((messages(rows).await?, more))
}

inventory::submit! {
    crate::registry::search::NotSearchable { bundle: KEY, reason: "messages get their source with #394" }
}
