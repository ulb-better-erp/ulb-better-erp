//! Bundle `requirements` (#71, first slice #72; ANF-01, ANF-07): requirement
//! documents free of the web framework (`okf/architecture/requirements.md`).
//!
//! * A requirement's content is a list of [`Section`]s with stable keys
//!   (`1`, `2.1`) in ascending order; each holds a heading, a text and
//!   images ([`check_content`]).
//! * An [`Image`] names a file of the requirement's space and carries
//!   [`Marker`]s (arrow, circle, rectangle) as vectors over it (ANF-07):
//!   numbers and a short label, never markup, so the client draws them.
//! * A saved change is the next version; [`changes`] says which sections a
//!   version added, changed or removed against the one before.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

pub mod chain;
pub mod parties;

#[cfg(test)]
mod lib_tests;

/// The bundle's key.
pub const KEY: &str = "requirements";

/// The artifact type of requirements: `REQ-12`.
pub const PREFIX: &str = "REQ";

/// Longest title, in characters.
pub const MAX_TITLE_CHARS: usize = 200;
/// Most sections of one version [V]: a requirement document, not a book.
pub const MAX_SECTIONS: usize = 100;
/// Longest heading of a section, in characters.
pub const MAX_HEADING_CHARS: usize = 200;
/// Longest text of a section, in characters.
pub const MAX_TEXT_CHARS: usize = 20_000;
/// Most images of one section.
pub const MAX_IMAGES: usize = 10;
/// Most markers on one image.
pub const MAX_MARKERS: usize = 20;
/// Longest marker label and image description, in characters.
pub const MAX_LABEL_CHARS: usize = 80;
/// Deepest section key: `2.1.3`.
pub const MAX_KEY_DEPTH: usize = 3;
/// Highest number of one part of a key.
pub const MAX_KEY_PART: u32 = 999;
/// Longest name of an intake (#74), in characters.
pub const MAX_INTAKE_NAME_CHARS: usize = 120;
/// Coordinates of markers are per mille of the image's width and height,
/// so a marker stays in place at any size the image is drawn.
pub const SCALE: u16 = 1000;

/// A text that may come as `null`: the web framework turns an empty
/// string of a request into `null`, so an empty heading arrives as one.
fn text_or_null<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

/// The shape of a marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// An arrow from `from` to `to`, pointing at `to`.
    Arrow,
    /// An ellipse inside the box of `from` and `to`.
    Circle,
    /// A rectangle with the corners `from` and `to`.
    Rect,
}

/// A point on an image, per mille of its width (`x`) and height (`y`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub x: u16,
    pub y: u16,
}

/// A marker drawn over an image (ANF-07).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Marker {
    pub shape: Shape,
    pub from: Point,
    pub to: Point,
    /// A short label shown next to the marker; may be empty.
    #[serde(default, deserialize_with = "text_or_null")]
    pub label: String,
}

/// An image in a section: a file of the requirement's space and its
/// markers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Image {
    pub file_id: u64,
    /// What the image shows, for screen readers.
    #[serde(default, deserialize_with = "text_or_null")]
    pub alt: String,
    #[serde(default)]
    pub markers: Vec<Marker>,
}

/// One numbered section of a requirement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    /// `1`, `2`, `2.1`: stable across versions.
    pub key: String,
    #[serde(default, deserialize_with = "text_or_null")]
    pub heading: String,
    #[serde(default, deserialize_with = "text_or_null")]
    pub text: String,
    #[serde(default)]
    pub images: Vec<Image>,
}

/// The parts of a key, or `None` for a key that is not `1`, `2.1` or
/// `2.1.3` with parts from 1 to [`MAX_KEY_PART`] and no leading zero.
#[must_use]
pub fn key_parts(key: &str) -> Option<Vec<u32>> {
    let parts: Vec<&str> = key.split('.').collect();
    if parts.len() > MAX_KEY_DEPTH {
        return None;
    }
    parts
        .into_iter()
        .map(|part| {
            let digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()) && !part.starts_with('0');
            digits
                .then(|| part.parse::<u32>().ok())
                .flatten()
                .filter(|number| *number <= MAX_KEY_PART)
        })
        .collect()
}

