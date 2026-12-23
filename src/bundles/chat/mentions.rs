//! Mentions with `@` (#31, CHT-05): who a writer may mention in a space,
//! the in-app notification of each mentioned person, and their list of
//! mentions. A person is mentionable in a space when they are a member of
//! its team (so they read its chat) and the writer sees them (RCH-02,
//! `org::persons_seen_by`): whoever does not see the team's persons
//! mentions nobody. Each mention also goes out as a short mail when the
//! mail gateway is on and has SMTP (G5 [V] in-app plus mail).

use std::collections::BTreeSet;

use laravel::model::create;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ulb_bundle_chat::rules::{self, Message};

use super::{ChatMention, ChatMessage, KEY, messages, sees_authors};
use crate::models::User;
use crate::org::OrgUnitMember;
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, SameForReaders, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};
use crate::spaces::{Space, require_visible};

/// Mentions listed per call, newest first.
pub const MENTIONS_PAGE: u64 = 50;

/// The members of the space's team that `viewer_id` sees, as (id, name),
/// sorted by name; disabled accounts are left out.
///
/// # Errors
///
/// A database error.
pub async fn mentionable(viewer_id: u64, space: &Space) -> laravel::Result<Vec<(u64, String)>> {
    let members: BTreeSet<u64> = OrgUnitMember::query()
        .filter(OrgUnitMember::org_unit_id.eq(space.team_id))
        .get()
        .await?
        .into_iter()
        .map(|member| member.user_id)
        .collect();
    let seen = crate::org::persons_seen_by(viewer_id, &members).await?;
    if seen.is_empty() {
        return Ok(Vec::new());
    }
    let mut people: Vec<(u64, String)> = User::query()
        .filter(User::id.is_in(seen.into_iter().collect::<Vec<_>>()))
        .get()
        .await?
        .into_iter()
        .filter(|user| user.disabled_at.is_none())
        .map(|user| (user.id, user.name))
        .collect();
    people.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()).then(a.0.cmp(&b.0)));
    Ok(people)
}

/// Checks the mentions of a new message and returns the ids to notify
/// (`rules::check_mentions`, `422` with its text otherwise).
///
/// # Errors
///
/// `422`, or a database error.
pub async fn checked(writer: u64, space: &Space, ids: &[u64], body: &str) -> laravel::Result<Vec<u64>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let people = mentionable(writer, space).await?;
    rules::check_mentions(ids, writer, &people, body).map_err(|error| laravel::abort_with(422, error.to_string()))
}

/// Stores one notification per mentioned person and mails each of them
/// a notice (see [`mail`]).
///
/// # Errors
///
/// A database error.
pub async fn notify(message_id: u64, space: &Space, ids: &[u64]) -> laravel::Result<()> {
    let mut created = Vec::with_capacity(ids.len());
    for user_id in ids {
        let mention = create!(ChatMention {
            message_id: message_id,
            user_id: *user_id,
            read_at: None
        })
        .await?;
        created.push((mention.id, *user_id));
    }
    mail(space, &created).await
}

/// Records one mail per `(mention id, user id)` through the mail gateway,
/// an optional integration: nothing when the gateway is off or has no
/// SMTP, so no mail waits in the outbox for a sender that does not exist.
/// The mail names only the space (`rules::mention_mail`); the outbox key
/// `chat-mention-<id>` sends each mention at most once.
///
/// # Errors
///
/// A database error.
pub async fn mail(space: &Space, mentions: &[(u64, u64)]) -> laravel::Result<()> {
    // Mail is cleared up to V2: a V3 space sends no mail, not even its name.
    if mentions.is_empty() || crate::spaces::class_of(space) > crate::references::classes::MAIL {
        return Ok(());
    }
    let link = format!(
        "{}/chat/spaces/{}",
        laravel::config().app.url.trim_end_matches('/'),
        space.id
    );
    let (subject, text) = rules::mention_mail(&space.name, &link);
    let users = User::query()
        .filter(User::id.is_in(mentions.iter().map(|(_, user)| *user).collect::<Vec<_>>()))
        .get()
        .await?;
    for (mention, user_id) in mentions {
        if let Some(user) = users.iter().find(|user| user.id == *user_id) {
            crate::bundles::mail_gateway::notify(&format!("chat-mention-{mention}"), &user.email, &subject, &text)
                .await?;
        }
    }
    Ok(())
}

/// One mention as its person sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MentionView {
    /// The mention's id (for "mark read").
    pub id: u64,
    pub space_id: u64,
    pub space: String,
    /// The message, its author only if the reader sees the team's persons.
    pub message: Message,
    pub read: bool,
}

