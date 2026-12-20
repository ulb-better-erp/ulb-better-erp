//! LLM providers of the BI platform (#415, BI-11, BI-15,
//! `okf/architecture/bi-platform.md`). New tables, empty: the admin
//! configures providers through a command.
//!
//! * `bi_llm_providers`: one OpenAI-compatible endpoint each, its models,
//!   the path of the file holding its API key (never the key) and its
//!   budgets.
//! * `bi_llm_usage`: tokens per provider, person and day, counted after
//!   each call and read before the next (budgets). `user_id` has no foreign
//!   key: usage outlives an account.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bi_llm_providers", |table| {
            table.id();
            table.string("name").length(24).unique();
            table.string("base_url").length(500);
            table.jsonb("models");
            table.string("default_model").length(100);
            table.string("key_file").length(500);
            table.big_integer("daily_tokens_per_person");
            table.big_integer("monthly_tokens");
            table.boolean("is_default");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("bi_llm_usage", |table| {
            table.id();
            table.string("provider").length(24);
            table.big_integer("user_id");
            table.date("day");
            table.big_integer("tokens");
            table.unique(["provider", "user_id", "day"]);
        })
        .await
}
