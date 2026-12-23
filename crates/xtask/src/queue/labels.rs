//! What the labels of an issue mean to the queue.

use super::model::{BundleInfo, Issue, LAST_WAVE};
use std::collections::BTreeMap;

pub const BLOCKS_CI: &str = "blocks-ci";
pub const BUG: &str = "bug";
pub const SECURITY: &str = "domain:security";
pub const PRIO_HIGH: &str = "prio:hoch";
pub const PRIO_LOW: &str = "prio:niedrig";
/// The owner's focus (2026-12-18: BI platform and chat for release 1):
/// first after the CI repairs, also while the nightly is red.
pub const FOCUS: &str = "fokus";
pub const FOLLOW_UP: &str = "follow-up";
pub const READY: &str = "ready";
pub const QUESTION: &str = "frage-owner";
pub const IN_PROGRESS: &str = "in progress";
/// The status label that replaces `in progress` (okf/ops/way-of-working.md).
pub const IN_WORK: &str = "status: in arbeit";
/// A requirement from a conversation with the owner, not the main task.
pub const CONVERSATION: &str = "gespräch";
pub const IN_REVIEW: &str = "in review";
/// Built; only the acceptance (the bot test round or the owner) is left, so
/// no thread builds it (2026-12-23 [V], okf/ops/way-of-working.md).
pub const WAITS_FOR_ACCEPTANCE: &str = "status: abnahme";
/// Labels of work for later: such an issue does not hold back other bundles.
pub const LATER: [&str; 2] = ["idea", "in discussion"];
pub const BUNDLE_PREFIX: &str = "bundle:";
pub const WAVE_PREFIX: &str = "wave:";
const DOMAIN_PREFIX: &str = "domain:";

/// The label families a child takes from its parent when it has none of its own.
const INHERITED: [&str; 4] = ["prio:", FOCUS, BUNDLE_PREFIX, WAVE_PREFIX];

/// Whether `issue` carries `label`; `status: in arbeit` counts as
/// `in progress`, which it replaces (okf/ops/way-of-working.md).
#[must_use]
pub fn has(issue: &Issue, label: &str) -> bool {
    issue
        .labels
        .iter()
        .any(|own| own == label || (label == IN_PROGRESS && own == IN_WORK))
}

fn values<'a>(issue: &'a Issue, prefix: &str) -> Vec<&'a str> {
    issue
        .labels
        .iter()
        .filter_map(|label| label.strip_prefix(prefix))
        .collect()
}

/// The domains of an issue, sorted.
#[must_use]
pub fn domains(issue: &Issue) -> Vec<String> {
    let mut found: Vec<String> = values(issue, DOMAIN_PREFIX).into_iter().map(str::to_owned).collect();
    found.sort();
    found
}

/// The bundle of an issue: none, one known key, or a problem.
///
/// # Errors
///
/// Several bundle labels, or a key that is not in the bundle graph.
pub fn bundle(issue: &Issue, graph: &BTreeMap<String, BundleInfo>) -> Result<Option<String>, String> {
    match values(issue, BUNDLE_PREFIX).as_slice() {
        [] => Ok(None),
        [key] if graph.contains_key(*key) => Ok(Some((*key).to_owned())),
        [key] => Err(format!("unknown bundle `{key}`")),
        _ => Err("several bundle labels".to_owned()),
    }
}

/// The wave of an issue: its label `wave:<1-9>`, else the build-order step of
/// its bundle, else the last wave.
///
/// # Errors
///
/// Several wave labels, or one that is not a number from 1 to 9.
pub fn wave(issue: &Issue, bundle: Option<&str>, graph: &BTreeMap<String, BundleInfo>) -> Result<u8, String> {
    match values(issue, WAVE_PREFIX).as_slice() {
        [] => Ok(bundle
            .and_then(|key| graph.get(key))
            .map_or(LAST_WAVE, |info| info.wave)),
        [text] => match text.parse::<u8>() {
            Ok(number @ 1..=LAST_WAVE) => Ok(number),
            _ => Err(format!("invalid wave `{text}`")),
        },
        _ => Err("several wave labels".to_owned()),
    }
}

/// The labels of a child: its own, plus each inherited family of its parent
/// that it has no label of (priority, bundle, wave).
#[must_use]
pub fn inherited(own: &[String], parent: &[String]) -> Vec<String> {
    let mut labels = own.to_vec();
    for family in INHERITED {
        if !own.iter().any(|label| label.starts_with(family)) {
            labels.extend(parent.iter().filter(|label| label.starts_with(family)).cloned());
        }
    }
    labels
}

