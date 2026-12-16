//! Health metrics of a service (#93, SVC-11): a few indicators per service,
//! each with its current value and, if set, a target. Only certain roles
//! read them, and the page shows them only on request (screen sharing).
//!
//! The set of indicators is declarative: whoever records sends the whole
//! set, and an indicator left out is gone.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Most indicators of one service [V]: health is a glance, not a report.
pub const MAX_INDICATORS: usize = 20;

/// Longest key, label and unit.
pub const MAX_KEY: usize = 40;
pub const MAX_LABEL: usize = 80;
pub const MAX_UNIT: usize = 16;

/// Which way an indicator is good.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// At least the target, such as availability.
    Higher,
    /// At most the target, such as open incidents.
    Lower,
}

impl Direction {
    /// The key it is stored under.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Higher => "higher",
            Self::Lower => "lower",
        }
    }

    /// The direction stored under `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        [Self::Higher, Self::Lower]
            .into_iter()
            .find(|direction| direction.key() == key)
    }
}

/// How an indicator stands against its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rating {
    /// Meets its target.
    OnTarget,
    /// Misses its target.
    OffTarget,
    /// Has no target.
    Unrated,
}

impl Rating {
    /// The German words the page shows; never only a colour.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OnTarget => "im Ziel",
            Self::OffTarget => "außerhalb des Ziels",
            Self::Unrated => "ohne Ziel",
        }
    }
}

/// One indicator as recorded.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Indicator {
    /// Stable key, such as `availability`.
    pub key: String,
    /// German label, such as "Verfügbarkeit".
    pub label: String,
    pub value: f64,
    /// Such as `%` or `Tage`; may be empty.
    pub unit: String,
    pub target: Option<f64>,
    pub direction: Direction,
}

/// How `value` stands against `target` in `direction`.
#[must_use]
pub fn rating(value: f64, target: Option<f64>, direction: Direction) -> Rating {
    match (target, direction) {
        (None, _) => Rating::Unrated,
        (Some(target), Direction::Higher) if value >= target => Rating::OnTarget,
        (Some(target), Direction::Lower) if value <= target => Rating::OnTarget,
        (Some(_), _) => Rating::OffTarget,
    }
}

fn text<'a>(entry: &'a serde_json::Map<String, Value>, name: &str) -> Result<&'a str, String> {
    match entry.get(name) {
        None | Some(Value::Null) => Ok(""),
        Some(Value::String(text)) => Ok(text.trim()),
        Some(_) => Err(format!("{name} must be text")),
    }
}

fn bounded(name: &str, value: &str, least: usize, most: usize) -> Result<(), String> {
    let length = value.chars().count();
    if length < least || length > most {
        return Err(format!("{name} is {least} to {most} characters"));
    }
    if value.chars().any(char::is_control) {
        return Err(format!("{name} holds a control character"));
    }
    Ok(())
}

fn number(entry: &serde_json::Map<String, Value>, name: &str) -> Result<Option<f64>, String> {
    match entry.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(number)) => number
            .as_f64()
            .filter(|value| value.is_finite())
            .map(Some)
            .ok_or_else(|| format!("{name} must be a finite number")),
        Some(_) => Err(format!("{name} must be a number")),
    }
}

fn one(entry: &Value) -> Result<Indicator, String> {
    let entry = entry.as_object().ok_or("an indicator must be an object")?;
    if let Some(unknown) = entry
        .keys()
        .find(|name| !["key", "label", "value", "unit", "target", "direction"].contains(&name.as_str()))
    {
        return Err(format!("{unknown} is no part of an indicator"));
    }
    let key = text(entry, "key")?;
    bounded("key", key, 1, MAX_KEY)?;
    if !key
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    {
        return Err("key holds only a-z, 0-9 and _".to_owned());
    }
    let label = text(entry, "label")?;
    bounded("label", label, 1, MAX_LABEL)?;
    let unit = text(entry, "unit")?;
    bounded("unit", unit, 0, MAX_UNIT)?;
    let value = number(entry, "value")?.ok_or("value must be a finite number")?;
    let direction = match text(entry, "direction")? {
        "" => Direction::Higher,
        other => Direction::parse(other).ok_or_else(|| format!("direction \"{other}\" is neither higher nor lower"))?,
    };
    Ok(Indicator {
        key: key.to_owned(),
        label: label.to_owned(),
        value,
        unit: unit.to_owned(),
        target: number(entry, "target")?,
        direction,
    })
}

/// The indicators `input` names, checked: a list of at most
/// [`MAX_INDICATORS`] objects with a unique key each.
///
/// # Errors
///
/// What is wrong, naming the indicator by its position (from 1).
pub fn check(input: &Value) -> Result<Vec<Indicator>, String> {
    let list = input.as_array().ok_or("indicators must be a list")?;
    if list.len() > MAX_INDICATORS {
        return Err(format!("a service has at most {MAX_INDICATORS} indicators"));
    }
    let mut out: Vec<Indicator> = Vec::with_capacity(list.len());
    for (index, entry) in list.iter().enumerate() {
        let indicator = one(entry).map_err(|problem| format!("indicator {}: {problem}", index + 1))?;
        if out.iter().any(|other| other.key == indicator.key) {
            return Err(format!(
                "indicator {}: key {} is listed twice",
                index + 1,
                indicator.key
            ));
        }
        out.push(indicator);
    }
    Ok(out)
}
