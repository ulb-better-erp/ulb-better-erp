//! The chat's pure rules (CHT-01): message text, thread keys, the space
//! timeline with threads as blocks, and the broadcast channel of a space.
//! No framework, no database; the commands call these.

use std::collections::BTreeMap;

use serde::Serialize;
use ulb_core::reference::RefId;

/// Most characters of one message; longer text belongs in the wiki.
pub const MAX_BODY_CHARS: usize = 4000;

/// Entries of the space timeline per page when the caller names none.
pub const DEFAULT_PAGE: usize = 50;

/// Most entries of the space timeline per page.
pub const MAX_PAGE: usize = 200;

/// Most messages of one thread per page.
pub const MAX_THREAD_PAGE: usize = 200;

/// Why a message or a thread key is refused; the text is what the caller
/// reads (German, as every text a person sees).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChatError {
    /// Only white space.
    #[error("Die Nachricht ist leer.")]
    Empty,
    /// More than [`MAX_BODY_CHARS`] characters.
    #[error("Die Nachricht hat {0} Zeichen, höchstens {MAX_BODY_CHARS} sind erlaubt.")]
    TooLong(usize),
    /// Not an artifact ID such as `WI-405`.
    #[error("„{0}“ ist keine Artefakt-ID.")]
    NotAnArtifact(String),
    /// More than [`MAX_MENTIONS`] persons in one message.
    #[error("Höchstens {MAX_MENTIONS} Personen lassen sich in einer Nachricht erwähnen.")]
    TooManyMentions,
    /// A person who cannot be mentioned here: not in the space's team, or
    /// not visible to the writer (both answer alike).
    #[error("Diese Person lässt sich in diesem Raum nicht erwähnen.")]
    NotMentionable,
    /// The text does not name a mentioned person as `@Name`.
    #[error("„@{0}“ fehlt im Text.")]
    MentionNotInText(String),
}

/// Persons one message may mention (CHT-05): enough for a team, too few
/// to notify a whole institute at once.
pub const MAX_MENTIONS: usize = 10;

/// The persons a message mentions, checked (CHT-05): each one of
/// `mentionable` (id and name: the members of the space's team the writer
/// sees) and named in the text as `@Name`, so every reader sees whom it
/// notifies. Duplicates and the writer themself are dropped; the rest in
/// the given order.
///
/// # Errors
///
/// [`ChatError::NotMentionable`], [`ChatError::MentionNotInText`] or
/// [`ChatError::TooManyMentions`].
pub fn check_mentions(
    ids: &[u64],
    writer: u64,
    mentionable: &[(u64, String)],
    body: &str,
) -> Result<Vec<u64>, ChatError> {
    let mut checked: Vec<u64> = Vec::new();
    for id in ids {
        if *id == writer || checked.contains(id) {
            continue;
        }
        let (_, name) = mentionable
            .iter()
            .find(|(candidate, _)| candidate == id)
            .ok_or(ChatError::NotMentionable)?;
        if !body.contains(&format!("@{name}")) {
            return Err(ChatError::MentionNotInText(name.clone()));
        }
        checked.push(*id);
    }
    if checked.len() > MAX_MENTIONS {
        return Err(ChatError::TooManyMentions);
    }
    Ok(checked)
}

/// The text of a message as it is stored: trimmed, not empty, at most
/// [`MAX_BODY_CHARS`] characters (counted as Unicode scalar values, as the
/// browser's counter does for text without surrogate pairs).
///
/// # Errors
///
/// [`ChatError::Empty`] or [`ChatError::TooLong`].
pub fn check_body(body: &str) -> Result<String, ChatError> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err(ChatError::Empty);
    }
    let chars = trimmed.chars().count();
    if chars > MAX_BODY_CHARS {
        return Err(ChatError::TooLong(chars));
    }
    Ok(trimmed.to_owned())
}

/// The artifact a thread belongs to: one thread per artifact and space, so
/// the ID is the thread's key.
///
/// # Errors
///
/// [`ChatError::NotAnArtifact`] when `artifact` is no ID.
pub fn check_thread(artifact: &str) -> Result<RefId, ChatError> {
    artifact
        .trim()
        .parse::<RefId>()
        .map_err(|_| ChatError::NotAnArtifact(artifact.to_owned()))
}

/// The page size the caller asked for, within `1..=max`.
#[must_use]
pub fn page_size(asked: Option<usize>, max: usize) -> usize {
    asked.unwrap_or(DEFAULT_PAGE).clamp(1, max)
}

/// The private broadcast channel of a space's chat. Everyone who may read
/// the space may subscribe; the channel check asks the same rule.
#[must_use]
pub fn channel(space_id: u64) -> String {
    format!("spaces.{space_id}.chat")
}

