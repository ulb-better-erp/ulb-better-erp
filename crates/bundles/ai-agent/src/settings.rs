//! The admin's configuration of the agent (CHT-09.5) and the daily token
//! budget per person (CHT-09.7): pure checks, no framework, no database,
//! no clock (time is a unix-seconds argument).

use std::collections::BTreeSet;

use crate::rules::NameError;

/// Most characters of the instructions, counted after trimming.
pub const MAX_INSTRUCTIONS: usize = 8000;

/// Most distinct commands on the allow-list.
pub const MAX_ALLOW_LIST: usize = 200;

/// Tokens per person and day until the admin sets another limit.
pub const DEFAULT_DAILY_TOKENS: u64 = 200_000;

/// Smallest daily limit the admin may set.
pub const MIN_DAILY_TOKENS: u64 = 1_000;

/// Largest daily limit the admin may set.
pub const MAX_DAILY_TOKENS: u64 = 10_000_000;

/// Most characters of the model name, counted after trimming.
pub const MAX_MODEL_CHARS: usize = 128;

/// Most characters of a provider key.
pub const MAX_PROVIDER_CHARS: usize = 64;

/// Most characters of a command name on the allow-list.
pub const MAX_COMMAND_CHARS: usize = 96;

/// The configuration as the admin sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsInput {
    /// The name people mention with `@`.
    pub name: String,
    /// Whether the agent answers.
    pub enabled: bool,
    /// Key of the provider connection (BI-11), empty when none.
    pub provider: String,
    /// Model of the provider, empty when none.
    pub model: String,
    /// Instructions for every request.
    pub instructions: String,
    /// Commands the agent may use as tools.
    pub allow_list: Vec<String>,
    /// Tokens per person and day.
    pub daily_tokens: u64,
}

/// A checked configuration: name, model and instructions trimmed, the
/// allow-list sorted and without duplicates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The name people mention with `@`.
    pub name: String,
    /// Whether the agent answers.
    pub enabled: bool,
    /// Key of the provider connection (BI-11), empty when none.
    pub provider: String,
    /// Model of the provider, empty when none.
    pub model: String,
    /// Instructions for every request.
    pub instructions: String,
    /// Commands the agent may use as tools, sorted, unique.
    pub allow_list: Vec<String>,
    /// Tokens per person and day.
    pub daily_tokens: u64,
}

/// Why a configuration is refused (German, as every text a person sees).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    /// The name is refused.
    #[error("Name: {0}")]
    Name(NameError),
    /// The provider is not a key.
    #[error("Der Anbieter ist kein gültiger Schlüssel.")]
    Provider,
    /// The model is too long or holds a control character.
    #[error("Das Modell hat höchstens {MAX_MODEL_CHARS} Zeichen und keine Steuerzeichen.")]
    Model,
    /// The instructions are too long.
    #[error("Die Anweisungen haben höchstens {MAX_INSTRUCTIONS} Zeichen.")]
    Instructions,
    /// An entry of the allow-list is not a command name.
    #[error("„{0}“ ist kein Befehlsname.")]
    AllowList(String),
    /// More distinct commands than [`MAX_ALLOW_LIST`].
    #[error("Höchstens {MAX_ALLOW_LIST} Befehle sind erlaubt.")]
    TooManyTools,
    /// The daily limit is outside the allowed range.
    #[error("Das Tageslimit liegt zwischen {MIN_DAILY_TOKENS} und {MAX_DAILY_TOKENS} Tokens.")]
    DailyTokens,
    /// Switched on without provider or model.
    #[error("Zum Einschalten braucht der Agent einen Anbieter und ein Modell.")]
    NotConfigured,
}

/// Checks and normalises the admin's configuration.
///
/// # Errors
///
/// The [`SettingsError`] of the first refused field.
pub fn check(input: &SettingsInput) -> Result<Settings, SettingsError> {
    let name = crate::rules::check_name(&input.name).map_err(SettingsError::Name)?;
    if !is_provider_key(&input.provider) {
        return Err(SettingsError::Provider);
    }
    let model = input.model.trim();
    if model.chars().count() > MAX_MODEL_CHARS || model.chars().any(char::is_control) {
        return Err(SettingsError::Model);
    }
    let instructions = input.instructions.trim();
    if instructions.chars().count() > MAX_INSTRUCTIONS {
        return Err(SettingsError::Instructions);
    }
    let mut allow_list = BTreeSet::new();
    for entry in &input.allow_list {
        if !is_command_name(entry) {
            return Err(SettingsError::AllowList(entry.clone()));
        }
        allow_list.insert(entry.clone());
    }
    if allow_list.len() > MAX_ALLOW_LIST {
        return Err(SettingsError::TooManyTools);
    }
    if !(MIN_DAILY_TOKENS..=MAX_DAILY_TOKENS).contains(&input.daily_tokens) {
        return Err(SettingsError::DailyTokens);
    }
    if input.enabled && (input.provider.is_empty() || model.is_empty()) {
        return Err(SettingsError::NotConfigured);
    }
    Ok(Settings {
        name,
        enabled: input.enabled,
        provider: input.provider.clone(),
        model: model.to_owned(),
        instructions: instructions.to_owned(),
        allow_list: allow_list.into_iter().collect(),
        daily_tokens: input.daily_tokens,
    })
}

/// An empty provider (none yet) or a key `[a-z][a-z0-9_-]*`.
fn is_provider_key(provider: &str) -> bool {
    let mut chars = provider.chars();
    match chars.next() {
        None => true,
        Some(first) => {
            provider.len() <= MAX_PROVIDER_CHARS
                && first.is_ascii_lowercase()
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '-'))
        }
    }
}

/// Whether `name` is a registry command name: dot-separated segments of
/// `[a-z][a-z0-9_]*`, at most [`MAX_COMMAND_CHARS`] characters in all.
#[must_use]
pub fn is_command_name(name: &str) -> bool {
    name.len() <= MAX_COMMAND_CHARS
        && name.split('.').all(|segment| {
            let mut chars = segment.chars();
            chars.next().is_some_and(|first| first.is_ascii_lowercase())
                && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
}

/// Tokens left of `limit` after `used`, never below zero.
#[must_use]
pub const fn tokens_left(limit: u64, used: u64) -> u64 {
    limit.saturating_sub(used)
}

/// The UTC day of a unix time: days since 1970-01-01, negative before.
#[must_use]
pub const fn day_number(unix_secs: i64) -> i64 {
    unix_secs.div_euclid(86_400)
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
