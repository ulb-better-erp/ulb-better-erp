//! The commands of the bundle `wiki`: one implementation each for REST and
//! MCP (`okf/architecture/registry.md`).

use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_files::{self as file_rules, MAX_API_BYTES, MAX_NAME_BYTES};
use ulb_bundle_wiki::{MAX_CONTENT, MAX_TITLE};

use super::links::{attach, item_pages, link, page_links, require_attach, unlink};
use super::{Edit, KEY, change, create_classed, page, wiki};
use crate::bundles::work_items::item_space;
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
    #[serde(default)]
    class: Option<String>,
    #[serde(default)]
    service: Option<String>,
}

inventory::submit! {
    Command {
        bundle: KEY, name: "wiki.store", method: Method::Post, path: "/api/spaces/{space_id}/wiki", status: 201,
        description: "Writes a new page into the wiki of a space. It is stored in the GitLab group wiki of the \
            space's team: the answer is `pending` until GitLab has the page. Needs wiki.edit on the space's team; \
            422 while the team is not linked to a GitLab group, 409 for a title the wiki has already.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "space_id": id_property(),
                "title": title_property(),
                "content": content_property(),
                "class": crate::references::classes::class_property(),
                "service": crate::references::classes::service_property(),
            },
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
            create_classed(
                call.user.id,
                call.id("space_id")?,
                input.title.as_deref().unwrap_or_default(),
                &content,
                &crate::references::classes::Asked {
                    class: input.class.as_deref(),
                    service: input.service.as_deref(),
                },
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

// Links with work items and files of a page (#36, CHT-06) -------------------

fn page_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "space_id": id_property(), "page_id": id_property() },
        "required": ["space_id", "page_id"],
        "additionalProperties": false,
    })
}

fn link_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space_id": id_property(),
            "page_id": id_property(),
            "work_item_id": { "type": "integer", "minimum": 1, "description": "The number n of the work item WI-n" },
        },
        "required": ["space_id", "page_id", "work_item_id"],
        "additionalProperties": false,
    })
}

fn attach_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space_id": id_property(),
            "page_id": id_property(),
            "name": { "type": "string", "minLength": 1, "maxLength": MAX_NAME_BYTES },
            "content": {
                "type": "string",
                "contentEncoding": "base64",
                "description": format!("The file's bytes as standard base64, at most {MAX_API_BYTES} bytes decoded"),
            },
        },
        "required": ["space_id", "page_id", "name", "content"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "wiki.links.index", method: Method::Get,
        path: "/api/spaces/{space_id}/wiki/{page_id}/links", status: 200,
        description: "What a wiki page shows beside its text: the work items of the space's team it is linked with, \
            each with its own files, and the page's own files (null while files are off in the space). One level \
            deep: files of other pages linked to the same work items are not listed. 404 if the caller may not see \
            the space or the page lies in another space.",
        input_schema: page_schema, run: links_index,
    }
}
inventory::submit! { CommandSpace { command: "wiki.links.index", space: SpaceOf::Path } }
inventory::submit! {
    ShowsNoPersons {
        command: "wiki.links.index",
        reason: "work item numbers, titles and states, file names, sizes and times; no uploader (#36)",
    }
}

fn links_index(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(page_links(&call.user, call.id("space_id")?, call.id("page_id")?).await?) })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "wiki.links.store", method: Method::Post,
        path: "/api/spaces/{space_id}/wiki/{page_id}/links", status: 201,
        description: "Links a wiki page with a work item of the space's team, both ways: the work item lists the \
            page, the page lists the work item, and each shows the other's own files. Linking twice changes \
            nothing. Needs wiki.edit on the space's team; 422 for a work item of another team, 409 while work \
            items are off in the space or at 50 links. Answers the page's links.",
        input_schema: link_schema, run: links_store,
    }
}
inventory::submit! { CommandSpace { command: "wiki.links.store", space: SpaceOf::Path } }

fn links_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        to_json(
            link(
                &call.user,
                call.id("space_id")?,
                call.id("page_id")?,
                call.id("work_item_id")?,
            )
            .await?,
        )
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "wiki.links.destroy", method: Method::Delete,
        path: "/api/spaces/{space_id}/wiki/{page_id}/links/{work_item_id}", status: 200,
        description: "Removes the link of a wiki page with a work item; no file is deleted. Needs wiki.edit on the \
            space's team. Answers the page's links.",
        input_schema: link_schema, run: links_destroy,
    }
}
inventory::submit! { CommandSpace { command: "wiki.links.destroy", space: SpaceOf::Path } }

fn links_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        to_json(
            unlink(
                &call.user,
                call.id("space_id")?,
                call.id("page_id")?,
                call.id("work_item_id")?,
            )
            .await?,
        )
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "wiki.files.store", method: Method::Post,
        path: "/api/spaces/{space_id}/wiki/{page_id}/files", status: 201,
        description: "Attaches a file to a wiki page: name and content as base64 (at most 1 MiB). It is stored in \
            the page's space with origin wiki and shows on the work items linked with the page. Needs files.upload \
            on the space's team; 409 while files are off in the space.",
        input_schema: attach_schema, run: files_store,
    }
}
inventory::submit! { CommandSpace { command: "wiki.files.store", space: SpaceOf::Path } }

#[derive(Debug, Deserialize)]
struct AttachInput {
    name: String,
    content: String,
}

fn files_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let (space_id, page_id) = (call.id("space_id")?, call.id("page_id")?);
        // Space, page and right come first: nothing about the content is
        // told to who may not attach.
        require_attach(&call.user, space_id, page_id).await?;
        let input: AttachInput = call.input()?;
        let bytes = file_rules::decode(&input.content).map_err(|error| {
            let status = if matches!(error, file_rules::FileError::TooLargeForApi) {
                413
            } else {
                422
            };
            laravel::abort_with(status, error.to_string())
        })?;
        to_json(attach(&call.user, space_id, page_id, &input.name, bytes).await?)
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "wiki.item_pages", method: Method::Get, path: "/api/work-items/{item_id}/wiki",
        status: 200,
        description: "The wiki pages linked with a work item, by title, each with its own files: pages of the wiki \
            of the space of the work item's team. 404 if the caller may not see the work item.",
        input_schema: || json!({
            "type": "object",
            "properties": { "item_id": id_property() },
            "required": ["item_id"],
            "additionalProperties": false,
        }),
        run: item_pages_index,
    }
}
inventory::submit! { CommandSpace { command: "wiki.item_pages", space: SpaceOf::Object(item_space) } }
inventory::submit! {
    ShowsNoPersons {
        command: "wiki.item_pages",
        reason: "page titles and file names, sizes and times of a work item's wiki pages; no uploader (#36)",
    }
}

fn item_pages_index(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "pages": item_pages(&call.user, call.id("item_id")?).await? })) })
}
