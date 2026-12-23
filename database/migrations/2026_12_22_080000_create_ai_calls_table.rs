//! The log of AI calls (CLS-03, #708, `okf/requirements/cls/CLS-03.md`):
//! one append-only row per call the platform sends to a model or refuses,
//! with the door it came through, the connection kind and model, the class
//! the model is cleared for, the highest class of the context and the
//! outcome. References only, never content. A new table, empty, append-only
//! like `bi_chat_turns`; `user_id` has no foreign key, the log outlives an
//! account. `bi_chat_turns` gets the class of each turn's output (empty for
//! the turns before).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_calls", |table| {
            table.id();
            table.big_integer("user_id");
            // `bi-chat`, `llm-test`, later `mcp` and `agent`
            table.string("door").length(16);
            // the connection kind, `llm-<name>`
            table.string("kind").length(40);
            table.string("model").length(100);
            table.string("cleared_up_to").length(2);
            table.string("context_class").length(2);
            // `allowed` or `refused`
            table.string("outcome").length(8);
            table.string("reason").length(255);
            table.timestamp("created_at");
            table.index(["user_id", "id"]);
        })
        .await?;
    for statement in [
        "CREATE FUNCTION ai_calls_append_only() RETURNS trigger LANGUAGE plpgsql AS $$ \
         BEGIN RAISE EXCEPTION 'ai_calls is append-only' USING ERRCODE = 'restrict_violation'; END $$",
        "CREATE TRIGGER ai_calls_no_change BEFORE UPDATE OR DELETE ON ai_calls \
         FOR EACH ROW EXECUTE FUNCTION ai_calls_append_only()",
        "CREATE TRIGGER ai_calls_no_truncate BEFORE TRUNCATE ON ai_calls \
         FOR EACH STATEMENT EXECUTE FUNCTION ai_calls_append_only()",
        "REVOKE UPDATE, DELETE, TRUNCATE ON ai_calls FROM ulb_runtime",
        "ALTER TABLE bi_chat_turns ADD COLUMN class varchar(2) NULL",
    ] {
        tx.query(statement).statement().await?;
    }
    Ok(())
}
