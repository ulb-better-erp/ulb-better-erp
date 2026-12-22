//! The agent as a chat author (#825, CHT-09.1, bundle `ai-agent`,
//! `okf/architecture/ai-agent.md` "Answering"): a message of the agent has
//! no author account (`author_id` NULL, `agent` true) and names the person
//! whose request it answers (`on_behalf_of`). A person's message keeps its
//! author and is no agent message; the table's check holds both shapes.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE chat_messages \
         ALTER COLUMN author_id DROP NOT NULL, \
         ADD COLUMN agent boolean NOT NULL DEFAULT false, \
         ADD COLUMN on_behalf_of bigint REFERENCES users (id) ON DELETE RESTRICT, \
         ADD CONSTRAINT chat_messages_author_shape CHECK ( \
             (agent AND author_id IS NULL AND on_behalf_of IS NOT NULL) \
             OR (NOT agent AND author_id IS NOT NULL AND on_behalf_of IS NULL))",
    )
    .statement()
    .await?;
    Ok(())
}