/// Orders two valid keys as numbers part by part: `2` < `2.1` < `10`.
#[must_use]
pub fn compare_keys(a: &str, b: &str) -> Ordering {
    key_parts(a).cmp(&key_parts(b))
}

fn chars(text: &str) -> usize {
    text.chars().count()
}

/// Checks a title: trimmed, 1 to [`MAX_TITLE_CHARS`] characters, no
/// control characters.
///
/// # Errors
///
/// The German reason.
pub fn check_title(title: &str) -> Result<String, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Der Titel fehlt.".to_owned());
    }
    if chars(title) > MAX_TITLE_CHARS {
        return Err(format!("Der Titel hat mehr als {MAX_TITLE_CHARS} Zeichen."));
    }
    if title.chars().any(char::is_control) {
        return Err("Der Titel enthält Steuerzeichen.".to_owned());
    }
    Ok(title.to_owned())
}

/// The name of a space's intake (#74), as submitters see it: trimmed, not
/// empty, at most [`MAX_INTAKE_NAME_CHARS`] characters, no control
/// characters.
///
/// # Errors
///
/// The German reason.
pub fn check_intake_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Der Name fehlt.".to_owned());
    }
    if chars(name) > MAX_INTAKE_NAME_CHARS {
        return Err(format!("Der Name hat mehr als {MAX_INTAKE_NAME_CHARS} Zeichen."));
    }
    if name.chars().any(char::is_control) {
        return Err("Der Name enthält Steuerzeichen.".to_owned());
    }
    Ok(name.to_owned())
}

/// What a submission from outside the team (#74) may not carry: images,
/// which are files of the space a submitter cannot read. One problem per
/// section with images.
#[must_use]
pub fn submission_problems(sections: &[Section]) -> Vec<String> {
    sections
        .iter()
        .enumerate()
        .filter(|(_, section)| !section.images.is_empty())
        .map(|(index, _)| {
            format!("sections.{index}.images: Eine Einreichung trägt keine Bilder; das Team ergänzt sie.")
        })
        .collect()
}

fn check_marker(at: &str, marker: &Marker, problems: &mut Vec<String>) {
    for (name, point) in [("from", marker.from), ("to", marker.to)] {
        if point.x > SCALE || point.y > SCALE {
            problems.push(format!("{at}.{name}: liegt außerhalb des Bildes (0 bis {SCALE})."));
        }
    }
    if marker.from == marker.to {
        problems.push(format!("{at}: Anfang und Ende sind derselbe Punkt."));
    }
    if chars(&marker.label) > MAX_LABEL_CHARS {
        problems.push(format!("{at}.label: hat mehr als {MAX_LABEL_CHARS} Zeichen."));
    }
    if marker.label.chars().any(char::is_control) {
        problems.push(format!("{at}.label: enthält Steuerzeichen."));
    }
}

fn check_image(at: &str, image: &Image, problems: &mut Vec<String>) {
    if image.file_id == 0 {
        problems.push(format!("{at}.file_id: nennt keine Datei."));
    }
    if image.alt.trim().is_empty() {
        problems.push(format!("{at}.alt: Die Bildbeschreibung fehlt."));
    }
    if chars(&image.alt) > MAX_LABEL_CHARS {
        problems.push(format!("{at}.alt: hat mehr als {MAX_LABEL_CHARS} Zeichen."));
    }
    if image.markers.len() > MAX_MARKERS {
        problems.push(format!("{at}.markers: mehr als {MAX_MARKERS} Markierungen."));
    }
    for (index, marker) in image.markers.iter().enumerate() {
        check_marker(&format!("{at}.markers.{index}"), marker, problems);
    }
}

