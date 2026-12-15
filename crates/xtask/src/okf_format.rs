//! Conformance of the OKF bundle `okf/` with the Open Knowledge Format
//! (okf/ops/okf-format.md), run by `cargo xtask okf-index`.
//!
//! Found 2026-12-15: OKF moved to v0.3 while the bundle still declared
//! v0.2, and the line reader of `crate::frontmatter` had let through front
//! matter that is no YAML (an unquoted `: ` in a value), sources without
//! `resource`, a status outside the vocabulary and a path that resolved only
//! by the v0.2 rule. This check parses the front matter as YAML 1.2 and
//! applies the rules of the spec version pinned in [`OKF_VERSION`], so each
//! of these classes fails in CI instead of a consumer skipping the page.

use std::collections::BTreeSet;

use yaml_rust2::{Yaml, YamlLoader};

/// The OKF version the bundle follows; `okf/index.md` must declare it.
pub const OKF_VERSION: &str = "0.3";

/// Keys the spec defines for a concept (§4.1, §5, §10).
const CONCEPT_KEYS: &[&str] = &[
    "type",
    "title",
    "description",
    "resource",
    "tags",
    "sources",
    "usage_window",
    "generated",
    "verified",
    "status",
    "superseded_by",
    "stale_after",
    "runtime",
    "parameters",
    "executor",
    "attester",
    "computation",
];

/// Keys the spec defines for the bundle root `index.md` (§8.1).
const ROOT_KEYS: &[&str] = &["okf_version", "title", "description", "license"];

/// Our own top-level keys without the `x-` prefix (§4.1 SHOULD), each with
/// the reason it stays. A new one is added here on purpose or gets `x-ulb-`.
const EXTENSIONS: &[(&str, &str)] = &[
    ("date", "log-entry: when the change happened (crate::log)"),
    ("kind", "log-entry: Decision, Code, Fix, ... (crate::log)"),
    ("issues", "log-entry: the issues of the change"),
    (
        "recurring",
        "log-entry: done record of a recurring task (crate::queue::recurring)",
    ),
];

const STATUSES: &[&str] = &["draft", "stable", "deprecated"];

/// Every finding in the tracked files below `okf/`: `files` are path and
/// text (others are ignored).
pub fn check(files: &[(String, String)]) -> Vec<String> {
    let paths: BTreeSet<&str> = files.iter().filter_map(|(path, _)| path.strip_prefix("okf/")).collect();
    files
        .iter()
        .filter_map(|(path, text)| Some((path.strip_prefix("okf/")?, text)))
        .filter(|(rel, _)| is_markdown(rel) && !rel.split('/').any(|part| part.starts_with('.')))
        .flat_map(|(rel, text)| {
            check_file(rel, text, &paths)
                .into_iter()
                .map(move |problem| format!("okf/{rel}: {problem}"))
        })
        .collect()
}

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "the convention is lower-case .md"
)]
fn is_markdown(rel: &str) -> bool {
    rel.ends_with(".md")
}

/// The findings of one Markdown file; `rel` is its path below `okf/`.
fn check_file(rel: &str, text: &str, paths: &BTreeSet<&str>) -> Vec<String> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let reserved = name == "index.md" || name == "log.md";
    if reserved && rel != "index.md" {
        return if text.starts_with("---\n") {
            vec![format!(
                "{name} below the bundle root has no front matter (OKF {OKF_VERSION} §8, §9)"
            )]
        } else {
            vec![]
        };
    }
    let (map, body) = match parse(text) {
        Ok(parsed) => parsed,
        Err(problem) => return vec![problem],
    };
    let mut problems = if rel == "index.md" {
        check_root(&map)
    } else {
        check_concept(&map)
    };
    let context = Context { rel, paths };
    problems.extend(check_paths(&map, &context));
    problems.extend(check_body(body, &map, &context));
    problems
}

/// Front matter as a YAML mapping, and the body.
fn parse(text: &str) -> Result<(Yaml, &str), String> {
    let rest = text.strip_prefix("---\n").ok_or(format!(
        "must start with a front matter block (---) (OKF {OKF_VERSION} §4)"
    ))?;
    let (front, body) = rest
        .split_once("\n---\n")
        .or_else(|| rest.strip_suffix("\n---").map(|front| (front, "")))
        .ok_or("front matter is not closed with ---")?;
    let docs = YamlLoader::load_from_str(front)
        .map_err(|error| format!("front matter is no YAML: {error} (OKF {OKF_VERSION} §4)"))?;
    match docs.into_iter().next() {
        Some(map @ Yaml::Hash(_)) => Ok((map, body)),
        _ => Err(format!("front matter is no YAML mapping (OKF {OKF_VERSION} §4)")),
    }
}

