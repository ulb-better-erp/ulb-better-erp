//! LLM providers at run time (#415, BI-11, BI-15,
//! `okf/architecture/bi-platform.md`).
//!
//! * The admin ([`MANAGE_LLM`] on the root) configures providers: an
//!   OpenAI-compatible base URL, models, a default model, the path of the
//!   file with the API key, and budgets. The key is read from its file for
//!   each call and never returned, logged or stored elsewhere (B17).
//! * Each provider is an outbound connection `llm-<name>` (#369), V1 until
//!   two holders of `data_access.connections.clear` raise it; the chat
//!   (#416) sends result rows only up to that class (B8). Zone V3 admits no
//!   external provider at all.
//!   The clearance holds for the provider's address and key file as the
//!   two persons saw them: once either is changed, the connection is back
//!   at V1 and a waiting request is void (#912). A key file serves one
//!   provider.
//! * A call is refused before it is sent when the person's tokens today or
//!   the provider's tokens this month reach the budget (B16).
//! * No redirect is followed (it would carry the key elsewhere); answers
//!   and failures are reported without the provider's body.

use std::time::Instant;

use laravel::http::client::{self, reqwest};
use laravel::time::ToSpan;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use ulb_bundle_bi_platform::llm::{self as rules, ChatAnswer, ChatRequest, Message, Provider, ProviderInput, Role};
use ulb_core::Zone;

use super::BiLlmProvider;
use crate::org::load_tree;
use crate::outbox::connections::{self, ai_calls, ai_calls::AiCall};
use crate::zones::ZONE;

/// The key that lets an account configure LLM providers.
pub const MANAGE_LLM: &str = "bi_platform.llm.manage";

/// Seconds one call to a provider may take.
pub const TIMEOUT_SECONDS: i64 = 60;

/// The largest key file read; an API key is far shorter.
pub const MAX_KEY_BYTES: u64 = 4096;

/// The directory of the key files (`ULB_BI_LLM_KEY_DIR`).
#[derive(Debug, Clone, laravel::config::Section)]
pub struct LlmKeys {
    /// Directory that holds one file `llm-<name>` per provider key.
    #[env("ULB_BI_LLM_KEY_DIR")]
    pub key_dir: Option<String>,
}

/// The directory of the key files: `ULB_BI_LLM_KEY_DIR`, else
/// `/run/secrets`; under `APP_ENV=testing` the temporary directory, where
/// the tests write their keys.
#[must_use]
pub fn key_dir() -> String {
    let config = laravel::config();
    config.section::<LlmKeys>().key_dir.clone().unwrap_or_else(|| {
        if config.app.env.as_str() == "testing" {
            std::env::temp_dir().to_string_lossy().into_owned()
        } else {
            "/run/secrets".to_owned()
        }
    })
}

/// The key in `path`: only a regular file (no link) named as a key file of
/// the key directory and no larger than [`MAX_KEY_BYTES`] is read, so no
/// other file of the server can be sent as a key (B12).
fn read_key(path: &str) -> std::io::Result<String> {
    let refused = || std::io::Error::new(std::io::ErrorKind::InvalidData, "no key file");
    if !rules::is_key_file_in(path, &key_dir()) {
        return Err(refused());
    }
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.file_type().is_file() || meta.len() > MAX_KEY_BYTES {
        return Err(refused());
    }
    std::fs::read_to_string(path)
}

/// A provider as the admin sees it: no key, no key file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProviderView {
    pub name: String,
    pub base_url: String,
    pub models: Vec<String>,
    pub default_model: String,
    pub daily_tokens_per_person: u64,
    pub monthly_tokens: u64,
    pub is_default: bool,
    /// Whether the key file can be read now.
    pub key_readable: bool,
    /// The connection kind `llm-<name>` and the class it is cleared for.
    pub connection: String,
    pub cleared_up_to: String,
    pub tokens_this_month: u64,
}

/// The answer of a test call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TestAnswer {
    pub model: String,
    /// The start of the model's reply.
    pub reply: String,
    pub tokens: u64,
    pub milliseconds: u64,
}

fn provider_of(row: &BiLlmProvider) -> Provider {
    Provider {
        name: row.name.clone(),
        base_url: row.base_url.clone(),
        models: row.models.0.clone(),
        default_model: row.default_model.clone(),
        key_file: row.key_file.clone(),
        daily_tokens_per_person: row.daily_tokens_per_person.unsigned_abs(),
        monthly_tokens: row.monthly_tokens.unsigned_abs(),
        is_default: row.is_default,
    }
}

