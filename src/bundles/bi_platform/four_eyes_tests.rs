//! Four eyes over every short history (#1047): three people save one of
//! two contents or deploy the newest version, in every order up to five
//! steps. Whoever may deploy never wrote that content unless it was
//! deployed before, and never saved a version since the last deployed one.

use std::collections::BTreeSet;

use super::{Saved, authors_in};

#[derive(Clone, Copy)]
enum Step {
    Save { by: u64, content: u8 },
    Deploy { by: u64 },
}

fn steps() -> Vec<Step> {
    let mut all = Vec::new();
    for by in 1..=3 {
        for content in 0..2 {
            all.push(Step::Save { by, content });
        }
        all.push(Step::Deploy { by });
    }
    all
}

/// Runs `history`, checking every deploy against the rule.
fn run(history: &[Step]) {
    let mut versions: Vec<(Saved, u8)> = Vec::new();
    let mut deployed: BTreeSet<u64> = BTreeSet::new();
    for step in history {
        match *step {
            Step::Save { by, content } => {
                let number = i64::try_from(versions.len()).unwrap() + 1;
                let id = u64::try_from(number).unwrap() + 100;
                versions.push((Saved { id, number, by }, content));
            }
            Step::Deploy { by } => {
                let Some(&(target, text)) = versions.last() else {
                    continue;
                };
                let rows: Vec<Saved> = versions.iter().map(|(row, _)| *row).collect();
                let refused = authors_in(&rows, &deployed, target.number, |at| {
                    format!("content {}", versions[at].1)
                });
                let base = rows
                    .iter()
                    .filter(|row| deployed.contains(&row.id))
                    .map(|row| row.number)
                    .max()
                    .unwrap_or(0);
                let since: BTreeSet<u64> = rows.iter().filter(|row| row.number > base).map(|row| row.by).collect();
                assert!(since.is_subset(&refused), "the rule of #866 still holds");
                let reviewed = versions
                    .iter()
                    .any(|(row, content)| deployed.contains(&row.id) && *content == text);
                let wrote = versions.iter().any(|(row, content)| row.by == by && *content == text);
                let expected = since.contains(&by) || (!reviewed && wrote);
                assert_eq!(refused.contains(&by), expected, "deployer {by} of {}", target.number);
                if !refused.contains(&by) {
                    deployed.insert(target.id);
                }
            }
        }
    }
}

#[test]
fn four_eyes_hold_over_every_short_history() {
    let all = steps();
    let mut history = Vec::new();
    fn walk(all: &[Step], history: &mut Vec<Step>, left: usize) {
        run(history);
        if left == 0 {
            return;
        }
        for step in all {
            history.push(*step);
            walk(all, history, left - 1);
            history.pop();
        }
    }
    walk(&all, &mut history, 5);
}
