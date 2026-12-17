//! The bundle's pages: the cards of a space's work items
//! `/work-items/spaces/{space_id}` (a click shows the short info, WI-01) and
//! the full page of one work item `/work-items/{item_id}` (WI-08). They
//! read with the same functions as the commands.

use std::collections::BTreeMap;

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_files::MAX_API_BYTES;
use ulb_bundle_work_items::links::LinkKind;
use ulb_bundle_work_items::{self as rules, Panel};

use super::commands::item_space;
use super::{KEY, files_of, visible_space};
use crate::bundles::gitlab_sync::delivery::delivery_of;
use crate::bundles::gitlab_sync::items::{ItemView, PREFIX, visible_item};
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::models::User;
use crate::registry::{SpaceOf, ViewParam, Views};
use crate::spaces::SpaceSlot;
use crate::spaces::require_visible;

inventory::submit! {
    SpaceSlot { slot: ulb_core::space::Slot::Items, bundle: KEY, path: "/work-items/spaces/{space_id}" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/work-items",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/spaces/{space_id}", cards);
                route.get("/{item_id}", show);
            });
        },
        params: &[ViewParam { name: "item_id", space: SpaceOf::Object(item_space) }],
    }
}

fn id_param(params: &BTreeMap<String, String>, name: &str) -> laravel::Result<u64> {
    params.get(name).and_then(|raw| raw.parse().ok()).or_abort(404)
}

/// A work item as its card and short info show it.
fn card(item: WorkItem) -> Value {
    let label = rules::state_label(&item.state);
    let mut value = json!(ItemView::from(item));
    value["state_label"] = json!(label);
    value
}

/// `GET /work-items/spaces/{space_id}`: the work items of the space's team
/// as cards, newest first; `404` for who does not see the space.
async fn cards(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
) -> laravel::Result<Page> {
    let space = require_visible(user.id, id_param(&params, "space_id")?).await?;
    let rows = WorkItem::query()
        .filter(WorkItem::org_unit_id.eq(space.team_id))
        .order_by(WorkItem::id.desc())
        .limit(rules::CARDS)
        .get()
        .await?;
    // A flagged or deleted work item is no card for this viewer (#591).
    let rows = crate::v4_flags::retain_visible(user.id, "WI", rows, |item| item.id).await?;
    let blocked = super::links::blocked_among(&rows.iter().map(|item| item.id).collect::<Vec<_>>()).await?;
    let items: Vec<Value> = rows
        .into_iter()
        .map(|item| {
            let is_blocked = blocked.contains(&item.id);
            let mut value = card(item);
            value["blocked"] = json!(is_blocked);
            value
        })
        .collect();
    Ok(inertia::render(
        "work-items/Index",
        props! {
            space => json!({ "id": space.id, "name": space.name }),
            items => items,
            org_unit => format!("ORG-{}", space.team_id),
        },
    ))
}

/// `GET /work-items/{item_id}`: thread, details, GitLab and files side by
/// side; `404` unless the caller sees the work item.
async fn show(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
) -> laravel::Result<Page> {
    let item = visible_item(&user, id_param(&params, "item_id")?).await?;
    let space = visible_space(user.id, &item).await?;
    let delivery = delivery_of(&item).await?;
    let chat_on = match &space {
        Some(space) => super::is_on_in(crate::bundles::chat::KEY, space.id).await?,
        None => false,
    };
    // Files: the list, or why there is none (no space, files off).
    let (files, files_refused) = match files_of(user.id, &item).await {
        Ok(files) => (Some(files), None),
        Err(error) if error.status() == 409 => (None, Some(error.to_string())),
        Err(error) => return Err(error),
    };
    let may_attach = match (&space, &files) {
        (Some(space), Some(_)) => crate::bundles::files::require_upload(user.id, space).await.is_ok(),
        _ => false,
    };
    // The wiki pages linked with the work item and their files (#36), while
    // the wiki is on in the team's space.
    let wiki_on = match &space {
        Some(space) => super::is_on_in(crate::bundles::wiki::KEY, space.id).await?,
        None => false,
    };
    let wiki = if wiki_on {
        Some(crate::bundles::wiki::links::pages_of(&user, &item).await?)
    } else {
        None
    };
    let links = super::links::links_of(&user, &item).await?;
    let measure = super::measures::measure_of(&user, &item).await?;
    // Other artifacts linked to it, such as the ticket it was made from (WI-06).
    let linked = crate::references::links_of(user.id, &format!("{PREFIX}-{}", item.id))
        .await?
        .map(|(_, links)| links)
        .unwrap_or_default();
    let checklist = super::checklists::of_work_item(&user, item.id).await?;
    let flow = super::flow::flow_of(item.id).await?;
    let panels: Vec<&str> = Panel::ALL.iter().map(|panel| panel.key()).collect();
    let space_json = space
        .as_ref()
        .map(|space| json!({ "id": space.id, "name": space.name }));
    // The chat column shows the space chat; the page's own thread panel
    // shows the work item's thread there (CHT-04).
    let chat = space
        .as_ref()
        .filter(|_| chat_on)
        .map(|space| json!({ "space_id": space.id }));
    Ok(inertia::render(
        "work-items/Show",
        props! {
            item => card(item.clone()),
            org_unit => format!("ORG-{}", item.org_unit_id),
            space => space_json,
            thread => chat_on,
            delivery => delivery,
            files => files,
            files_refused => files_refused,
            may_attach => may_attach,
            max_upload => MAX_API_BYTES,
            panels => panels,
            links => links,
            measure => measure,
            linked => linked,
            checklist => checklist,
            flow => flow,
            link_kinds => LinkKind::ALL.iter().map(|kind| kind.key()).collect::<Vec<_>>(),
            chat => chat,
            wiki => wiki,
        },
    ))
}