/// Bundle metadata of `okf/index.md` (§8.1).
fn check_root(map: &Yaml) -> Vec<String> {
    let mut problems = unknown_keys(map, ROOT_KEYS);
    match &map["okf_version"] {
        Yaml::String(version) if version == OKF_VERSION => {}
        Yaml::String(version) => problems.push(format!(
            "okf_version is {version:?}; the bundle follows OKF {OKF_VERSION} (crate::okf_format::OKF_VERSION)"
        )),
        _ => problems.push(format!(
            "needs okf_version: \"{OKF_VERSION}\", quoted (OKF {OKF_VERSION} §8.1)"
        )),
    }
    problems.extend(required_text(map, &["title", "description"]));
    problems
}

/// The frontmatter families of a concept (§4.1, §5).
fn check_concept(map: &Yaml) -> Vec<String> {
    let mut problems = unknown_keys(map, CONCEPT_KEYS);
    problems.extend(required_text(map, &["type"]));
    problems.extend(check_tags(&map["tags"]));
    problems.extend(check_status(map));
    problems.extend(check_generated(&map["generated"]));
    problems.extend(check_verified(&map["verified"]));
    problems.extend(timestamp("stale_after", &map["stale_after"]));
    problems.extend(check_window("usage_window", &map["usage_window"]));
    problems.extend(check_sources(map));
    problems
}

/// Keys that are neither in `allowed`, nor `x-` keys, nor declared in [`EXTENSIONS`].
fn unknown_keys(map: &Yaml, allowed: &[&str]) -> Vec<String> {
    let Yaml::Hash(hash) = map else { return vec![] };
    hash.keys()
        .filter_map(|key| key.as_str())
        .filter(|key| {
            !allowed.contains(key) && !key.starts_with("x-") && !EXTENSIONS.iter().any(|(name, _)| name == key)
        })
        .map(|key| {
            format!("key {key} is not in OKF {OKF_VERSION}; name it x-ulb-{key} or declare it in EXTENSIONS of crate::okf_format (§4.1)")
        })
        .collect()
}

fn required_text(map: &Yaml, keys: &[&str]) -> Vec<String> {
    keys.iter()
        .filter(|key| map[**key].as_str().is_none_or(|value| value.trim().is_empty()))
        .map(|key| format!("front matter has no {key} (OKF {OKF_VERSION} §4.1, §8.1)"))
        .collect()
}

fn check_tags(tags: &Yaml) -> Option<String> {
    match tags {
        Yaml::BadValue | Yaml::Null => None,
        Yaml::Array(items) if items.iter().all(|item| item.as_str().is_some()) => None,
        _ => Some(format!(
            "tags is a YAML list of strings, such as [a, b] (OKF {OKF_VERSION} §4.1)"
        )),
    }
}

fn check_status(map: &Yaml) -> Vec<String> {
    let status = &map["status"];
    let mut problems = Vec::new();
    if !status.is_badvalue() && !status.as_str().is_some_and(|value| STATUSES.contains(&value)) {
        problems.push(format!(
            "status is draft, stable or deprecated; consumers read any other value as not current (OKF {OKF_VERSION} §5.4)"
        ));
    }
    if !map["superseded_by"].is_badvalue() && status.as_str() != Some("deprecated") {
        problems.push(format!(
            "superseded_by needs status: deprecated (OKF {OKF_VERSION} §5.4)"
        ));
    }
    problems
}

fn check_generated(generated: &Yaml) -> Vec<String> {
    if generated.is_badvalue() {
        return vec![];
    }
    if generated.as_hash().is_none() {
        return vec![format!("generated is a mapping {{ by, at }} (OKF {OKF_VERSION} §5.2)")];
    }
    let mut problems: Vec<String> = actor("generated.by", &generated["by"], true).into_iter().collect();
    problems.extend(timestamp("generated.at", &generated["at"]));
    problems
}

fn check_verified(verified: &Yaml) -> Vec<String> {
    let events = match verified {
        Yaml::BadValue => return vec![],
        Yaml::Array(events) => events.clone(),
        single => vec![single.clone()],
    };
    events
        .iter()
        .flat_map(|event| {
            if event.as_hash().is_none() || event["at"].is_badvalue() {
                return vec![format!("each verified event needs by and at (OKF {OKF_VERSION} §5.2)")];
            }
            let mut problems: Vec<String> = actor("verified.by", &event["by"], true).into_iter().collect();
            problems.extend(timestamp("verified.at", &event["at"]));
            problems
        })
        .collect()
}

