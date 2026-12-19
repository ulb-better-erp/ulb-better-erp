//! The chat agent's tables (#823, CHT-09.5, CHT-09.7, bundle `ai-agent`,
//! `okf/architecture/ai-agent.md`). New tables, empty: the agent is off
//! until an admin saves its settings, never configured by a migration.
//! `ai_agent_turns` is append-only: a trigger refuses every UPDATE, DELETE
//! and TRUNCATE, and the runtime role holds only SELECT and INSERT on it
//! (`okf/ops/database-roles.md`). Accounts are disabled, never deleted
//! (#8), so the references to `users` restrict.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_agent_settings", |table| {
            // One row, id 1.
            table.id();
            table.string("name").length(32);
            table.boolean("enabled").default(false);
            table.string("provider").length(64);
            table.string("model").length(128);
            table.text("instructions");
            table.jsonb("allow_list");
            table.big_integer("daily_tokens");
            table.foreign_id("updated_by").references("users").restrict_on_delete();
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("ai_agent_usage", |table| {
            table.id();
            table.foreign_id("user_id").references("users").restrict_on_delete();
            // UTC day number (days since 1970-01-01).
            table.big_integer("day");
            table.big_integer("tokens");
            table.unique(["user_id", "day"]);
        })
        .await?;
    tx.schema()
        .create("ai_agent_turns", |table| {
            table.id();
            table.foreign_id("user_id").references("users").restrict_on_delete();
            table.string("kind").length(64);
            table.jsonb("detail");
            table.big_integer("tokens").default(0);
            table.timestamp("created_at");
        })
        .await?;
    for statement in [
        "CREATE FUNCTION ai_agent_turns_append_only() RETURNS trigger LANGUAGE plpgsql AS $$ \
         BEGIN RAISE EXCEPTION 'ai_agent_turns is append-only' USING ERRCODE = 'restrict_violation'; END $$",
        "CREATE TRIGGER ai_agent_turns_no_change BEFORE UPDATE OR DELETE ON ai_agent_turns \
         FOR EACH ROW EXECUTE FUNCTION ai_agent_turns_append_only()",
        "CREATE TRIGGER ai_agent_turns_no_truncate BEFORE TRUNCATE ON ai_agent_turns \
         FOR EACH STATEMENT EXECUTE FUNCTION ai_agent_turns_append_only()",
        "REVOKE UPDATE, DELETE, TRUNCATE ON ai_agent_turns FROM ulb_runtime",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
