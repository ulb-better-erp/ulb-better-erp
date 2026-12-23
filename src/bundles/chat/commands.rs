//! The chat's commands: one implementation each for REST and MCP
//! (`okf/architecture/registry.md`). Every command takes the space from the
//! path, so the bundle's switch for that space decides; the space must be
//! visible to the caller (else `404`).

use laravel::model::create;
use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_chat::rules::{self, ChatError, MAX_PAGE, MAX_THREAD_PAGE};
use ulb_core::reference::RefId;

use super::{KEY, live, message_of, sees_authors, thread, timeline};
use crate::bundles::chat::ChatMessage;
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SameForReaders, SpaceOf, to_json};
use crate::spaces::require_visible;

fn id_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn limit_property(max: usize) -> Value {
    json!({ "type": "integer", "minimum": 1, "maximum": max, "description": "Entries per page, default 50" })
}

fn before_property() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": "Only entries placed before this message id (older page)" })
}

fn timeline_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "space_id": id_property(), "limit": limit_property(MAX_PAGE), "before": before_property() },
        "required": ["space_id"],
        "additionalProperties": false,
    })
}

fn thread_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space_id": id_property(),
            "artifact": { "type": "string", "description": "Artifact ID of the thread, such as WI-405" },
            "limit": limit_property(MAX_THREAD_PAGE),
            "before": before_property(),
        },
        "required": ["space_id", "artifact"],
        "additionalProperties": false,
    })
}

fn post_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space_id": id_property(),
            "body": { "type": "string", "minLength": 1, "maxLength": rules::MAX_BODY_CHARS },
            "thread": { "type": "string", "description": "Artifact ID: writes in that artifact's thread" },
            "mentions": {
                "type": "array",
                "items": { "type": "integer", "minimum": 1 },
                "maxItems": 50,
                "description": "Account ids of persons mentioned as @Name in the text (chat.members); each gets a \
                    notification",
            },
        },
        "required": ["space_id", "body"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "chat.timeline", method: Method::Get, path: "/api/spaces/{space_id}/chat", status: 200,
        description: "The space chat, newest entries last: messages and each thread as one block (artifact, count, \
            latest message) at the place of its latest message; `before` pages back. 404 if the caller may not see \
            the space.",
        input_schema: timeline_schema, run: show_timeline,
    }
}
inventory::submit! { CommandSpace { command: "chat.timeline", space: SpaceOf::Path } }
inventory::submit! {
    SameForReaders {
        command: "chat.timeline",
        reason: "the entries of the space's chat, which every reader of the space reads; authors only through \
            `org::persons_seen_by`",
    }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "chat.threads.show", method: Method::Get,
        path: "/api/spaces/{space_id}/chat/threads/{artifact}", status: 200,
        description: "The messages of one artifact's thread in a space, oldest first, the newest page; `before` \
            pages back. Readable by everyone who sees the space. 404 if the caller may not see the space.",
        input_schema: thread_schema, run: show_thread,
    }
}
inventory::submit! { CommandSpace { command: "chat.threads.show", space: SpaceOf::Path } }

inventory::submit! {
    Command {
        bundle: KEY, name: "chat.messages.store", method: Method::Post,
        path: "/api/spaces/{space_id}/chat/messages", status: 201,
        description: "Writes a message in the space chat, or with `thread` in an artifact's thread. Everyone who \
            sees the space writes; a thread needs an artifact the writer sees. Readers get it live; persons in \
            `mentions` (team members the writer sees, named as @Name in the text) get a notification.",
        input_schema: post_schema, run: store,
    }
}
inventory::submit! { CommandSpace { command: "chat.messages.store", space: SpaceOf::Path } }

#[derive(Deserialize)]
struct TimelineInput {
    space_id: u64,
    limit: Option<usize>,
    before: Option<u64>,
}

#[derive(Deserialize)]
struct ThreadInput {
    space_id: u64,
    artifact: String,
    limit: Option<usize>,
    before: Option<u64>,
}

#[derive(Deserialize)]
struct PostInput {
    space_id: u64,
    /// `None` when the REST middleware turned a blank text into null.
    body: Option<String>,
    thread: Option<String>,
    #[serde(default)]
    mentions: Vec<u64>,
}

/// `422` with the rule's German text.
fn rejected(error: &ChatError) -> laravel::Error {
    laravel::abort_with(422, error.to_string())
}

/// The thread's artifact if `user_id` sees it, else `404`: an unknown,
/// hidden and malformed ID answer alike (references).
async fn visible_artifact(user_id: u64, artifact: &str) -> laravel::Result<RefId> {
    let id = rules::check_thread(artifact).map_err(|_| crate::references::not_found())?;
    if crate::references::resolve_one(user_id, &id).await?.is_none() {
        return Err(crate::references::not_found());
    }
    Ok(id)
}

fn show_timeline(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: TimelineInput = call.input()?;
        let space = require_visible(call.user.id, input.space_id).await?;
        let mut page = timeline(space.id, rules::page_size(input.limit, MAX_PAGE), input.before).await?;
        let mut kept = Vec::with_capacity(page.entries.len());
        for entry in std::mem::take(&mut page.entries) {
            if let rules::Entry::Thread { artifact, .. } = &entry
                && super::kept_from_model(call.user.id, artifact).await?
            {
                continue;
            }
            kept.push(entry);
        }
        page.entries = kept;
        rules::hide_authors(
            page.messages_mut(),
            crate::org::own_person(call.user.id),
            sees_authors(call.user.id, &space).await?,
        );
        to_json(page)
    })
}

fn show_thread(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ThreadInput = call.input()?;
        let space = require_visible(call.user.id, input.space_id).await?;
        // A thread belongs to the space: who sees the space reads it, as the
        // block in the timeline and the broadcast show it to them anyway.
        let artifact = rules::check_thread(&input.artifact)
            .map_err(|_| crate::references::not_found())?
            .to_string();
        if super::kept_from_model(call.user.id, &artifact).await? {
            return Err(crate::references::not_found());
        }
        let limit = rules::page_size(input.limit, MAX_THREAD_PAGE);
        let (mut messages, more) = thread(space.id, &artifact, limit, input.before).await?;
        rules::hide_authors(
            messages.iter_mut(),
            crate::org::own_person(call.user.id),
            sees_authors(call.user.id, &space).await?,
        );
        Ok(json!({ "artifact": artifact, "messages": to_json(messages)?, "more": more }))
    })
}

fn store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: PostInput = call.input()?;
        let space = require_visible(call.user.id, input.space_id).await?;
        let body = rules::check_body(input.body.as_deref().unwrap_or_default()).map_err(|error| rejected(&error))?;
        let thread = match input.thread.as_deref() {
            None => None,
            Some(artifact) => {
                rules::check_thread(artifact).map_err(|error| rejected(&error))?;
                Some(visible_artifact(call.user.id, artifact).await?.to_string())
            }
        };
        let mentioned = super::mentions::checked(call.user.id, &space, &input.mentions, &body).await?;
        let row = create!(ChatMessage {
            space_id: space.id,
            author_id: Some(call.user.id),
            thread: thread,
            body: body,
            agent: false,
            on_behalf_of: None::<u64>
        })
        .await?;
        super::mentions::notify(row.id, &space, &mentioned).await?;
        super::after_message(&row).await;
        let message = message_of(row, call.user.name.clone());
        live::publish(space.id, message.clone()).await;
        to_json(message)
    })
}
