//! Tests of the transition rules against the review workflow of
//! `definition_tests`.

use std::collections::BTreeSet;

use crate::definition::{Definition, MAX_COMMENT_CHARS};
use crate::definition_tests::{parsed, review};
use crate::engine::{Facts, Fields, Refusal, TransitionInput, apply, available, check, feedback};

fn definition() -> Definition {
    parsed(&review())
}

fn manager() -> Facts {
    Facts {
        permissions: BTreeSet::from(["workflows.manage".to_owned()]),
        is_assignee: true,
        conditions: BTreeSet::from(["approvals.approved".to_owned()]),
        reader_only: false,
    }
}

fn with_comment(comment: &str) -> TransitionInput {
    TransitionInput {
        comment: Some(comment.to_owned()),
    }
}

fn keys(definition: &Definition, state: &str, facts: &Facts) -> Vec<String> {
    available(definition, state, facts)
        .iter()
        .map(|t| t.key.clone())
        .collect()
}

#[test]
fn the_actor_sees_only_transitions_from_the_state_whose_conditions_hold() {
    let definition = definition();
    assert_eq!(keys(&definition, "draft", &Facts::default()), ["submit", "reopen"]);
    assert_eq!(keys(&definition, "review", &Facts::default()), ["reopen"]);
    assert_eq!(keys(&definition, "review", &manager()), ["publish", "reject", "reopen"]);
    assert_eq!(keys(&definition, "published", &manager()), ["reopen"]);
}

/// The page shows a transition's button exactly when the server would run
/// it (given a comment): for every state, transition and kind of actor.
/// A condition the page and the server judge differently fails here.
#[test]
fn available_and_check_agree_for_every_state_transition_and_actor() {
    let definition = definition();
    let actors = [
        Facts::default(),
        manager(),
        Facts {
            is_assignee: true,
            ..Facts::default()
        },
        Facts {
            is_assignee: false,
            ..manager()
        },
        Facts {
            reader_only: true,
            ..manager()
        },
        Facts {
            conditions: BTreeSet::new(),
            ..manager()
        },
    ];
    for state in &definition.states {
        for facts in &actors {
            let shown = keys(&definition, &state.key, facts);
            for transition in &definition.transitions {
                let runs = check(&definition, &state.key, &transition.key, facts, &with_comment("ok")).is_ok();
                assert_eq!(
                    shown.contains(&transition.key),
                    runs,
                    "{} in {} for {facts:?}",
                    transition.key,
                    state.key
                );
            }
        }
    }
}

#[test]
fn check_refuses_in_a_fixed_order() {
    let definition = definition();
    let none = TransitionInput::default();
    assert_eq!(
        check(&definition, "draft", "fly", &manager(), &none),
        Err(Refusal::UnknownTransition("fly".into()))
    );
    assert_eq!(
        check(&definition, "draft", "publish", &Facts::default(), &none),
        Err(Refusal::NotFromState("publish".into(), "draft".into()))
    );
    let refused = check(&definition, "review", "publish", &Facts::default(), &none);
    assert_eq!(
        refused,
        Err(Refusal::Condition("publish".into(), "a permission is missing"))
    );
    assert_eq!(refused.map(|_| ()).unwrap_err().status(), 403);
    assert_eq!(
        check(&definition, "review", "reject", &Facts::default(), &none),
        Err(Refusal::Condition("reject".into(), "only the assignee may run it"))
    );
}

/// A hook condition of another bundle (`approvals.approved`, #44) holds
/// only when the facts name it: the manager without it neither sees nor
/// runs the transition.
#[test]
fn a_hook_condition_holds_only_when_its_bundle_says_so() {
    let definition = definition();
    let unapproved = Facts {
        conditions: BTreeSet::new(),
        ..manager()
    };
    assert_eq!(keys(&definition, "review", &unapproved), ["reject", "reopen"]);
    let refused = check(
        &definition,
        "review",
        "publish",
        &unapproved,
        &TransitionInput::default(),
    );
    assert_eq!(
        refused,
        Err(Refusal::Condition(
            "publish".into(),
            "a condition of the workflow does not hold"
        ))
    );
    assert_eq!(refused.map(|_| ()).unwrap_err().status(), 403);
    let other = Facts {
        conditions: BTreeSet::from(["other.condition".to_owned()]),
        ..unapproved
    };
    assert!(check(&definition, "review", "publish", &other, &TransitionInput::default()).is_err());
}