/// The newest mentions of `user_id`: only from spaces they still see and
/// where the chat is on; authors hidden per space as in the chat.
///
/// # Errors
///
/// A database error.
pub async fn mentions_of(user_id: u64) -> laravel::Result<Vec<MentionView>> {
    let rows = ChatMention::query()
        .filter(ChatMention::user_id.eq(user_id))
        .order_by(ChatMention::id.desc())
        .limit(MENTIONS_PAGE)
        .get()
        .await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let message_rows = ChatMessage::query()
        .filter(ChatMessage::id.is_in(rows.iter().map(|row| row.message_id).collect::<Vec<_>>()))
        .get()
        .await?;
    let spaces: Vec<Space> = crate::spaces::visible_spaces(user_id).await?;
    let switches = crate::registry::all_switches().await?;
    let mut sees: Vec<(u64, bool)> = Vec::new();
    let found = messages(message_rows.clone()).await?;
    let mut views = Vec::new();
    for row in rows {
        let Some(index) = found.iter().position(|message| message.id == row.message_id) else {
            continue;
        };
        let space_id = message_rows
            .iter()
            .find(|message| message.id == row.message_id)
            .map_or(0, |message| message.space_id);
        let Some(space) = spaces.iter().find(|space| space.id == space_id) else {
            continue;
        };
        if !ulb_core::registry::is_on(KEY, Some(space.id), &switches, &crate::registry::depends_on) {
            continue;
        }
        let shows = match sees.iter().find(|(id, _)| *id == space.id) {
            Some((_, shows)) => *shows,
            None => {
                let shows = sees_authors(user_id, space).await?;
                sees.push((space.id, shows));
                shows
            }
        };
        let mut message = found[index].clone();
        if let Some(artifact) = message.thread.as_deref()
            && super::kept_from_model(user_id, artifact).await?
        {
            continue;
        }
        rules::hide_authors(std::iter::once(&mut message), user_id, shows);
        views.push(MentionView {
            id: row.id,
            space_id: space.id,
            space: space.name.clone(),
            message,
            read: row.read_at.is_some(),
        });
    }
    Ok(views)
}

inventory::submit! {
    Command {
        bundle: KEY, name: "chat.members", method: Method::Get, path: "/api/spaces/{space_id}/chat/members",
        status: 200,
        description: "The persons the caller may mention with @ in the space's chat: members of its team the \
            caller sees (empty for who does not see the team's persons). 404 if the caller may not see the space.",
        input_schema: || json!({
            "type": "object",
            "properties": { "space_id": { "type": "integer", "minimum": 1 } },
            "required": ["space_id"],
            "additionalProperties": false,
        }),
        run: members,
    }
}
inventory::submit! { CommandSpace { command: "chat.members", space: SpaceOf::Path } }
inventory::submit! {
    SameForReaders {
        command: "chat.members",
        reason: "persons only through `org::persons_seen_by`: empty once persons are hidden",
    }
}
inventory::submit! {
    ShowsNoPersons {
        command: "chat.members",
        reason: "persons only to who sees the team's persons (tests/chat_mentions.rs \
            `only_who_sees_the_team_mentions_and_is_offered_persons`)",
    }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "chat.mentions.index", method: Method::Get, path: "/api/chat/mentions", status: 200,
        description: "The caller's newest 50 mentions in chats (CHT-05), newest first: space, message and whether \
            it was marked read. Only from spaces the caller still sees and where the chat is on.",
        input_schema: || json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        run: index,
    }
}
inventory::submit! { CommandSpace { command: "chat.mentions.index", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons {
        command: "chat.mentions.index",
        reason: "authors only to who sees the team's persons (tests/chat_mentions.rs \
            `a_mention_hides_its_author_from_who_does_not_see_the_team`)",
    }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "chat.mentions.read", method: Method::Post, path: "/api/chat/mentions/{mention_id}/read",
        status: 200,
        description: "Marks one of the caller's mentions read. 404 for a mention of someone else.",
        input_schema: || json!({
            "type": "object",
            "properties": { "mention_id": { "type": "integer", "minimum": 1 } },
            "required": ["mention_id"],
            "additionalProperties": false,
        }),
        run: read,
    }
}
inventory::submit! { CommandSpace { command: "chat.mentions.read", space: SpaceOf::Object(mention_space) } }

#[derive(Deserialize)]
struct SpaceInput {
    space_id: u64,
}

fn members(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: SpaceInput = call.input()?;
        let space = require_visible(call.user.id, input.space_id).await?;
        let people = mentionable(call.user.id, &space).await?;
        Ok(Value::Array(
            people
                .into_iter()
                .map(|(id, name)| json!({ "id": id, "name": name }))
                .collect(),
        ))
    })
}

fn index(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(mentions_of(call.user.id).await?) })
}

/// The caller's own mention and its message's space; `404` for anything
/// else, so nobody learns which mentions exist.
async fn own_mention(call: &Call) -> laravel::Result<(ChatMention, u64)> {
    let id = call.id("mention_id")?;
    let mention: Option<ChatMention> = ChatMention::find(id).await?;
    let mention = mention
        .filter(|mention| mention.user_id == call.user.id)
        .ok_or_else(|| laravel::abort(404))?;
    let message: Option<ChatMessage> = ChatMessage::find(mention.message_id).await?;
    let space_id = message.ok_or_else(|| laravel::abort(404))?.space_id;
    require_visible(call.user.id, space_id).await?;
    Ok((mention, space_id))
}

fn mention_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move { Ok(Some(own_mention(call).await?.1)) })
}

fn read(call: Call) -> CommandFuture {
    Box::pin(async move {
        let (mut mention, _) = own_mention(&call).await?;
        if mention.read_at.is_none() {
            laravel::model::update!(mention {
                read_at: Some(laravel::now())
            })
            .await?;
        }
        Ok(json!({ "id": mention.id, "read": true }))
    })
}