fn check_window(field: &str, window: &Yaml) -> Vec<String> {
    if window.is_badvalue() {
        return vec![];
    }
    if window.as_hash().is_none() {
        return vec![format!("{field} is a mapping {{ from, to }} (OKF {OKF_VERSION} §5.1)")];
    }
    // Both ends are required: an absent one is checked like a null value.
    ["from", "to"]
        .iter()
        .map(|key| (key, &window[*key]))
        .filter_map(|(key, value)| {
            timestamp(
                &format!("{field}.{key}"),
                if value.is_badvalue() { &Yaml::Null } else { value },
            )
        })
        .collect()
}

/// `sources` (§5.1): a list of mappings with `resource`, unique ids,
/// actors, timestamps, and a window for every usage count.
fn check_sources(map: &Yaml) -> Vec<String> {
    let sources = match &map["sources"] {
        Yaml::BadValue | Yaml::Null => return vec![],
        Yaml::Array(sources) => sources,
        _ => return vec![format!("sources is a YAML list (OKF {OKF_VERSION} §5.1)")],
    };
    let mut problems = Vec::new();
    let mut ids = BTreeSet::new();
    for source in sources {
        let label = source["id"].as_str().unwrap_or("?");
        if source["resource"].as_str().is_none_or(|value| value.trim().is_empty()) {
            problems.push(format!(
                "source {label} has no resource; consumers ignore it (OKF {OKF_VERSION} §5.1)"
            ));
        }
        if let Some(id) = source["id"].as_str()
            && !ids.insert(id)
        {
            problems.push(format!("source id {id} is not unique (OKF {OKF_VERSION} §5.1)"));
        }
        problems.extend(actor("sources.author", &source["author"], false));
        problems.extend(timestamp("sources.last_modified", &source["last_modified"]));
        problems.extend(check_window("sources.usage_window", &source["usage_window"]));
        if !source["usage_count"].is_badvalue()
            && source["usage_window"].is_badvalue()
            && map["usage_window"].is_badvalue()
        {
            problems.push(format!(
                "source {label} has usage_count but no usage_window (OKF {OKF_VERSION} §5.1)"
            ));
        }
    }
    problems
}

/// An actor (§7): `<producer>/<version>` or `<scheme>:<id>`. Absent is
/// fine unless `required`.
fn actor(field: &str, value: &Yaml, required: bool) -> Option<String> {
    let problem = || {
        Some(format!(
            "{field} is an actor, <producer>/<version> or <scheme>:<id> such as human:<id> (OKF {OKF_VERSION} §7)"
        ))
    };
    let Some(text) = value.as_str() else {
        return if value.is_badvalue() && !required {
            None
        } else {
            problem()
        };
    };
    if text.contains(char::is_whitespace) {
        return problem();
    }
    let scheme = text
        .split_once(':')
        .filter(|(scheme, id)| !scheme.is_empty() && !id.is_empty() && scheme.chars().all(|c| c.is_ascii_lowercase()));
    let tool = text
        .split_once('/')
        .filter(|(name, version)| !name.is_empty() && !version.is_empty());
    if scheme.is_some() || tool.is_some() {
        None
    } else {
        problem()
    }
}

/// A timestamp key (§5): absent, or an RFC 3339 date-time with an offset,
/// or a full date.
fn timestamp(field: &str, value: &Yaml) -> Option<String> {
    if value.is_badvalue() {
        return None;
    }
    value.as_str().filter(|text| is_timestamp(text)).map_or_else(
        || {
            Some(format!(
                "{field} is an RFC 3339 date-time with offset, such as 2026-06-30T14:00:00Z, or a date such as 2026-06-30 (OKF {OKF_VERSION} §5)"
            ))
        },
        |_| None,
    )
}

/// Whether `text` is `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM:SS[.f](Z|±HH:MM)`.
fn is_timestamp(text: &str) -> bool {
    let Some((date, time)) = text.split_at_checked(10) else {
        return false;
    };
    if !shape(date, "dddd-dd-dd") {
        return false;
    }
    let Some(time) = time.strip_prefix(['T', 't']) else {
        return time.is_empty();
    };
    let Some((clock, rest)) = time.split_at_checked(8) else {
        return false;
    };
    let rest = rest.strip_prefix('.').map_or(rest, |fraction| {
        fraction.trim_start_matches(|c: char| c.is_ascii_digit())
    });
    shape(clock, "dd:dd:dd") && (rest == "Z" || rest == "z" || shape(&rest.replace('-', "+"), "+dd:dd"))
}