#[test]
fn check_refuses_a_bad_input_after_the_conditions() {
    let definition = definition();
    let none = TransitionInput::default();
    let missing = check(&definition, "review", "reject", &manager(), &with_comment("   "));
    assert_eq!(missing, Err(Refusal::Validator("reject".into(), "a comment")));
    assert_eq!(missing.map(|_| ()).unwrap_err().status(), 422);
    let long = "x".repeat(MAX_COMMENT_CHARS + 1);
    assert_eq!(
        check(&definition, "review", "reject", &manager(), &with_comment(&long)),
        Err(Refusal::CommentTooLong)
    );
    let exact = "ü".repeat(MAX_COMMENT_CHARS);
    assert!(check(&definition, "review", "reject", &manager(), &with_comment(&exact)).is_ok());
    assert!(check(&definition, "review", "publish", &manager(), &none).is_ok());
}

#[test]
fn every_refusal_has_a_text_and_a_status() {
    for refusal in [
        Refusal::UnknownTransition("a".into()),
        Refusal::NotFromState("a".into(), "b".into()),
        Refusal::Condition("a".into(), "x"),
        Refusal::Validator("a".into(), "x"),
        Refusal::ReaderOnly("a".into()),
        Refusal::CommentTooLong,
    ] {
        assert_ne!(refusal.to_string(), "");
        assert!(matches!(refusal.status(), 403 | 422));
    }
}

#[test]
fn post_functions_run_in_order_and_hooks_are_returned() {
    let definition = definition();
    let start = Fields {
        state: "draft".into(),
        assignee: None,
        resolution: None,
    };
    let submit = definition.transition("submit").unwrap_or_else(|| unreachable!());
    let (submitted, hooks) = apply(submit, &start, 7);
    assert_eq!(
        submitted,
        Fields {
            state: "review".into(),
            assignee: Some(7),
            resolution: None
        }
    );
    assert_eq!(hooks, Vec::<String>::new());

    let publish = definition.transition("publish").unwrap_or_else(|| unreachable!());
    let (published, hooks) = apply(publish, &submitted, 9);
    assert_eq!(
        published,
        Fields {
            state: "published".into(),
            assignee: Some(7),
            resolution: Some("Erledigt".into())
        }
    );
    assert_eq!(hooks, ["tickets.close"]);

    let reopen = definition.transition("reopen").unwrap_or_else(|| unreachable!());
    let (reopened, _) = apply(reopen, &published, 9);
    assert_eq!(
        reopened,
        Fields {
            state: "draft".into(),
            assignee: Some(7),
            resolution: None
        }
    );

    let reject = definition.transition("reject").unwrap_or_else(|| unreachable!());
    let (rejected, _) = apply(reject, &submitted, 7);
    assert_eq!(rejected.assignee, None);
    // The input fields are untouched.
    assert_eq!(start.state, "draft");
}

#[test]
fn a_comment_is_trimmed_and_blank_is_none() {
    assert_eq!(with_comment("  gut  ").comment(), Some("gut"));
    assert_eq!(with_comment(" \n ").comment(), None);
    assert_eq!(TransitionInput::default().comment(), None);
}

#[test]
fn feedback_is_filled_in_with_the_reached_state_and_absent_without_one() {
    let definition = definition();
    let publish = definition.transition("publish").unwrap();
    assert_eq!(
        feedback(&definition, publish, "TK-9").as_deref(),
        Some("Ihre Anfrage TK-9 ist Veröffentlicht.")
    );
    let submit = definition.transition("submit").unwrap();
    assert_eq!(feedback(&definition, submit, "TK-9"), None);
}

#[test]
fn a_reader_runs_no_transition_whatever_the_conditions() {
    let definition = definition();
    let reader = Facts {
        reader_only: true,
        ..manager()
    };
    for state in &definition.states {
        assert!(keys(&definition, &state.key, &reader).is_empty(), "{}", state.key);
    }
    assert_eq!(
        check(&definition, "draft", "submit", &reader, &with_comment("ok")),
        Err(Refusal::ReaderOnly("submit".into()))
    );
    assert_eq!(Refusal::ReaderOnly("submit".into()).status(), 403);
    // Unknown and wrong-state transitions keep their own answer.
    assert_eq!(
        check(&definition, "draft", "publish", &reader, &with_comment("ok")),
        Err(Refusal::NotFromState("publish".into(), "draft".into()))
    );
}