/// `403` unless `user_id` holds [`MANAGE_LLM`] on the root.
///
/// # Errors
///
/// `403`; a database error.
pub async fn require_manage(user_id: u64) -> laravel::Result<()> {
    let tree = load_tree().await?;
    let root = tree
        .root()
        .ok_or_else(|| laravel::abort_with(403, "no organisation yet"))?;
    crate::roles::actor(user_id)
        .await?
        .require(&tree, MANAGE_LLM, root)
        .map_err(|error| crate::roles::refused(&error))
}

async fn tokens_this_month(name: &str) -> laravel::Result<u64> {
    let today = laravel::now().timestamp().strftime("%Y-%m-%d").to_string();
    let used: Option<i64> = laravel::db::query!(
        "SELECT CAST(coalesce(sum(tokens), 0) AS bigint) FROM bi_llm_usage
          WHERE provider = {name} AND day >= date_trunc('month', CAST({today} AS date))"
    )
    .scalar()
    .await?;
    Ok(used.unwrap_or(0).unsigned_abs())
}

async fn tokens_today(name: &str, user_id: u64) -> laravel::Result<u64> {
    let today = laravel::now().timestamp().strftime("%Y-%m-%d").to_string();
    let used: Option<i64> = laravel::db::query!(
        "SELECT tokens FROM bi_llm_usage WHERE provider = {name} AND user_id = {user_id} AND day = CAST({today} AS date)"
    )
    .scalar()
    .await?;
    Ok(used.unwrap_or(0).unsigned_abs())
}

async fn view(row: &BiLlmProvider) -> laravel::Result<ProviderView> {
    let kind = rules::kind(&row.name);
    Ok(ProviderView {
        name: row.name.clone(),
        base_url: row.base_url.clone(),
        models: row.models.0.clone(),
        default_model: row.default_model.clone(),
        daily_tokens_per_person: row.daily_tokens_per_person.unsigned_abs(),
        monthly_tokens: row.monthly_tokens.unsigned_abs(),
        is_default: row.is_default,
        key_readable: read_key(&row.key_file).is_ok(),
        cleared_up_to: connections::cleared(&kind).await?.label().to_owned(),
        connection: kind,
        tokens_this_month: tokens_this_month(&row.name).await?,
    })
}

/// Every provider, by name. Needs [`MANAGE_LLM`] on the root.
///
/// # Errors
///
/// `403`; a database error.
pub async fn index(user_id: u64) -> laravel::Result<Vec<ProviderView>> {
    require_manage(user_id).await?;
    let mut views = Vec::new();
    for row in BiLlmProvider::query().order_by(BiLlmProvider::name).get().await? {
        views.push(view(&row).await?);
    }
    Ok(views)
}

/// The configured provider names as connection kinds (#369).
///
/// # Errors
///
/// A database error.
pub async fn connection_kinds() -> laravel::Result<Vec<String>> {
    Ok(BiLlmProvider::query()
        .get()
        .await?
        .iter()
        .map(|row| rules::kind(&row.name))
        .collect())
}

/// What a clearance of connection `kind` stands for (#912): the address
/// and the key file of its provider, as a hash, so the clearance of
/// another address or key file is none. `None` when `kind` is no
/// provider's.
///
/// # Errors
///
/// A database error.
pub async fn connection_target(kind: String) -> laravel::Result<Option<String>> {
    let Some(name) = rules::name_of(&kind) else {
        return Ok(None);
    };
    let row = BiLlmProvider::first_where(BiLlmProvider::name.eq(name)).await?;
    Ok(row.map(|row| target_of(&row.base_url, &row.key_file)))
}

