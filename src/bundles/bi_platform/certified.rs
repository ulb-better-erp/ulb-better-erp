//! Certified dashboards (#417, BI-13): reviewed files
//! `bi/dashboards/<space>/<name>.json`, embedded at build time like the
//! semantic layer. `bi:dashboards:import` (never automatic) imports them;
//! the demo set imports `bi/demo-dashboards/` the same way. Persons cannot
//! save a certified dashboard; they save a copy.

use serde::Serialize;
use serde_json::Value;
use ulb_bundle_bi_platform::spec as rules;

use super::dashboards::{self, Imported};
use crate::org::OrgUnit;
use crate::spaces::Space;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/bi_dashboards.rs"));
    include!(concat!(env!("OUT_DIR"), "/bi_demo_dashboards.rs"));
}

/// The certified files of the build: path and text.
pub const FILES: &[(&str, &str)] = embedded::DASHBOARD_FILES;

/// The demo dashboards of the build: path and text.
pub const DEMO_FILES: &[(&str, &str)] = embedded::DEMO_DASHBOARD_FILES;

/// Longest path of a certified file: the column holds 200 characters,
/// with room for the `demo/` prefix.
pub const MAX_PATH: usize = 195;

/// A name in lowercase with `-` for every run of other characters and the
/// German umlauts spelled out, so `Team 1.1.1` is `team-1-1-1` and
/// `Öffentlich` is `oeffentlich`.
#[must_use]
pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    for character in name.to_lowercase().chars() {
        let spelled = match character {
            'ä' => Some("ae"),
            'ö' => Some("oe"),
            'ü' => Some("ue"),
            'ß' => Some("ss"),
            _ => None,
        };
        if let Some(spelled) = spelled {
            slug.push_str(spelled);
        } else if character.is_ascii_alphanumeric() {
            slug.push(character);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

/// Why the file `path` with `text` cannot be imported: its path is not
/// `<space>/<name>.json` in slug form, it is no JSON, or the rules refuse
/// the spec against every model of the build. `None` when it is fine.
#[must_use]
pub fn problem(path: &str, text: &str) -> Option<String> {
    let parts: Vec<&str> = path.split('/').collect();
    let well_named = match parts.as_slice() {
        [space, file] => {
            slug(space) == *space
                && file.strip_suffix(".json").is_some_and(|name| {
                    !name.is_empty()
                        && name
                            .chars()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                })
        }
        _ => false,
    };
    if !well_named {
        return Some(format!("{path}: name it `<space>/<snake_case>.json`"));
    }
    if path.chars().count() > MAX_PATH {
        return Some(format!("{path}: at most {MAX_PATH} characters"));
    }
    let spec: Value = match serde_json::from_str(text) {
        Ok(spec) => spec,
        Err(error) => return Some(format!("{path}: no JSON: {error}")),
    };
    let models = super::semantic::all();
    rules::validate(&spec, |name| models.iter().find(|model| model.name == name))
        .err()
        .map(|errors| {
            let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
            format!("{path}: {}", lines.join("; "))
        })
}

/// The space a file's directory names: the one space whose name or whose
/// team's name has that slug.
async fn space_named(directory: &str) -> laravel::Result<Option<Space>> {
    let mut found = Vec::new();
    for space in Space::query().get().await? {
        let team = OrgUnit::find(space.team_id).await?;
        if slug(&space.name) == directory || team.is_some_and(|team| slug(&team.name) == directory) {
            found.push(space);
        }
    }
    Ok(if found.len() == 1 { found.pop() } else { None })
}

/// The outcome of one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileOutcome {
    pub path: String,
    pub dashboard_id: Option<u64>,
    pub imported: Option<Imported>,
    /// The space it went to, for the operator to check.
    pub space: Option<String>,
    /// Why it was not imported.
    pub problem: Option<String>,
}

/// One console line per file of an import: `Ok` with what happened and
/// the space, `Err` with why it was refused.
pub fn report_lines(outcomes: &[FileOutcome]) -> Vec<Result<String, String>> {
    outcomes
        .iter()
        .filter_map(|outcome| match (&outcome.problem, outcome.imported) {
            (Some(problem), _) => Some(Err(problem.clone())),
            (None, Some(imported)) => Some(Ok(format!(
                "{}: {imported:?} in space {}",
                outcome.path,
                outcome.space.as_deref().unwrap_or_default()
            ))),
            (None, None) => None,
        })
        .collect()
}

/// Imports every file of `files` in the name of `author_id`; `prefix` goes
/// before each path in the dashboard (`demo/` for demo files), so a
/// certified file and a demo file never meet. A file whose space is
/// missing or that the rules refuse is reported, not imported.
///
/// # Errors
///
/// A database error.
pub async fn import(files: &[(&str, &str)], prefix: &str, author_id: u64) -> laravel::Result<Vec<FileOutcome>> {
    let mut outcomes = Vec::new();
    for (path, text) in files {
        let mut outcome = FileOutcome {
            path: format!("{prefix}{path}"),
            dashboard_id: None,
            imported: None,
            space: None,
            problem: problem(path, text),
        };
        let directory = path.split('/').next().unwrap_or_default();
        let space = space_named(directory).await?;
        match (&outcome.problem, space) {
            (Some(_), _) => {}
            (None, None) => outcome.problem = Some(format!("{path}: no single space named `{directory}`")),
            (None, Some(space)) => {
                let spec: Value = serde_json::from_str(text).unwrap_or_default();
                let (id, imported) = dashboards::import_file(space.id, &outcome.path, &spec, author_id).await?;
                outcome.dashboard_id = Some(id);
                outcome.imported = Some(imported);
                outcome.space = Some(format!("{} ({})", space.name, space.id));
            }
        }
        outcomes.push(outcome);
    }
    Ok(outcomes)
}

#[path = "certified_console.rs"]
mod console;

#[cfg(test)]
#[path = "certified_tests.rs"]
mod tests;
