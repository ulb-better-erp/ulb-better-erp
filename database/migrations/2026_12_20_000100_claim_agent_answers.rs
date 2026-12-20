//! One answer per mention (#825): the job claims a message by inserting its
//! `turn.claimed` row, and this partial unique index lets exactly one claim
//! through, however often or in parallel the job runs.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE UNIQUE INDEX ai_agent_turns_one_claim_per_message \
         ON ai_agent_turns (((detail->>'message')::bigint)) WHERE kind = 'turn.claimed'",
    )
    .statement()
    .await?;
    Ok(())
}
