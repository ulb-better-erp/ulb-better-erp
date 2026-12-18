//! The second factor of zone V3: a time-based one-time password (RFC 6238,
//! `ulb_core::zone::verify`), asked once per session. An operator enrols a
//! person with `zone:second-factor`; without an enrolment nobody passes.
//! The admission itself is the key `zones.v3.enter` (#158): without it the
//! page offers only signing out and takes no code, enrolled or not.

use laravel::crypt::Encrypted;
use laravel::db;
use laravel::model::{create, model, update};
use laravel::prelude::*;
use laravel::rate_limit::Limit;
use laravel::time::Timestamp;
use laravel::validation::{InvalidInput, ValidRequest};
use ulb_core::Zone;
use ulb_core::zone::{FactorError, Secret, verify};

use super::{ZONE, may_enter};
use crate::http::limits;
use crate::models::User;
use crate::registry::Views;

/// Session key holding the ID of the person who passed the second factor.
pub const SESSION_KEY: &str = "zone_v3.factor_user";

/// Message for a wrong, expired, reused or malformed code: one text for all.
pub const WRONG: &str = "Der Code stimmt nicht oder ist abgelaufen.";

/// One person's enrolled second factor; in zone V3 only.
#[model(table = "zone_second_factors")]
pub struct ZoneSecondFactor {
    pub id: u64,
    pub user_id: u64,
    /// The shared secret in Base32, encrypted with the application key.
    #[serde(skip)]
    pub secret: Encrypted<String>,
    /// The last time step used; a code of that step or before is refused.
    pub last_step: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

inventory::submit! {
    Views { bundle: "core", prefix: "/zone", routes, params: &[] }
}

/// The factor's page and form; none in zone N.
fn routes(route: &mut Router) {
    if ZONE == Zone::N {
        return;
    }
    route.middleware(laravel::auth::Authenticate).group(|route| {
        route.get("/second-factor", show);
        route.post("/second-factor", store);
    });
}

/// Enrols `user_id` with a new secret, replacing an earlier one, and
/// returns it once for the authenticator app.
///
/// # Errors
///
/// A database error.
pub async fn enrol(user_id: u64) -> laravel::Result<Secret> {
    let secret = Secret::from_bytes(laravel::str::random(32).as_bytes())
        .map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let base32 = secret.to_base32();
    match ZoneSecondFactor::first_where(ZoneSecondFactor::user_id.eq(user_id)).await? {
        Some(mut factor) => {
            update!(factor {
                secret: &base32,
                last_step: None::<u64>
            })
            .await?;
        }
        None => {
            create!(ZoneSecondFactor {
                user_id: user_id,
                secret: &base32,
                last_step: None::<u64>,
            })
            .await?;
        }
    }
    Ok(secret)
}

/// The page that asks for the code. `admitted` is false for a person
/// without the key `zones.v3.enter`, `enrolled` when an operator has not
/// enrolled them; in both cases they can only sign out. Whether an
/// enrolment exists is not shown to someone without the key.
async fn show(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Response> {
    let admitted = may_enter(user.id).await?;
    if admitted && session.get::<u64>(SESSION_KEY) == Some(user.id) {
        return Ok(Redirect::to("/").into_response());
    }
    let enrolled = admitted
        && ZoneSecondFactor::first_where(ZoneSecondFactor::user_id.eq(user.id))
            .await?
            .is_some();
    Ok(laravel::inertia::render(
        "zones/SecondFactor",
        laravel::inertia::props! { admitted => admitted, enrolled => enrolled },
    )
    .into_response())
}

#[laravel::input]
#[validate(authenticated)]
pub struct Code {
    #[validate(required)]
    code: String,
}

/// Failed codes per person: 5 a minute and 20 an hour (against guessing
/// six digits; one try in 10^6 for each of the three accepted steps).
fn throttles(user_id: u64) -> [(String, Limit); 2] {
    [
        (format!("zone-factor:minute:{user_id}"), Limit::per_minute(5)),
        (format!("zone-factor:hour:{user_id}"), Limit::per_hour(20)),
    ]
}

/// The answer to a wrong or reused code: back to the page with [`WRONG`].
/// The page is named, not taken from the `Referer`, so every refused code
/// gets the same answer.
fn refused() -> Redirect {
    Redirect::to("/zone/second-factor").with_errors(InvalidInput::new().with("code", WRONG))
}

/// Checks the code; on success the session holds the pass, under a new ID.
/// A person without the key `zones.v3.enter` gets `403` before any code is
/// looked at, so they cannot use up or probe the enrolled secret.
async fn store(
    Authenticated(user): Authenticated<User>,
    session: Session,
    form: ValidRequest<Code>,
) -> laravel::Result<Redirect> {
    laravel::abort_unless(may_enter(user.id).await?, 403)?;
    let throttles = throttles(user.id);
    // Counted before the code is looked at, so parallel guesses cannot all
    // pass together; a wrong code keeps its count.
    let reservation = limits::reserve(&throttles).await?;
    let factor = ZoneSecondFactor::first_where(ZoneSecondFactor::user_id.eq(user.id)).await?;
    let checked = match &factor {
        Some(factor) => Secret::from_base32(&factor.secret).and_then(|secret| {
            let now = u64::try_from(laravel::now().timestamp().as_second()).unwrap_or(0);
            verify(&secret, &form.code, now, factor.last_step)
        }),
        None => Err(FactorError::Wrong),
    };
    let (Some(factor), Ok(step)) = (factor, checked) else {
        return Ok(refused());
    };
    // One conditional update admits a code once, however many requests send
    // it at the same time.
    let (id, step, now) = (
        i64::try_from(factor.id).map_err(laravel::Error::from)?,
        i64::try_from(step).map_err(laravel::Error::from)?,
        laravel::now().timestamp(),
    );
    let used = db::query!(
        "UPDATE zone_second_factors SET last_step = {step}, updated_at = {now} \
         WHERE id = {id} AND (last_step IS NULL OR last_step < {step})"
    )
    .statement()
    .await?
    .rows_affected();
    if used != 1 {
        return Ok(refused());
    }
    for (key, limit) in &throttles {
        limits::clear(key, *limit).await?;
    }
    drop(reservation);
    session.regenerate()?;
    session.put(SESSION_KEY, user.id);
    Ok(Redirect::intended(crate::http::handlers::home::show, ()))
}
