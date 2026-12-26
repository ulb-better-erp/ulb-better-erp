//! The agent's proposals (#826, slice 5, CHT-09.4, `okf/architecture/
//! ai-agent-proposals.md`): a writing tool call stored as a card that a
//! person confirms or rejects. Expiry is never stored (24 hours after
//! `created_at`). Accounts are disabled, never deleted (#8), so the
//! references to `users` restrict.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_agent_proposals", |table| {
            table.id();
            // The person the agent asked for.
            table.foreign_id("user_id").references("users").restrict_on_delete();
            // The space of the conversation; empty in the private conversation.
            table.foreign_id("space_id").nullable().references("spaces").restrict_on_delete();
            table.string("command").length(128);
            table.jsonb("input");
            table.string("state").length(16).default("pending");
            table.foreign_id("decided_by").nullable().references("users").restrict_on_delete();
            table.timestamp("decided_at").nullable();
            // The HTTP status of the confirmed command.
            table.integer("status").nullable();
            table.timestamps();
        })
        .await?;
    for statement in [
        "CREATE INDEX ai_agent_proposals_by_person ON ai_agent_proposals (user_id, state)",
        "CREATE INDEX ai_agent_proposals_by_space ON ai_agent_proposals (space_id, id)",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