/// The hash a clearance for `base_url` and `key_file` is stored with. A
/// key file holds no line break (`check`), so the last one separates.
fn target_of(base_url: &str, key_file: &str) -> String {
    let text = format!("{base_url}\n{key_file}");
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Each provider's connection kind with its models, for the page "Welche
/// KI darf was" (CLS-03.14).
///
/// # Errors
///
/// A database error.
pub async fn models_by_kind() -> laravel::Result<Vec<(String, Vec<String>)>> {
    Ok(BiLlmProvider::query()
        .get()
        .await?
        .iter()
        .map(|row| (rules::kind(&row.name), row.models.0.clone()))
        .collect())
}

inventory::submit! {
    ai_calls::AiModels { bundle: super::KEY, models: || Box::pin(models_by_kind()) }
}

fn refuse_in(zone: Zone) -> laravel::Result<()> {
    if zone == Zone::V3 {
        return Err(laravel::abort_with(422, "zone V3 admits no external LLM provider"));
    }
    Ok(())
}

/// Creates or replaces provider `input.name`. Needs [`MANAGE_LLM`] on the
/// root; a provider marked default takes the mark from the others.
///
/// # Errors
///
/// `403`, `422`; a database error.
pub async fn save(user_id: u64, input: &ProviderInput) -> laravel::Result<ProviderView> {
    require_manage(user_id).await?;
    refuse_in(ZONE)?;
    let provider = rules::check(input).map_err(|error| laravel::abort_with(422, error.to_string()))?;
    if !rules::is_key_file_in(&provider.key_file, &key_dir()) {
        return Err(laravel::abort_with(422, rules::ProviderError::KeyFile.to_string()));
    }
    store_provider(&provider).await?;
    // The connection may be back at its start clearance: its links follow.
    connections::links::refresh_kind(&rules::kind(&provider.name)).await?;
    let name = &provider.name;
    let row = BiLlmProvider::first_where(BiLlmProvider::name.eq(name.as_str()))
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    view(&row).await
}

/// Lock of every save of a provider.
const KEY_FILE_LOCK: i64 = 912;

/// Stores a checked provider (create or replace); a default one takes the
/// mark from the others.
///
/// # Errors
///
/// A database error.
pub(super) async fn store_provider(provider: &Provider) -> laravel::Result<()> {
    let models =
        serde_json::to_string(&provider.models).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let now = laravel::now().timestamp();
    let (name, base, default_model, key_file) = (
        &provider.name,
        &provider.base_url,
        &provider.default_model,
        &provider.key_file,
    );
    let daily = i64::try_from(provider.daily_tokens_per_person).unwrap_or(i64::MAX);
    let monthly = i64::try_from(provider.monthly_tokens).unwrap_or(i64::MAX);
    let is_default = provider.is_default;
    laravel::db::transaction(async |_| {
        // One save at a time, so two providers cannot take one key file.
        laravel::db::query!("SELECT pg_advisory_xact_lock({KEY_FILE_LOCK})")
            .statement()
            .await?;
        let taken: Option<String> =
            laravel::db::query!("SELECT name FROM bi_llm_providers WHERE key_file = {key_file} AND name <> {name}")
                .scalar()
                .await?;
        if taken.is_some() {
            return Err(laravel::abort_with(422, rules::ProviderError::KeyOfAnother.to_string()));
        }
        if is_default {
            laravel::db::query!("UPDATE bi_llm_providers SET is_default = false WHERE name <> {name}")
                .statement()
                .await?;
        }
        laravel::db::query!(
            "INSERT INTO bi_llm_providers (name, base_url, models, default_model, key_file,
                 daily_tokens_per_person, monthly_tokens, is_default, created_at, updated_at)
             VALUES ({name}, {base}, CAST({models} AS jsonb), {default_model}, {key_file},
                 {daily}, {monthly}, {is_default}, {now}, {now})
             ON CONFLICT (name) DO UPDATE SET base_url = EXCLUDED.base_url, models = EXCLUDED.models,
                 default_model = EXCLUDED.default_model, key_file = EXCLUDED.key_file,
                 daily_tokens_per_person = EXCLUDED.daily_tokens_per_person,
                 monthly_tokens = EXCLUDED.monthly_tokens, is_default = EXCLUDED.is_default,
                 updated_at = EXCLUDED.updated_at"
        )
        .statement()
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    Ok(())
}

/// Whether the chat can be offered: a default provider is configured and
/// the zone admits one, so a page shows no chat the command refuses.
/// Whether the provider answers shows only when asked.
///
/// # Errors
///
/// A database error.
pub async fn chat_offered() -> laravel::Result<bool> {
    if refuse_in(ZONE).is_err() {
        return Ok(false);
    }
    Ok(BiLlmProvider::first_where(BiLlmProvider::is_default.eq(true))
        .await?
        .is_some())
}

/// Provider `name`, or the default one; `404` when there is none.
///
/// # Errors
///
/// `404`; a database error.
pub async fn provider(name: Option<&str>) -> laravel::Result<Provider> {
    let row = match name {
        Some(name) => BiLlmProvider::first_where(BiLlmProvider::name.eq(name)).await?,
        None => BiLlmProvider::first_where(BiLlmProvider::is_default.eq(true)).await?,
    };
    row.as_ref()
        .map(provider_of)
        .ok_or_else(|| laravel::abort_with(404, "no LLM provider configured"))
}

fn failed(problem: &str) -> laravel::Error {
    laravel::abort_with(502, format!("the LLM provider did not answer: {problem}"))
}

async fn send(provider: &Provider, request: &ChatRequest) -> laravel::Result<ChatAnswer> {
    let key = read_key(&provider.key_file).map_err(|error| {
        laravel::abort_with(
            503,
            format!("the provider's key file cannot be read ({})", error.kind()),
        )
    })?;
    let response = client::post(format!("{}/chat/completions", provider.base_url))
        .json(rules::request_body(request))
        .configure_transport(|transport| transport.redirect(reqwest::redirect::Policy::none()))
        .header("authorization", format!("Bearer {}", key.trim()))
        .header("accept", "application/json")
        .timeout(TIMEOUT_SECONDS.seconds())
        .await
        .map_err(|_| failed("no connection or timeout"))?;
    let status = response.status().as_u16();
    if status != 200 {
        // The body may echo the request or the key: never pass it on.
        return Err(failed(&format!("status {status}")));
    }
    let body = response.json::<Value>().map_err(|_| failed("no JSON"))?;
    let mut answer = rules::parse_answer(&body).map_err(|error| failed(&error.to_string()))?;
    // A provider that echoes the key would hand it to the person or the
    // chat's tools: it never leaves this function.
    rules::redact(&mut answer.message, key.trim());
    Ok(answer)
}

pub(super) async fn count(provider: &str, user_id: u64, tokens: u64) -> laravel::Result<()> {
    let today = laravel::now().timestamp().strftime("%Y-%m-%d").to_string();
    let tokens = i64::try_from(tokens).unwrap_or(i64::MAX);
    laravel::db::query!(
        "INSERT INTO bi_llm_usage (provider, user_id, day, tokens) VALUES ({provider}, {user_id}, CAST({today} AS date), {tokens})
         ON CONFLICT (provider, user_id, day) DO UPDATE SET tokens = bi_llm_usage.tokens + EXCLUDED.tokens"
    )
    .statement()
    .await?;
    Ok(())
}

/// Reserves `tokens` of `user_id` at `provider` before a call: in one
/// statement, so parallel calls of one person each see the reservations
/// of the others (B16). Admitted while the person used less than the
/// daily budget today and the provider less than its monthly budget.
/// Answers the day the tokens are counted on.
///
/// [V] The monthly sum is read without a lock: parallel calls of
/// different persons may pass it together, so a provider's month can end
/// over its budget by at most one reservation per parallel call, which
/// the request limits ([`rules::check_question`]) keep small.
///
/// # Errors
///
/// `429` naming the budget that is used up; a database error.
async fn reserve(provider: &Provider, user_id: u64, tokens: u64) -> laravel::Result<String> {
    let today = laravel::now().timestamp().strftime("%Y-%m-%d").to_string();
    let name = &provider.name;
    let add = i64::try_from(tokens).unwrap_or(i64::MAX);
    let daily = i64::try_from(provider.daily_tokens_per_person).unwrap_or(i64::MAX);
    let monthly = i64::try_from(provider.monthly_tokens).unwrap_or(i64::MAX);
    let admitted: Option<i64> = laravel::db::query!(
        "INSERT INTO bi_llm_usage (provider, user_id, day, tokens)
         SELECT {name}, {user_id}, CAST({today} AS date), {add}
          WHERE {daily} > 0
            AND (SELECT coalesce(sum(tokens), 0) FROM bi_llm_usage
                  WHERE provider = {name} AND day >= date_trunc('month', CAST({today} AS date))) < {monthly}
         ON CONFLICT (provider, user_id, day) DO UPDATE SET tokens = bi_llm_usage.tokens + EXCLUDED.tokens
          WHERE bi_llm_usage.tokens < {daily}
         RETURNING tokens"
    )
    .scalar()
    .await?;
    if admitted.is_some() {
        return Ok(today);
    }
    let (person, month) = (tokens_today(name, user_id).await?, tokens_this_month(name).await?);
    let refusal = rules::allows(provider, person, month)
        .err()
        .unwrap_or(rules::BudgetError::Person {
            used: person,
            limit: provider.daily_tokens_per_person,
        });
    Err(laravel::abort_with(429, refusal.to_string()))
}

/// Corrects the tokens of `user_id` at `provider` on `day`, the day of the
/// reservation, by `delta`: the tokens an answer cost minus the
/// reservation, or the whole reservation back when no answer came.
async fn settle(provider: &str, user_id: u64, day: &str, delta: i64) -> laravel::Result<()> {
    laravel::db::query!(
        "UPDATE bi_llm_usage SET tokens = GREATEST(tokens + {delta}, 0)
          WHERE provider = {provider} AND user_id = {user_id} AND day = CAST({day} AS date)"
    )
    .statement()
    .await?;
    Ok(())
}

/// The class up to which result rows may go to `provider` (#369): its
/// connection's clearance for the address and key file of this value, the
/// ones [`complete`] sends to, not for what the table holds by now (#912).
///
/// # Errors
///
/// A database error.
pub async fn cleared(provider: &Provider) -> laravel::Result<ulb_core::InformationClass> {
    let target = target_of(&provider.base_url, &provider.key_file);
    connections::cleared_for(&rules::kind(&provider.name), Some(&target)).await
}

/// Tokens `user_id` has left today at `provider`: the smaller of the
/// person's daily and the provider's monthly rest.
///
/// # Errors
///
/// A database error.
pub async fn tokens_left(provider: &Provider, user_id: u64) -> laravel::Result<u64> {
    let person = tokens_today(&provider.name, user_id).await?;
    let month = tokens_this_month(&provider.name).await?;
    Ok(provider
        .daily_tokens_per_person
        .saturating_sub(person)
        .min(provider.monthly_tokens.saturating_sub(month)))
}

/// Sends `request` to `provider` for `user_id` through `door`, with a
/// context whose highest class is `context`: refused before sending in zone
/// V3 (`422`), for a model the provider does not offer (`422`), for a
/// context above the provider's clearance (`403`, CLS-03.2) or when a budget
/// is used up (`429`). Every call, sent or refused, is logged
/// (`ai_calls`, CLS-03.16, CLS-03.17). An estimate of the prompt plus the
/// request's `max_tokens` ([`rules::reservation`]) is reserved before
/// sending and settled to the tokens the answer cost.
///
/// # Errors
///
/// `403`, `422`, `429`, `502`, `503`; a database error.
pub async fn complete(
    user_id: u64,
    provider: &Provider,
    request: &ChatRequest,
    door: &str,
    context: ulb_core::InformationClass,
) -> laravel::Result<ChatAnswer> {
    let kind = rules::kind(&provider.name);
    let call = AiCall {
        door,
        kind: &kind,
        model: &request.model,
        cleared_up_to: cleared(provider).await?,
        context,
    };
    let refused = async |error: laravel::Error| -> laravel::Result<ChatAnswer> {
        ai_calls::refused(user_id, &call, &error.to_string()).await?;
        Err(error)
    };
    if let Err(error) = refuse_in(ZONE) {
        return refused(error).await;
    }
    if !provider.models.contains(&request.model) {
        let error = laravel::abort_with(422, format!("model: one of {}", provider.models.join(", ")));
        return refused(error).await;
    }
    ai_calls::admit(user_id, &call).await?;
    let reserved = rules::reservation(request);
    let day = match reserve(provider, user_id, reserved).await {
        Ok(day) => day,
        Err(error) => return refused(error).await,
    };
    ai_calls::allowed(user_id, &call).await?;
    let held = i64::try_from(reserved).unwrap_or(i64::MAX);
    match send(provider, request).await {
        Ok(answer) => {
            let used = i64::try_from(rules::charge(answer.usage, reserved)).unwrap_or(i64::MAX);
            settle(&provider.name, user_id, &day, used.saturating_sub(held)).await?;
            Ok(answer)
        }
        Err(error) => {
            settle(&provider.name, user_id, &day, -held).await?;
            Err(error)
        }
    }
}

/// The short request of [`test`]: "OK" from the default model.
#[must_use]
pub fn test_request(provider: &Provider) -> ChatRequest {
    ChatRequest {
        model: provider.default_model.clone(),
        messages: vec![Message::text(Role::User, "Antworte nur mit: OK")],
        tools: Vec::new(),
        max_tokens: 5,
    }
}

/// Asks provider `name` for a short reply with its default model. Needs
/// [`MANAGE_LLM`] on the root; counts against the admin's budget.
///
/// # Errors
///
/// `403`, `404`, `429`, `502`, `503`; a database error.
pub async fn test(user_id: u64, name: &str) -> laravel::Result<TestAnswer> {
    require_manage(user_id).await?;
    let provider = provider(Some(name)).await?;
    let request = test_request(&provider);
    let started = Instant::now();
    let answer = complete(user_id, &provider, &request, "llm-test", ulb_core::InformationClass::V1).await?;
    Ok(TestAnswer {
        model: request.model,
        reply: answer.message.content.unwrap_or_default().chars().take(200).collect(),
        tokens: answer.usage.total(),
        milliseconds: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_zone_v3_refuses_an_llm_provider() {
        assert_eq!(refuse_in(Zone::V3).unwrap_err().status().as_u16(), 422);
        assert!(refuse_in(Zone::N).is_ok());
    }
}