fn check_section(at: &str, section: &Section, problems: &mut Vec<String>) {
    if key_parts(&section.key).is_none() {
        problems.push(format!(
            "{at}.key: „{}“ ist keine Nummer wie 2 oder 2.1 (höchstens {MAX_KEY_DEPTH} Stufen, je 1 bis {MAX_KEY_PART}).",
            section.key.chars().take(20).collect::<String>()
        ));
    }
    if section.heading.trim().is_empty() && section.text.trim().is_empty() {
        problems.push(format!("{at}: Überschrift und Text fehlen."));
    }
    if chars(&section.heading) > MAX_HEADING_CHARS {
        problems.push(format!("{at}.heading: hat mehr als {MAX_HEADING_CHARS} Zeichen."));
    }
    if section.heading.chars().any(char::is_control) {
        problems.push(format!("{at}.heading: enthält Steuerzeichen."));
    }
    if chars(&section.text) > MAX_TEXT_CHARS {
        problems.push(format!("{at}.text: hat mehr als {MAX_TEXT_CHARS} Zeichen."));
    }
    if section.images.len() > MAX_IMAGES {
        problems.push(format!("{at}.images: mehr als {MAX_IMAGES} Bilder."));
    }
    for (index, image) in section.images.iter().enumerate() {
        check_image(&format!("{at}.images.{index}"), image, problems);
    }
}

/// Reads and checks a version's sections from JSON: every problem at once,
/// each as `path: reason` in German. Unknown fields are refused, not
/// dropped. Headings and texts are trimmed.
///
/// # Errors
///
/// Every problem found.
pub fn check_content(value: &serde_json::Value) -> Result<Vec<Section>, Vec<String>> {
    let mut sections: Vec<Section> =
        serde_json::from_value(value.clone()).map_err(|error| vec![format!("sections: {error}")])?;
    let mut problems = Vec::new();
    if sections.is_empty() {
        problems.push("sections: Eine Anforderung braucht mindestens einen Abschnitt.".to_owned());
    }
    if sections.len() > MAX_SECTIONS {
        problems.push(format!("sections: mehr als {MAX_SECTIONS} Abschnitte."));
    }
    let mut seen = BTreeSet::new();
    for (index, section) in sections.iter_mut().enumerate() {
        section.heading = section.heading.trim().to_owned();
        section.text = section.text.trim().to_owned();
        let at = format!("sections.{index}");
        check_section(&at, section, &mut problems);
        if !seen.insert(section.key.clone()) {
            problems.push(format!("{at}.key: {} kommt doppelt vor.", section.key));
        }
    }
    for (index, pair) in sections.windows(2).enumerate() {
        let valid = key_parts(&pair[0].key).is_some() && key_parts(&pair[1].key).is_some();
        if valid && compare_keys(&pair[0].key, &pair[1].key) == Ordering::Greater {
            problems.push(format!(
                "sections.{}.key: {} steht nach {}; die Abschnitte sind aufsteigend nummeriert.",
                index + 1,
                pair[1].key,
                pair[0].key
            ));
        }
    }
    if problems.is_empty() {
        Ok(sections)
    } else {
        Err(problems)
    }
}

/// The files a version's images name, sorted, each once.
#[must_use]
pub fn files_of(sections: &[Section]) -> Vec<u64> {
    let files: BTreeSet<u64> = sections
        .iter()
        .flat_map(|section| section.images.iter().map(|image| image.file_id))
        .collect();
    files.into_iter().collect()
}

/// What a version changed against the one before, by section key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Changes {
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
}

impl Changes {
    /// Whether the version changed no section.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.changed.is_empty() && self.removed.is_empty()
    }
}

/// The sections `new` added, changed or removed against `old`, each in
/// key order.
#[must_use]
pub fn changes(old: &[Section], new: &[Section]) -> Changes {
    let find = |sections: &[Section], key: &str| sections.iter().find(|section| section.key == key).cloned();
    let mut result = Changes::default();
    for section in new {
        match find(old, &section.key) {
            None => result.added.push(section.key.clone()),
            Some(before) if before != *section => result.changed.push(section.key.clone()),
            Some(_) => {}
        }
    }
    result.removed = old
        .iter()
        .filter(|section| find(new, &section.key).is_none())
        .map(|section| section.key.clone())
        .collect();
    result
}

/// How the newest version stands to the released one, in German, for the
/// line under the title: `None` while nothing was released or the newest
/// is the released one.
#[must_use]
pub fn release_note(current: u32, released: Option<u32>) -> Option<String> {
    match released {
        None => None,
        Some(released) if released >= current => None,
        Some(released) => Some(format!(
            "Umgesetzt wird Version {released}. Version {current} wartet noch auf Freigabe."
        )),
    }
}
