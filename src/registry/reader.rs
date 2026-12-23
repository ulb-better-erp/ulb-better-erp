//! Zone N's side of the read-only account of zone V3 (#159, design point 3
//! of `okf/architecture/zones.md`): an operator issues a token for a
//! technical account with `zone:reader-token`; the account reaches the
//! commands and MCP with `Authorization: Bearer <token>` and runs `GET`
//! commands only (`ulb_core::zone::reader::may_run`, checked in
//! `registry::execute` for both doors). Personal and scoped tokens of other
//! integrations follow with #89. It lives in the registry, not in
//! `src/zones/`: that folder is mutated in the V3 build, and this code runs
//! in zone N.

use laravel::auth::{Authenticate, RequestGuard};
use laravel::console::{Console, command};
use laravel::container::singleton;
use laravel::http::{Next, Request, Response, middleware};
use laravel::model::{create, model, update};
use laravel::time::Timestamp;
use ulb_core::zone::reader::{TOKEN_LENGTH, is_token, token_hash};
use ulb_core::{Classified, InformationClass, Zone};

use crate::identity::account::{AccountKind, normalize_email};
use crate::models::User;
use crate::outbox::connections::ai_clients;
use crate::zones::ZONE;

/// The hash of a technical account's token; one per account.
#[model(table = "zone_reader_tokens")]
pub struct ZoneReaderToken {
    pub id: u64,
    pub user_id: u64,
    /// SHA-256 of the token, hex; the token itself is shown once.
    #[serde(skip)]
    pub token_hash: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A credential of zone N's API, internal [D].
impl Classified for ZoneReaderToken {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Finds the technical account of a bearer token. Only accounts of kind
/// technical that are not disabled; anything else is a guest (`401`).
#[singleton]
pub struct ReaderTokens;

impl RequestGuard for ReaderTokens {
    type User = User;

    async fn user(&self, request: &Request) -> laravel::Result<Option<User>> {
        let Some(token) = request.bearer_token().filter(|token| is_token(token)) else {
            return Ok(None);
        };
        let Some(row) = ZoneReaderToken::first_where(ZoneReaderToken::token_hash.eq(token_hash(token))).await? else {
            return Ok(None);
        };
        Ok(User::find(row.user_id)
            .await?
            .filter(|user| user.account_kind() == AccountKind::Technical && user.disabled_at.is_none()))
    }
}

/// The caller of commands and MCP: a request with `Authorization: Bearer`
/// authenticates by token only (zone N), every other by the session. A
/// client token (CLS-03.4) counts at the MCP door only; any other bearer
/// token is the zone reader's or nobody's (`401`).
#[middleware]
pub async fn api_caller(request: Request, next: Next) -> laravel::Result<Response> {
    if ZONE == Zone::N && request.bearer_token().is_some() {
        if request.bearer_token().is_some_and(ai_clients::is_client_token) && request.path() == "/mcp" {
            // Boxed: every API request runs through this future, so the
            // client's branch must not make it deeper (tests run on 2 MiB).
            Box::pin(Authenticate::via::<ai_clients::ClientTokens>().handle(request, next)).await
        } else {
            // A client token elsewhere is no reader token either: `401`.
            Authenticate::via::<ReaderTokens>().handle(request, next).await
        }
    } else {
        Authenticate.handle(request, next).await
    }
}

/// Why no token is issued.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IssueRefusal {
    /// Zone V3 issues no reader tokens; it only uses one of zone N.
    #[error("Zone V3 issues no reader token; run this in zone N.")]
    ZoneV3,
    /// The address belongs to a person's account.
    #[error("`{0}` is a person's account; a reader token needs a technical account.")]
    NotTechnical(String),
}

/// Issues a new token for the technical account `email`, creating the
/// account when it does not exist; an earlier token stops working. Returns
/// the token, which is not stored.
///
/// # Errors
///
/// The refusal, or a database error.
pub async fn issue(email: &str, name: &str) -> laravel::Result<Result<String, IssueRefusal>> {
    if ZONE == Zone::V3 {
        return Ok(Err(IssueRefusal::ZoneV3));
    }
    let email = normalize_email(email);
    let user = match User::first_where(User::email.eq(&email)).await? {
        Some(user) if user.account_kind() == AccountKind::Technical => user,
        Some(_) => return Ok(Err(IssueRefusal::NotTechnical(email))),
        None => {
            create!(User {
                name: name,
                email: &email,
                kind: AccountKind::Technical.as_str(),
            })
            .await?
        }
    };
    let token = laravel::str::random(TOKEN_LENGTH);
    let hash = token_hash(&token);
    match ZoneReaderToken::first_where(ZoneReaderToken::user_id.eq(user.id)).await? {
        Some(mut row) => {
            update!(row { token_hash: &hash }).await?;
        }
        None => {
            create!(ZoneReaderToken {
                user_id: user.id,
                token_hash: &hash,
            })
            .await?;
        }
    }
    Ok(Ok(token))
}

/// Issue (or renew) the read-only token of zone V3 on zone N's API; prints
/// it once, for the file in `ZONE_N_API_TOKEN_FILE` of zone V3. The
/// account reads only what its roles let it see (`roles:give`).
#[command("zone:reader-token")]
pub async fn zone_reader_token(
    /// Email address of the technical account (created if missing).
    email: String,
    /// Display name of a new account.
    #[arg(long, default_value = "Zone V3 (read-only)")]
    name: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    match issue(&email, &name).await? {
        Err(refusal) => {
            console.error(refusal.to_string());
            Ok(1)
        }
        Ok(token) => {
            console.success(format!(
                "Read-only token of `{}` issued; an earlier one no longer works.",
                normalize_email(&email)
            ));
            console.line(token);
            Ok(0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ZoneReaderToken;
    use ulb_core::{Definition, InformationClass, Zone};

    #[test]
    fn reader_tokens_are_intranet_data_of_zone_n() {
        let definition = Definition::of::<ZoneReaderToken>("zone_reader_tokens");
        assert_eq!(definition.check(Zone::N), Ok(InformationClass::V2));
    }
}
