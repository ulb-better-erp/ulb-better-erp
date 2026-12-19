//! Tokens per person and UTC day (CHT-09.7): charged in one statement, so
//! parallel requests of one person never exceed the daily limit together.

use ulb_bundle_ai_agent::settings::{day_number, tokens_left};

fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn today() -> i64 {
    day_number(laravel::now().timestamp().as_second())
}

/// Charges `tokens` to `user_id` for today and returns the tokens left
/// today. Atomic: the row is created or raised only while the total stays
/// within the limit.
///
/// # Errors
///
/// `429` when the charge would exceed the daily limit (nothing is
/// charged); a database error.
pub async fn charge(user_id: u64, tokens: u64) -> laravel::Result<u64> {
    let limit = to_i64(super::settings::load().await?.daily_tokens);
    let (day, add) = (today(), to_i64(tokens));
    let used: Option<i64> = laravel::db::query!(
        "INSERT INTO ai_agent_usage (user_id, day, tokens)
         SELECT {user_id}, {day}, {add} WHERE {add} <= {limit}
         ON CONFLICT (user_id, day) DO UPDATE SET tokens = ai_agent_usage.tokens + EXCLUDED.tokens
           WHERE ai_agent_usage.tokens + EXCLUDED.tokens <= {limit}
         RETURNING tokens"
    )
    .scalar()
    .await?;
    match used {
        Some(used) => Ok(tokens_left(
            u64::try_from(limit).unwrap_or(0),
            u64::try_from(used).unwrap_or(0),
        )),
        None => Err(laravel::abort_with(429, "Das Tageslimit an Tokens ist erreicht.")),
    }
}

/// Tokens `user_id` has left today.
///
/// # Errors
///
/// A database error.
pub async fn left(user_id: u64) -> laravel::Result<u64> {
    let limit = super::settings::load().await?.daily_tokens;
    let day = today();
    let used: Option<i64> =
        laravel::db::query!("SELECT tokens FROM ai_agent_usage WHERE user_id = {user_id} AND day = {day}")
            .scalar()
            .await?;
    Ok(tokens_left(limit, u64::try_from(used.unwrap_or(0)).unwrap_or(0)))
}

/// Records the tokens a provider reply really used: always added, because
/// they are spent already; the result is the tokens left today (zero when
/// the reply took more than was left, so the next request is refused).
///
/// # Errors
///
/// A database error.
pub async fn record(user_id: u64, tokens: u64) -> laravel::Result<u64> {
    let limit = super::settings::load().await?.daily_tokens;
    let (day, add) = (today(), to_i64(tokens));
    let used: Option<i64> = laravel::db::query!(
        "INSERT INTO ai_agent_usage (user_id, day, tokens) VALUES ({user_id}, {day}, {add})
         ON CONFLICT (user_id, day) DO UPDATE SET tokens = LEAST(ai_agent_usage.tokens + EXCLUDED.tokens, 9000000000000000000)
         RETURNING tokens"
    )
    .scalar()
    .await?;
    Ok(tokens_left(limit, u64::try_from(used.unwrap_or(0)).unwrap_or(0)))
}