/// One message as the timeline sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Message {
    /// Increasing id: a later message has a larger id.
    pub id: u64,
    /// The author's account; `None` for a reader who may not see the
    /// persons of the space's team (RCH-02, [`hide_authors`]).
    pub author_id: Option<u64>,
    /// The author's display name; `None` like `author_id`.
    pub author: Option<String>,
    /// The text.
    pub body: String,
    /// The artifact whose thread holds it, or `None` in the space chat.
    pub thread: Option<String>,
    /// When it was written (RFC 3339).
    pub at: String,
    /// Written by the AI agent, which is no person: never hidden by
    /// [`hide_authors`].
    pub agent: bool,
}

/// One entry of the space timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    /// A message of the space chat itself.
    Message(Message),
    /// A thread, shown as one expandable block at the place of its latest
    /// message (CHT-01).
    Thread {
        /// The artifact ID, the thread's key.
        artifact: String,
        /// How many messages it holds.
        count: usize,
        /// Its latest message.
        last: Message,
    },
}

impl Entry {
    /// The id that places the entry: its message, or the thread's latest.
    #[must_use]
    pub const fn position(&self) -> u64 {
        match self {
            Self::Message(message) | Self::Thread { last: message, .. } => message.id,
        }
    }
}

/// One page of the timeline: the entries oldest first, and whether older
/// entries exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Timeline {
    /// Oldest first, the newest last (where the reader looks).
    pub entries: Vec<Entry>,
    /// Older entries exist before the first one.
    pub more: bool,
}

/// The space timeline from `messages` (any order): each message outside a
/// thread is an entry, each thread one block at the place of its latest
/// message. The newest `limit` entries, oldest first.
#[must_use]
pub fn timeline(messages: &[Message], limit: usize) -> Timeline {
    let mut threads: BTreeMap<&str, (usize, &Message)> = BTreeMap::new();
    let mut entries = Vec::new();
    for message in messages {
        match message.thread.as_deref() {
            None => entries.push(Entry::Message(message.clone())),
            Some(artifact) => {
                let thread = threads.entry(artifact).or_insert((0, message));
                thread.0 += 1;
                if message.id > thread.1.id {
                    thread.1 = message;
                }
            }
        }
    }
    entries.extend(threads.into_iter().map(|(artifact, (count, last))| Entry::Thread {
        artifact: artifact.to_owned(),
        count,
        last: last.clone(),
    }));
    page(entries, limit)
}

/// The newest `limit` of `entries` (any order), oldest first; `more` when
/// some were left out. The database side loads at most `limit + 1`
/// messages and `limit + 1` threads and calls this, so the page is the
/// same as [`timeline`] over every message.
#[must_use]
pub fn page(mut entries: Vec<Entry>, limit: usize) -> Timeline {
    entries.sort_by_key(Entry::position);
    let more = entries.len() > limit;
    let entries = entries.split_off(entries.len().saturating_sub(limit));
    Timeline { entries, more }
}

/// RCH-02: the authors a reader may see. Whoever sees the persons of the
/// space's team (`sees_team`) sees every author, as the space's broadcast
/// names them to its subscribers; anyone else sees only their own name.
pub fn hide_authors<'a>(messages: impl IntoIterator<Item = &'a mut Message>, viewer: u64, sees_team: bool) {
    if sees_team {
        return;
    }
    for message in messages {
        if !message.agent && message.author_id != Some(viewer) {
            message.author_id = None;
            message.author = None;
        }
    }
}

impl Timeline {
    /// Every message of the page: the plain ones and each thread's latest.
    pub fn messages_mut(&mut self) -> impl Iterator<Item = &mut Message> {
        self.entries.iter_mut().map(|entry| match entry {
            Entry::Message(message) | Entry::Thread { last: message, .. } => message,
        })
    }
}

/// Subject and text of the mail that tells a person they were mentioned
/// (G5 "in-app plus mail"). It names only the space and links its chat:
/// never the message, its author or other persons, so a mail stays
/// harmless when forwarded or read on a shared device.
#[must_use]
pub fn mention_mail(space: &str, link: &str) -> (String, String) {
    let space: String = space.chars().filter(|c| !c.is_control()).collect();
    (
        format!("Erwähnung im Chat: {space}"),
        format!(
            "Guten Tag,\n\nSie wurden im Chat des Raums „{space}“ erwähnt.\nZum Chat: {link}\n\nDiese Nachricht wurde automatisch erstellt."
        ),
    )
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "agent_tests.rs"]
mod agent_tests;