/// Whether `text` matches `pattern`, where `d` is a digit and any other
/// character stands for itself.
fn shape(text: &str, pattern: &str) -> bool {
    text.len() == pattern.len()
        && text
            .chars()
            .zip(pattern.chars())
            .all(|(c, p)| if p == 'd' { c.is_ascii_digit() } else { c == p })
}

/// The file being checked and every path below `okf/`.
struct Context<'a> {
    rel: &'a str,
    paths: &'a BTreeSet<&'a str>,
}

impl Context<'_> {
    /// Where an in-bundle `target` points (§6): `None` for a URL or a value
    /// with white space (a scope descriptor), otherwise the problem if it
    /// leaves the bundle or names no file or directory.
    fn resolve(&self, target: &str) -> Option<Result<(), String>> {
        let target = target.split('#').next().unwrap_or(target);
        let has_scheme = target.split_once(':').is_some_and(|(scheme, _)| {
            !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        });
        if target.is_empty() || has_scheme || target.contains(char::is_whitespace) {
            return None;
        }
        let dir = self.rel.rsplit_once('/').map_or("", |(dir, _)| dir);
        let joined = target
            .strip_prefix('/')
            .map_or_else(|| format!("{dir}/{target}"), str::to_owned);
        let Some(path) = normalize(&joined) else {
            return Some(Err(format!(
                "{target} points outside the bundle (OKF {OKF_VERSION} §6)"
            )));
        };
        let exists = path.is_empty()
            || self.paths.contains(path.as_str())
            || self.paths.iter().any(|known| known.starts_with(&format!("{path}/")));
        Some(if exists {
            Ok(())
        } else {
            Err(format!(
                "{target} resolves to okf/{path}, which does not exist; a path without a leading / resolves from the file's directory (OKF {OKF_VERSION} §6)"
            ))
        })
    }
}

/// `a/./b/../c` becomes `a/c`; `None` when it climbs above the root.
fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

/// Path fields (§6.2) that name a file of the bundle must resolve.
fn check_paths(map: &Yaml, context: &Context<'_>) -> Vec<String> {
    let sources = map["sources"].as_vec().map(Vec::as_slice).unwrap_or_default();
    let values = [&map["resource"], &map["superseded_by"], &map["computation"]]
        .into_iter()
        .chain(sources.iter().map(|source| &source["resource"]))
        .chain(["executor", "attester"].iter().map(|key| &map[*key]["resource"]));
    values
        .filter_map(Yaml::as_str)
        .filter_map(|value| context.resolve(value)?.err())
        .collect()
}

/// Links (§6.1) and footnotes (§5.1) of the body, outside code.
fn check_body(body: &str, map: &Yaml, context: &Context<'_>) -> Vec<String> {
    let ids: BTreeSet<&str> = map["sources"]
        .as_vec()
        .map(|sources| sources.iter().filter_map(|source| source["id"].as_str()).collect())
        .unwrap_or_default();
    let mut problems = Vec::new();
    for line in prose_lines(body) {
        let line = strip_code_spans(line);
        for target in link_targets(&line) {
            if let Some(Err(problem)) = context.resolve(target) {
                problems.push(format!("link {problem}"));
            }
        }
        for label in footnote_labels(&line) {
            if !ids.contains(label) {
                problems.push(format!(
                    "footnote [^{label}] has no sources entry with that id (OKF {OKF_VERSION} §5.1)"
                ));
            }
        }
    }
    problems
}

/// The lines of `body` outside fenced code blocks.
fn prose_lines(body: &str) -> impl Iterator<Item = &str> {
    let mut fence: Option<&str> = None;
    body.lines().filter(move |line| {
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|marker| trimmed.starts_with(marker));
        match (fence, marker) {
            (None, Some(marker)) => {
                fence = Some(marker);
                false
            }
            (Some(open), Some(marker)) if open == marker => {
                fence = None;
                false
            }
            (None, None) => true,
            _ => false,
        }
    })
}

/// `line` without inline code spans.
fn strip_code_spans(line: &str) -> String {
    line.split('`').step_by(2).collect::<Vec<_>>().join(" ")
}

/// The targets of `[text](target)` links.
fn link_targets(line: &str) -> Vec<&str> {
    line.match_indices("](")
        .filter_map(|(at, _)| {
            let rest = &line[at + 2..];
            let end = rest.find([')', ' '])?;
            Some(&rest[..end])
        })
        .collect()
}

/// The labels of `[^label]` footnote references and definitions.
fn footnote_labels(line: &str) -> Vec<&str> {
    line.match_indices("[^")
        .filter_map(|(at, _)| {
            let rest = &line[at + 2..];
            Some(&rest[..rest.find(']')?])
        })
        .collect()
}

#[cfg(test)]
#[path = "okf_format_tests.rs"]
mod tests;
