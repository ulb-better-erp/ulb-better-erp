//! The commands of the bundle `wiki`: one implementation each for REST and
//! MCP (`okf/architecture/registry.md`).

use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_wiki::{MAX_CONTENT, MAX_TITLE};

use super::{Edit, KEY, change, create, page, wiki};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, to_json};

fn id_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn title_property() -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": MAX_TITLE, "description": "`/` files the page in a directory" })
}

fn content_property() -> Value {
    json!({ "type": "string", "maxLength": MAX_CONTENT, "description": format!("Markdown, at most {MAX_CONTENT} bytes") })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "wiki.index", method: Method::Get, path: "/api/spaces/{space_id}/wiki", status: 200,
        description: "The wiki of a space: where it lives in GitLab (the group wiki of the space's team; none \
            while the team is not linked), whether the caller may edit it, and its pages by title with their sync \
            state. 404 if the caller may not see the space.",
        input_schema: || json!({
            "type": "object",
            "properties": { "space_id": id_property() },
            "required": ["space_id"],
            "additionalProperties": false,
        }),
        run: index,
    }
}
inventory::submit! { CommandSpace { command: "wiki.index", space: SpaceOf::Path } }
inventory::submit! {
    ShowsNoPersons {
        command: "wiki.index",
        reason: "page titles, slugs and sync states of a space's wiki, no persons (#35)",
    }
}

fn index(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(wiki(call.user.id, call.id("space_id")?).await?) })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "wiki.show", method: Method::Get, path: "/api/spaces/{space_id}/wiki/{page_id}",
        status: 200,
        description: "One page of a space's wiki with its text, its version (needed to change it) and its link to \
            GitLab. 404 if the caller may not see the space or the page lies in another space.",
        input_schema: || json!({
            "type": "object",
            "properties": { "space_id": id_property(), "page_id": id_property() },
            "required": ["space_id", "page_id"],
            "additionalProperties": false,
        }),
        run: show,
    }
}
inventory::submit! { CommandSpace { command: "wiki.show", space: SpaceOf::Path } }
inventory::submit! {
    ShowsNoPersons {
        command: "wiki.show",
        reason: "one wiki page: title and text as the team wrote them, no persons of the platform (#35)",
    }
}

fn show(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(page(call.user.id, call.id("space_id")?, call.id("page_id")?).await?) })
}

#[derive(Debug, Deserialize)]
struct StoreInput {
    /// A blank title arrives as `null` (empty strings become null).
    title: Option<String>,
    content: Option<String>,
}

inventory::submit! {
    Command {
        bundle: KEY, name: "wiki.store", method: Method::Post, path: "/api/spaces/{space_id}/wiki", status: 201,
        description: "Writes a new page into the wiki of a space. It is stored in the GitLab group wiki of the \
            space's team: the answer is `pending` until GitLab has the page. Needs wiki.edit on the space's team; \
            422 while the team is not linked to a GitLab group, 409 for a title the wiki has already.",
        input_schema: || json!({
            "type": "object",
            "properties": { "space_id": id_property(), "title": title_property(), "content": content_property() },
            "required": ["space_id", "title"],
            "additionalProperties": false,
        }),
        run: store,
    }
}
inventory::submit! { CommandSpace { command: "wiki.store", space: SpaceOf::Path } }

fn store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: StoreInput = call.input()?;
        let content = input.content.unwrap_or_default();
        to_json(
            create(
                call.user.id,
                call.id("space_id")?,
                input.title.as_deref().unwrap_or_default(),
                &content,
            )
            .await?,
        )
    })
}

#[derive(Debug, Deserialize)]
struct UpdateInput {
    title: Option<String>,
    content: Option<String>,
    version: u64,
}

inventory::submit! {
    Command {
        bundle: KEY, name: "wiki.update", method: Method::Patch, path: "/api/spaces/{space_id}/wiki/{page_id}",
        status: 202,
        description: "Changes the title or text of a wiki page, based on the version the caller read. Accepted: \
            the page is `pending` until GitLab took the change. 409 when the page changed since that version (read \
            it again), when it is not in GitLab yet, or when the new title is taken. Needs wiki.edit on the \
            space's team.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "space_id": id_property(),
                "page_id": id_property(),
                "title": title_property(),
                "content": content_property(),
                "version": id_property(),
            },
            "required": ["space_id", "page_id", "version"],
            "additionalProperties": false,
        }),
        run: update,
    }
}
inventory::submit! { CommandSpace { command: "wiki.update", space: SpaceOf::Path } }

fn update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: UpdateInput = call.input()?;
        let edit = Edit {
            title: input.title,
            // An emptied text arrives as `null`: the page is emptied.
            content: call
                .input
                .get("content")
                .is_some()
                .then(|| input.content.unwrap_or_default()),
            version: input.version,
        };
        to_json(change(call.user.id, call.id("space_id")?, call.id("page_id")?, edit).await?)
    })
}
