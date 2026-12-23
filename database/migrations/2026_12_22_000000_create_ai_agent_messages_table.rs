//! The private conversation with the agent (#855, slice 4c, CHT-09.2,
//! `okf/architecture/ai-agent-answering.md`): one person's messages and the
//! agent's answers to them. Only the owner reads or writes a row; a person
//! may delete their own. The claim index keeps one answer per message.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_agent_messages", |table| {
            table.id();
            table.foreign_id("user_id").references("users").restrict_on_delete();
            table.boolean("from_agent").default(false);
            table.text("body");
            table.timestamps();
        })
        .await?;
    tx.query("CREATE INDEX ai_agent_messages_by_person ON ai_agent_messages (user_id, id)")
        .statement()
        .await?;
    tx.query(
        "CREATE UNIQUE INDEX ai_agent_turns_one_claim_per_private_message \
         ON ai_agent_turns (((detail->>'private_message')::bigint)) WHERE kind = 'turn.claimed_private'",
    )
    .statement()
    .await?;
    Ok(())
}
