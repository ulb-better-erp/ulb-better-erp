//! Bundle `penpot-link` (#78, slice #79; ANF-10): links from a requirement
//! to designs in the department's Penpot. A link stores the design's URL,
//! a title and optionally a preview image (a file of the requirement's
//! space); Penpot's content is never copied or synchronised
//! (`okf/architecture/requirements.md`).
//!
//! The rules here are free of the web framework: which URLs are Penpot
//! designs of the configured instance, and the limits of a title.

#[cfg(test)]
mod lib_tests;

/// The bundle's key.
pub const KEY: &str = "penpot-link";

/// The instance used when `PENPOT_URL` is not set: Penpot's own cloud.
pub const DEFAULT_INSTANCE: &str = "https://design.penpot.app";

/// Longest URL of a design, in characters.
pub const MAX_URL_CHARS: usize = 1000;
/// Longest title of a link, in characters.
pub const MAX_TITLE_CHARS: usize = 200;
/// Most links of one requirement [V]: a handful of designs, not a library.
pub const MAX_LINKS: usize = 20;

/// The host of an `https://` instance URL such as `https://penpot.example.org`
/// (trailing slash allowed), lower case.
///
/// # Errors
///
/// The German reason, when it is no plain `https://host` URL.
pub fn instance_host(instance: &str) -> Result<String, String> {
    let rest = instance
        .strip_prefix("https://")
        .ok_or_else(|| format!("`PENPOT_URL` muss mit https:// beginnen: `{instance}`"))?;
    let host = rest.trim_end_matches('/');
    if host.is_empty()
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
    {
        return Err(format!(
            "`PENPOT_URL` ist keine Adresse der Form https://host: `{instance}`"
        ));
    }
    Ok(host.to_ascii_lowercase())
}

/// The instance to use: `configured` (`PENPOT_URL`) unless it is missing
/// or blank, then [`DEFAULT_INSTANCE`].
#[must_use]
pub fn instance(configured: Option<&str>) -> &str {
    configured
        .filter(|url| !url.trim().is_empty())
        .unwrap_or(DEFAULT_INSTANCE)
}

/// Whether `text` is a UUID as Penpot writes them: 8-4-4-4-12 hex digits.
fn is_uuid(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(part, len)| part.len() == len && part.chars().all(|c| c.is_ascii_hexdigit()))
}

/// The design a URL names: the `file-id` of a workspace or view link of
/// Penpot, such as `https://design.penpot.app/#/workspace?team-id=…&file-id=…&page-id=…`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Design {
    /// The URL as given, trimmed.
    pub url: String,
    /// Penpot's file ID, lower case.
    pub file_id: String,
}

/// Checks that `url` is a design of the Penpot instance with host `host`:
/// `https://`, that very host, no credentials, at most
/// [`MAX_URL_CHARS`] characters, and a `file-id` that is a UUID.
///
/// # Errors
///
/// The German reason.
pub fn check_url(url: &str, host: &str) -> Result<Design, String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("Die Adresse fehlt.".to_owned());
    }
    if url.chars().count() > MAX_URL_CHARS {
        return Err(format!("Die Adresse hat mehr als {MAX_URL_CHARS} Zeichen."));
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Die Adresse enthält Leer- oder Steuerzeichen.".to_owned());
    }
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Die Adresse muss mit https:// beginnen.".to_owned())?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.contains('@') {
        return Err("Die Adresse darf keine Anmeldedaten enthalten.".to_owned());
    }
    if !authority.eq_ignore_ascii_case(host) {
        return Err(format!("Die Adresse führt nicht zu unserem Penpot ({host})."));
    }
    let file_id = rest
        .split(['?', '&', '#'])
        .find_map(|part| part.strip_prefix("file-id="))
        .ok_or_else(|| "Die Adresse nennt keine Penpot-Datei (file-id fehlt).".to_owned())?;
    if !is_uuid(file_id) {
        return Err("Die file-id der Adresse ist keine Penpot-Kennung.".to_owned());
    }
    Ok(Design {
        url: url.to_owned(),
        file_id: file_id.to_ascii_lowercase(),
    })
}

/// A link's title: trimmed, not empty, at most [`MAX_TITLE_CHARS`]
/// characters, no control characters.
///
/// # Errors
///
/// The German reason.
pub fn check_title(title: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Der Titel fehlt.".to_owned());
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(format!("Der Titel hat mehr als {MAX_TITLE_CHARS} Zeichen."));
    }
    if title.chars().any(char::is_control) {
        return Err("Der Titel enthält Steuerzeichen.".to_owned());
    }
    Ok(title.to_owned())
}
