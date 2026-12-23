//! MCP clients with a model (CLS-03.4-.8, #708,
//! `okf/requirements/cls/CLS-03.md`): the models an admin lists for AI
//! clients (each a connection kind `mcp-<model>`, starting at V1), and per
//! client its person, name, model and the hash of its token, shown once.
//! A revoked client keeps its row, so the log of AI calls still names it.
//! The log gets the client and the tool of each MCP call (empty before).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_client_models", |table| {
            table.id();
            table.string("model").length(28).unique();
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("ai_clients", |table| {
            table.id();
            table.foreign_id("user_id").references("users").restrict_on_delete();
            table.string("name").length(80);
            table.string("model").length(28);
            table.string("token_hash").length(64).unique();
            table.timestamp("revoked_at").nullable();
            table.timestamps();
            table.index(["user_id", "id"]);
        })
        .await?;
    for statement in [
        "ALTER TABLE ai_calls ADD COLUMN client_id bigint NULL",
        "ALTER TABLE ai_calls ADD COLUMN command varchar(80) NULL",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
