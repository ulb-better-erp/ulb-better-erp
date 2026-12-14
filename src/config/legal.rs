//! Privacy notice and imprint (#271): the organisation writes both texts;
//! they are files named by configuration, never texts in the repository.
//! A public production start without both readable texts stops.

use laravel::config::Section;
use serde::Serialize;

/// Where the two texts are.
#[derive(Debug, Clone, Section)]
pub struct Legal {
    /// Plain text file of the privacy notice (Art. 13 GDPR).
    #[env("LEGAL_PRIVACY_PATH")]
    pub privacy_path: Option<String>,
    /// Plain text file of the imprint.
    #[env("LEGAL_IMPRINT_PATH")]
    pub imprint_path: Option<String>,
}

/// One block of a legal text: a heading (a paragraph whose only line starts
/// with `## `) or a paragraph whose lines stay lines (an address).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Block {
    Heading { text: String },
    Paragraph { lines: Vec<String> },
}

/// The blocks of `text`: paragraphs are separated by blank lines.
#[must_use]
pub fn blocks(text: &str) -> Vec<Block> {
    let normalized = text.replace("\r\n", "\n");
    normalized
        .split("\n\n")
        .map(|paragraph| {
            paragraph
                .lines()
                .map(str::trim_end)
                .filter(|line| !line.trim().is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .filter(|lines| !lines.is_empty())
        .map(|lines| match lines.as_slice() {
            [only] if only.starts_with("## ") => Block::Heading {
                text: only["## ".len()..].trim().to_owned(),
            },
            _ => Block::Paragraph { lines },
        })
        .collect()
}

/// The blocks of the file at `path`, empty when it is not set, unreadable
/// or blank.
pub fn read(path: Option<&str>, read: impl Fn(&str) -> std::io::Result<String>) -> Vec<Block> {
    path.and_then(|path| read(path).ok())
        .map(|text| blocks(&text))
        .unwrap_or_default()
}

/// A public production start needs both texts, readable and not blank
/// (#271); a loopback `APP_URL` and other environments start without.
///
/// # Errors
///
/// The message to stop the start with.
pub fn check(
    app_env: &str,
    app_url: &str,
    legal: &Legal,
    read_file: impl Fn(&str) -> std::io::Result<String>,
) -> Result<(), String> {
    if app_env != ulb_core::secure_cookie::PRODUCTION || ulb_core::secure_cookie::is_loopback(app_url) {
        return Ok(());
    }
    let missing: Vec<&str> = [
        ("LEGAL_PRIVACY_PATH", legal.privacy_path.as_deref()),
        ("LEGAL_IMPRINT_PATH", legal.imprint_path.as_deref()),
    ]
    .into_iter()
    .filter(|(_, path)| read(*path, &read_file).is_empty())
    .map(|(name, _)| name)
    .collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "APP_ENV=production on `{app_url}` without privacy notice or imprint: {} must name a readable, \
         non-empty text file (production.env.example, ULB_LEGAL_DIR)",
        missing.join(" and ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(path: &str) -> std::io::Result<String> {
        match path {
            "/legal/privacy.txt" => Ok("## Verantwortlich\n\nULB\nKrummer Timpen 3\n".to_owned()),
            "/legal/blank.txt" => Ok(" \n\n".to_owned()),
            _ => Err(std::io::Error::other("no such file")),
        }
    }

    fn legal(privacy: Option<&str>, imprint: Option<&str>) -> Legal {
        Legal {
            privacy_path: privacy.map(str::to_owned),
            imprint_path: imprint.map(str::to_owned),
        }
    }

    #[test]
    fn paragraphs_keep_their_lines_and_a_lone_hash_line_is_a_heading() {
        let text = "## Anbieter\r\n\r\nName\r\nStraße 1  \n\n\n\nZweiter Absatz\n## kein Titel\n";
        assert_eq!(
            blocks(text),
            vec![
                Block::Heading {
                    text: "Anbieter".to_owned()
                },
                Block::Paragraph {
                    lines: vec!["Name".to_owned(), "Straße 1".to_owned()]
                },
                Block::Paragraph {
                    lines: vec!["Zweiter Absatz".to_owned(), "## kein Titel".to_owned()]
                },
            ]
        );
        assert_eq!(blocks(" \n\n "), vec![]);
    }

    #[test]
    fn a_missing_or_unreadable_file_reads_as_nothing() {
        assert_eq!(read(None, files), vec![]);
        assert_eq!(read(Some("/nope"), files), vec![]);
        assert_eq!(read(Some("/legal/privacy.txt"), files).len(), 2);
    }

    #[test]
    fn a_public_production_start_needs_both_texts() {
        let public = "https://erp.example.test";
        let both = legal(Some("/legal/privacy.txt"), Some("/legal/privacy.txt"));
        assert_eq!(check("production", public, &both, files), Ok(()));
        for (case, missing) in [
            (legal(None, Some("/legal/privacy.txt")), "LEGAL_PRIVACY_PATH must"),
            (
                legal(Some("/legal/privacy.txt"), Some("/legal/blank.txt")),
                "LEGAL_IMPRINT_PATH must",
            ),
            (
                legal(Some("/nope"), None),
                "LEGAL_PRIVACY_PATH and LEGAL_IMPRINT_PATH must",
            ),
        ] {
            let problem = check("production", public, &case, files).unwrap_err();
            assert!(problem.contains(missing), "{problem}");
        }
    }

    #[test]
    fn other_environments_and_loopback_start_without_texts() {
        let none = legal(None, None);
        assert_eq!(check("production", "http://localhost:8000", &none, files), Ok(()));
        for env in ["demo", "local", "testing", "staging"] {
            assert_eq!(check(env, "https://erp.example.test", &none, files), Ok(()), "{env}");
        }
    }
}
