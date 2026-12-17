//! The category of a ticket (#47, TKT-05.4, TKT-07): the team picks one of
//! the central catalog of bundle sla-workflows; its SLA sets the ticket's
//! SLA deadline (counted from the ticket's arrival) and its flow is the
//! workflow the ticket starts on. A deadline set by hand keeps winning; a
//! flow that started keeps its workflow.

use laravel::model::update;
use serde::Deserialize;
use serde_json::{Value, json};

use super::commands::ticket_space;
use super::handling::{set_sla_deadline, team_ticket};
use super::{KEY, Role, Ticket};
use crate::bundles::sla_workflows;
use crate::bundles::workflows::{ChooseFuture, WorkflowChooser};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceOf};

fn category_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "ticket_id": { "type": "integer", "minimum": 1 },
            "category_id": {
                "type": ["integer", "null"],
                "minimum": 1,
                "description": "A category of sla_workflows.categories.index; null takes it and its SLA deadline away",
            },
        },
        "required": ["ticket_id", "category_id"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.category.update", method: Method::Put, path: "/api/tickets/{ticket_id}/category",
        status: 200,
        description: "Sets a ticket's category from the central catalog: its SLA sets the ticket's SLA deadline, \
            counted from the ticket's arrival (a deadline set by hand keeps winning), and its flow is the workflow \
            the ticket starts on. null takes both away. Only the service team (403 for the requester); 404 for \
            everyone else; 422 for an unknown category.",
        input_schema: category_schema, run: update_category,
    }
}
inventory::submit! { CommandSpace { command: "tickets.category.update", space: SpaceOf::Object(ticket_space) } }

inventory::submit! {
    WorkflowChooser { prefix: "TK", bundle: KEY, choose }
}

/// The flow of a ticket that has not started: the one its category names.
fn choose(number: u64) -> ChooseFuture {
    Box::pin(async move {
        match Ticket::find(number).await?.and_then(|ticket| ticket.category_id) {
            Some(category) => sla_workflows::workflow_of(category).await,
            None => Ok(None),
        }
    })
}

/// The category of `ticket` as the team's view shows it: id, name and SLA
/// text, or null.
pub(super) async fn view(ticket: &Ticket) -> laravel::Result<Value> {
    let Some(id) = ticket.category_id else {
        return Ok(Value::Null);
    };
    Ok(match sla_workflows::find(id).await? {
        Some(category) => json!({ "id": category.id, "name": category.name, "sla_text": category.sla_text }),
        None => Value::Null,
    })
}

#[derive(Deserialize)]
struct CategoryInput {
    ticket_id: u64,
    category_id: Option<u64>,
}

fn update_category(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: CategoryInput = call.input()?;
        let mut ticket = team_ticket(call.user.id, input.ticket_id).await?;
        let due = match input.category_id {
            Some(id) => Some(
                sla_workflows::deadline(id, ticket.created_at)
                    .await?
                    .ok_or_else(|| laravel::abort_with(422, format!("category {id} does not exist")))?,
            ),
            None => None,
        };
        update!(ticket {
            category_id: input.category_id
        })
        .await?;
        let ticket = set_sla_deadline(ticket.id, due).await?;
        super::detail(call.user.id, &ticket, Role::Team).await
    })
}
