//! The admin's configuration of the agent (CHT-09.5), stored as one row
//! (id 1). Saving needs [`MANAGE`] on the root; every save is logged.

use serde_json::json;
use ulb_bundle_ai_agent::settings::{self as rules, DEFAULT_DAILY_TOKENS, Settings, SettingsInput};

use super::{AgentSettings, MANAGE, audit};

/// The stored configuration, or the defaults (switched off,
/// [`DEFAULT_DAILY_TOKENS`]) before the first save.
///
/// # Errors
///
/// A database error.
pub async fn load() -> laravel::Result<Settings> {
    Ok(match AgentSettings::first_where(AgentSettings::id.eq(1_u64)).await? {
        Some(row) => Settings {
            name: row.name,
            enabled: row.enabled,
            provider: row.provider,
            model: row.model,
            instructions: row.instructions,
            allow_list: row.allow_list.0,
            daily_tokens: u64::try_from(row.daily_tokens).unwrap_or(DEFAULT_DAILY_TOKENS),
        },
        None => Settings {
            name: "Agent".to_owned(),
            enabled: false,
            provider: String::new(),
            model: String::new(),
            instructions: String::new(),
            allow_list: Vec::new(),
            daily_tokens: DEFAULT_DAILY_TOKENS,
        },
    })
}

async fn require_manage(user_id: u64) -> laravel::Result<()> {
    let tree = crate::org::load_tree().await?;
    let root = tree
        .root()
        .ok_or_else(|| laravel::abort_with(403, "no organisation yet"))?;
    crate::roles::actor(user_id)
        .await?
        .require(&tree, MANAGE, root)
        .map_err(|error| crate::roles::refused(&error))
}

/// The configuration for an admin: [`MANAGE`] on the root, else `403`.
///
/// # Errors
///
/// `403`; a database error.
pub async fn show(user_id: u64) -> laravel::Result<Settings> {
    require_manage(user_id).await?;
    load().await
}

/// Checks and saves the configuration. `403` without [`MANAGE`], `422` for
/// a refused value or an allow-list entry that is no registered command.
///
/// # Errors
///
/// `403`, `422`; a database error.
pub async fn save(user_id: u64, input: &SettingsInput) -> laravel::Result<Settings> {
    require_manage(user_id).await?;
    let settings = rules::check(input).map_err(|error| laravel::abort_with(422, error.to_string()))?;
    let known: Vec<&str> = crate::registry::commands().iter().map(|command| command.name).collect();
    if let Some(unknown) = settings.allow_list.iter().find(|name| !known.contains(&name.as_str())) {
        return Err(laravel::abort_with(
            422,
            format!("„{unknown}“ ist kein Befehl der Plattform."),
        ));
    }
    if let Some(secret) = settings
        .allow_list
        .iter()
        .find(|name| crate::registry::never_for_agent(name))
    {
        return Err(laravel::abort_with(
            422,
            format!("„{secret}“ nimmt ein Secret entgegen und wird dem Agenten nie angeboten."),
        ));
    }
    persist(user_id, &settings).await?;
    Ok(settings)
}

/// Stores a checked configuration and logs it: no permission check, for
/// [`save`] and the demo set.
///
/// # Errors
///
/// A database error.
pub async fn persist(user_id: u64, settings: &Settings) -> laravel::Result<()> {
    laravel::db::transaction(async |_| {
        let allow_list =
            serde_json::to_string(&settings.allow_list).map_err(|error| laravel::abort_with(500, error.to_string()))?;
        let daily = i64::try_from(settings.daily_tokens).unwrap_or(i64::MAX);
        let now = laravel::now().timestamp();
        let (name, enabled, provider, model, instructions) = (
            &settings.name,
            settings.enabled,
            &settings.provider,
            &settings.model,
            &settings.instructions,
        );
        laravel::db::query!(
            "INSERT INTO ai_agent_settings
               (id, name, enabled, provider, model, instructions, allow_list, daily_tokens, updated_by, created_at, updated_at)
             VALUES (1, {name}, {enabled}, {provider}, {model}, {instructions}, CAST({allow_list} AS jsonb), {daily}, {user_id}, {now}, {now})
             ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, enabled = EXCLUDED.enabled,
               provider = EXCLUDED.provider, model = EXCLUDED.model, instructions = EXCLUDED.instructions,
               allow_list = EXCLUDED.allow_list, daily_tokens = EXCLUDED.daily_tokens,
               updated_by = EXCLUDED.updated_by, updated_at = EXCLUDED.updated_at"
        )
        .statement()
        .await?;
        audit::record(
            user_id,
            "settings.changed",
            json!({
                "name": settings.name, "enabled": settings.enabled, "provider": settings.provider,
                "model": settings.model, "tools": settings.allow_list.len(), "daily_tokens": settings.daily_tokens,
            }),
        )
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await
}