/// The stage of an issue by its labels and why, or none when it is no candidate.
#[must_use]
pub fn stage(issue: &Issue) -> Option<(u8, &'static str)> {
    if has(issue, BLOCKS_CI) {
        Some((1, BLOCKS_CI))
    } else if has(issue, BUG) && has(issue, SECURITY) {
        Some((1, "security bug"))
    } else if has(issue, PRIO_HIGH) {
        Some((2, PRIO_HIGH))
    } else if has(issue, FOLLOW_UP) {
        Some((4, FOLLOW_UP))
    } else if has(issue, PRIO_LOW) {
        Some((4, PRIO_LOW))
    } else if has(issue, READY) {
        Some((3, "ready, Geklärt"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(labels: &[&str]) -> Issue {
        Issue {
            number: 1,
            labels: labels.iter().map(|label| (*label).to_owned()).collect(),
            ..Issue::default()
        }
    }

    fn graph() -> BTreeMap<String, BundleInfo> {
        BTreeMap::from([(
            "wiki".to_owned(),
            BundleInfo {
                depends_on: vec![],
                wave: 2,
            },
        )])
    }

    #[test]
    fn stage_follows_the_label_precedence() {
        assert_eq!(stage(&issue(&["ready", "blocks-ci"])), Some((1, "blocks-ci")));
        assert_eq!(stage(&issue(&["bug", "domain:security"])), Some((1, "security bug")));
        assert_eq!(stage(&issue(&["bug"])), None);
        assert_eq!(stage(&issue(&["domain:security"])), None);
        assert_eq!(stage(&issue(&["ready", "prio:hoch"])), Some((2, "prio:hoch")));
        assert_eq!(stage(&issue(&["prio:niedrig", "follow-up"])), Some((4, "follow-up")));
        assert_eq!(stage(&issue(&["ready", "prio:niedrig"])), Some((4, "prio:niedrig")));
        assert_eq!(stage(&issue(&["ready"])), Some((3, "ready, Geklärt")));
        assert_eq!(stage(&issue(&["feature"])), None);
    }

    #[test]
    fn bundle_label_must_be_single_and_known() {
        assert_eq!(bundle(&issue(&[]), &graph()), Ok(None));
        assert_eq!(bundle(&issue(&["bundle:wiki"]), &graph()), Ok(Some("wiki".to_owned())));
        assert_eq!(
            bundle(&issue(&["bundle:jira"]), &graph()),
            Err("unknown bundle `jira`".to_owned())
        );
        assert_eq!(
            bundle(&issue(&["bundle:wiki", "bundle:chat"]), &graph()),
            Err("several bundle labels".to_owned())
        );
    }

    #[test]
    fn wave_comes_from_the_label_then_the_build_order() {
        assert_eq!(wave(&issue(&["wave:1"]), Some("wiki"), &graph()), Ok(1));
        assert_eq!(wave(&issue(&["wave:9"]), None, &graph()), Ok(9));
        assert_eq!(wave(&issue(&[]), Some("wiki"), &graph()), Ok(2));
        assert_eq!(wave(&issue(&[]), Some("none"), &graph()), Ok(LAST_WAVE));
        assert_eq!(wave(&issue(&[]), None, &graph()), Ok(LAST_WAVE));
        assert_eq!(
            wave(&issue(&["wave:0"]), None, &graph()),
            Err("invalid wave `0`".to_owned())
        );
        assert_eq!(
            wave(&issue(&["wave:10"]), None, &graph()),
            Err("invalid wave `10`".to_owned())
        );
        assert_eq!(
            wave(&issue(&["wave:x"]), None, &graph()),
            Err("invalid wave `x`".to_owned())
        );
        assert_eq!(
            wave(&issue(&["wave:1", "wave:2"]), None, &graph()),
            Err("several wave labels".to_owned())
        );
    }

    #[test]
    fn a_child_inherits_only_the_families_it_lacks() {
        let parent = [
            "prio:hoch".to_owned(),
            "bundle:wiki".to_owned(),
            "wave:2".to_owned(),
            "ready".to_owned(),
        ];
        let child = ["wave:5".to_owned()];
        assert_eq!(inherited(&child, &parent), vec!["wave:5", "prio:hoch", "bundle:wiki"]);
        let own_prio = ["prio:niedrig".to_owned()];
        assert_eq!(
            inherited(&own_prio, &parent),
            vec!["prio:niedrig", "bundle:wiki", "wave:2"]
        );
    }

    #[test]
    fn domains_are_sorted_without_prefix() {
        assert_eq!(
            domains(&issue(&["domain:wiki", "ready", "domain:ai"])),
            vec!["ai", "wiki"]
        );
        assert!(has(&issue(&["ready"]), "ready"));
        assert!(!has(&issue(&["ready"]), "read"));
    }
}
