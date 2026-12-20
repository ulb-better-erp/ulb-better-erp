//! The audit of the BI chat (#416, BI-15, `okf/architecture/bi-platform.md`).
//! A new table, empty, append-only like `artifact_events`: a trigger refuses
//! UPDATE, DELETE and TRUNCATE and the runtime role holds only SELECT and
//! INSERT. `user_id` has no foreign key: the audit outlives an account.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bi_chat_turns", |table| {
            table.id();
            table.big_integer("user_id");
            table.text("question");
            table.string("provider").length(24);
            table.string("model").length(100);
            // [{tool, status}]
            table.jsonb("tool_calls");
            table.boolean("proposed");
            table.big_integer("steps");
            table.big_integer("tokens");
            // empty, `steps` or `repairs`
            table.string("stopped").length(16);
            table.timestamp("created_at");
            table.index(["user_id", "id"]);
        })
        .await?;
    for statement in [
        "CREATE FUNCTION bi_chat_turns_append_only() RETURNS trigger LANGUAGE plpgsql AS $$ \
         BEGIN RAISE EXCEPTION 'bi_chat_turns is append-only' USING ERRCODE = 'restrict_violation'; END $$",
        "CREATE TRIGGER bi_chat_turns_no_change BEFORE UPDATE OR DELETE ON bi_chat_turns \
         FOR EACH ROW EXECUTE FUNCTION bi_chat_turns_append_only()",
        "CREATE TRIGGER bi_chat_turns_no_truncate BEFORE TRUNCATE ON bi_chat_turns \
         FOR EACH STATEMENT EXECUTE FUNCTION bi_chat_turns_append_only()",
        "REVOKE UPDATE, DELETE, TRUNCATE ON bi_chat_turns FROM ulb_runtime",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
