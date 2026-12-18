//! Atomic failure limits (#599): a count is taken before the work, so
//! parallel requests cannot all pass a read-only check together.
//!
//! [`reserve`] counts one attempt against every limit. A request that fails
//! keeps its [`Reservation`]; one that succeeds gives it back
//! ([`Reservation::give_back`]) or clears the counter ([`clear`]).
//!
//! The windows are fixed: a window is `now / span`, so an attacker can use
//! up the limit at the end of one window and again at the start of the next,
//! up to twice the maximum across the boundary. This is accepted (#599).

use laravel::cache;
use laravel::rate_limit::Limit;
use laravel::time::ToSpan;

/// The cache key of the counter of `key` in the window `now` falls in, and
/// the milliseconds until that window ends.
fn counter(key: &str, limit: Limit) -> (String, u64) {
    let millis = limit.millis();
    let now = u64::try_from(laravel::now().timestamp().as_millisecond()).unwrap_or(0);
    let window = now / millis;
    (format!("limits:{key}:{window}"), millis - now % millis)
}

/// The counters taken by one [`reserve`].
#[derive(Debug)]
#[must_use = "a reservation is the counted attempt; drop it to keep it, or give it back"]
pub struct Reservation {
    taken: Vec<(String, String)>,
}

/// Takes one count back, if the counter still exists, never below zero.
async fn release(cache_key: &str) -> laravel::Result<()> {
    if let Some(count) = cache::decrement(cache_key, 1).await?
        && count < 0
    {
        cache::increment(cache_key, 1).await?;
    }
    Ok(())
}

impl Reservation {
    /// Gives back every count, such as after a success.
    ///
    /// # Errors
    ///
    /// A cache error.
    pub async fn give_back(self) -> laravel::Result<()> {
        for (_, cache_key) in &self.taken {
            release(cache_key).await?;
        }
        Ok(())
    }

    /// Gives back every count except the one of the limit `keep`, which stays
    /// counted.
    ///
    /// # Errors
    ///
    /// A cache error.
    pub async fn give_back_except(self, keep: &str) -> laravel::Result<()> {
        for (key, cache_key) in &self.taken {
            if key != keep {
                release(cache_key).await?;
            }
        }
        Ok(())
    }
}

/// Counts one attempt against each limit, in order, before the work.
///
/// When one is over its maximum the count is taken back, as are the ones
/// already taken by this call, and the answer is `429` with `Retry-After`
/// set to the seconds until that window ends.
///
/// # Errors
///
/// The `429`, or a cache error.
pub async fn reserve(limits: &[(String, Limit)]) -> laravel::Result<Reservation> {
    let mut reservation = Reservation { taken: Vec::new() };
    for (key, limit) in limits {
        let (cache_key, remaining) = counter(key, *limit);
        let count = cache::increment_or_add(
            &cache_key,
            1,
            i64::try_from(limit.millis()).unwrap_or(i64::MAX).milliseconds(),
        )
        .await?;
        if count > i64::from(limit.max()) {
            release(&cache_key).await?;
            reservation.give_back().await?;
            let seconds = remaining.div_ceil(1_000).max(1);
            return Err(laravel::abort(429).with_header(laravel::http::header::RETRY_AFTER, seconds.to_string()));
        }
        reservation.taken.push((key.clone(), cache_key));
    }
    Ok(reservation)
}

/// Forgets the counter of `key` in the current window, such as after a
/// success.
///
/// # Errors
///
/// A cache error.
pub async fn clear(key: &str, limit: Limit) -> laravel::Result<()> {
    cache::forget(&counter(key, limit).0).await?;
    Ok(())
}
