//! Tests of the definition checks: one case per [`DefinitionError`]
//! variant, so a new variant without a case fails `every_error_has_a_case`.

use serde_json::{Value, json};

use crate::definition::{
    Category, Definition, DefinitionError, Known, MAX_FEEDBACK_CHARS, MAX_STATES, MAX_TRANSITIONS, feedback_text,
    valid_feedback, valid_key,
};

const KNOWN: Known<'static> = Known {
    permissions: &["files.upload", "workflows.manage"],
    hooks: &["tickets.close"],
    conditions: &["approvals.approved"],
};

/// A review workflow: draft, in review, published, with a global reopen.
pub fn review() -> Value {
    json!({
        "states": [
            { "key": "draft", "label": "Entwurf", "category": "todo" },
            { "key": "review", "label": "In Prüfung", "category": "in_progress" },
            { "key": "published", "label": "Veröffentlicht", "category": "done" }
        ],
        "initial": "draft",
        "transitions": [
            { "key": "submit", "label": "Zur Prüfung", "from": ["draft"], "to": "review",
              "post_functions": [{ "type": "assign_to_actor" }] },
            { "key": "publish", "label": "Veröffentlichen", "from": ["review"], "to": "published",
              "conditions": [{ "type": "permission", "key": "workflows.manage" }, { "type": "hook", "key": "approvals.approved" }],
              "post_functions": [{ "type": "set_resolution", "value": " Erledigt " }, { "type": "hook", "key": "tickets.close" },
                { "type": "feedback", "message": "Ihre Anfrage {{artifact}} ist {{ state }}." }] },
            { "key": "reject", "label": "Zurückweisen", "from": ["review"], "to": "draft",
              "conditions": [{ "type": "assignee" }], "validators": [{ "type": "comment" }],
              "post_functions": [{ "type": "unassign" }] },
            { "key": "reopen", "label": "Wieder öffnen", "to": "draft",
              "post_functions": [{ "type": "clear_resolution" }] }
        ]
    })
}

pub fn parsed(value: &Value) -> Definition {
    match Definition::parse(value, KNOWN) {
        Ok(definition) => definition,
        Err(problems) => panic!("fixture refused: {problems:?}"),
    }
}

fn problems(value: &Value) -> Vec<DefinitionError> {
    Definition::parse(value, KNOWN).err().unwrap_or_default()
}

fn edited(change: impl FnOnce(&mut Value)) -> Value {
    let mut value = review();
    change(&mut value);
    value
}

#[test]
fn the_review_workflow_is_valid_and_keeps_its_order() {
    let definition = parsed(&review());
    let states: Vec<&str> = definition.states.iter().map(|s| s.key.as_str()).collect();
    assert_eq!(states, ["draft", "review", "published"]);
    assert_eq!(
        definition.state("review").map(|s| s.category),
        Some(Category::InProgress)
    );
    assert_eq!(definition.transition("reopen").map(|t| t.from.len()), Some(0));
    assert!(definition.transition("missing").is_none());
    assert!(definition.state("missing").is_none());
}

#[test]
fn a_definition_round_trips_through_json() {
    let definition = parsed(&review());
    let again = parsed(&serde_json::to_value(&definition).unwrap_or_default());
    assert_eq!(definition, again);
}

#[test]
fn keys_are_lower_case_words_of_at_most_48_bytes() {
    for good in ["a", "draft", "in_review", "files.upload", "s2"] {
        assert!(valid_key(good), "{good}");
    }
    for bad in ["", "Draft", "2nd", "_x", "a-b", "a b", "ä", &"a".repeat(49)] {
        assert!(!valid_key(bad), "{bad}");
    }
    assert!(valid_key(&"a".repeat(48)));
}

/// One definition per error variant; the match below is exhaustive, so a
/// new variant without a case does not compile.
fn cases() -> Vec<(Value, DefinitionError)> {
    let many_states: Vec<Value> = (0..=MAX_STATES)
        .map(|i| json!({ "key": format!("s{i}"), "label": "S", "category": "todo" }))
        .collect();
    let many_transitions: Vec<Value> = (0..=MAX_TRANSITIONS)
        .map(|i| json!({ "key": format!("t{i}"), "label": "T", "to": "draft" }))
        .collect();
    vec![
        (
            json!({ "states": [], "initial": "x" }),
            DefinitionError::Shape("missing field `transitions`".into()),
        ),
        (
            json!({ "states": [], "initial": "x", "transitions": [] }),
            DefinitionError::NoStates,
        ),
        (
            edited(|v| v["states"] = json!(many_states)),
            DefinitionError::TooManyStates,
        ),
        (
            edited(|v| v["transitions"] = json!(many_transitions)),
            DefinitionError::TooManyTransitions,
        ),
        (
            edited(|v| v["states"][0]["key"] = json!("Draft")),
            DefinitionError::BadKey("Draft".into()),
        ),
        (
            edited(|v| v["states"][1]["label"] = json!("  ")),
            DefinitionError::BadLabel("review".into()),
        ),
        (
            edited(|v| v["states"][1]["key"] = json!("draft")),
            DefinitionError::DuplicateState("draft".into()),
        ),
        (
            edited(|v| v["transitions"][1]["key"] = json!("submit")),
            DefinitionError::DuplicateTransition("submit".into()),
        ),
        (
            edited(|v| v["initial"] = json!("nowhere")),
            DefinitionError::UnknownInitial("nowhere".into()),
        ),
    ]
}

/// The cases about states named by transitions and about registrations.
fn reference_cases() -> Vec<(Value, DefinitionError)> {
    vec![
        (
            edited(|v| v["transitions"][0]["to"] = json!("nowhere")),
            DefinitionError::UnknownState("submit".into(), "nowhere".into()),
        ),
        (
            edited(|v| {
                if let Some(t) = v["transitions"].as_array_mut() {
                    t.remove(1);
                }
            }),
            DefinitionError::Unreachable("published".into()),
        ),
        (
            edited(|v| v["transitions"][1]["conditions"][0]["key"] = json!("nobody.has")),
            DefinitionError::UnknownPermission("publish".into(), "nobody.has".into()),
        ),
        (
            edited(|v| v["transitions"][1]["post_functions"][1]["key"] = json!("no.hook")),
            DefinitionError::UnknownHook("publish".into(), "no.hook".into()),
        ),
        (
            edited(|v| v["transitions"][1]["conditions"][1]["key"] = json!("no.condition")),
            DefinitionError::UnknownCondition("publish".into(), "no.condition".into()),
        ),
        (
            edited(|v| v["transitions"][1]["post_functions"][2]["message"] = json!("Stand: {{assignee}}")),
            DefinitionError::BadFeedback("publish".into()),
        ),
    ]
}

#[test]
fn every_error_has_a_case() {
    let mut covered = [false; 15];
    for (value, expected) in cases().into_iter().chain(reference_cases()) {
        let found = problems(&value);
        match &expected {
            DefinitionError::Shape(text) => {
                assert!(
                    matches!(found.as_slice(), [DefinitionError::Shape(found)] if found.contains(text.as_str())),
                    "{found:?}"
                );
            }
            _ => assert!(found.contains(&expected), "{expected:?} not in {found:?}"),
        }
        let index = match expected {
            DefinitionError::Shape(_) => 0,
            DefinitionError::NoStates => 1,
            DefinitionError::TooManyStates => 2,
            DefinitionError::TooManyTransitions => 3,
            DefinitionError::BadKey(_) => 4,
            DefinitionError::BadLabel(_) => 5,
            DefinitionError::DuplicateState(_) => 6,
            DefinitionError::DuplicateTransition(_) => 7,
            DefinitionError::UnknownInitial(_) => 8,
            DefinitionError::UnknownState(..) => 9,
            DefinitionError::Unreachable(_) => 10,
            DefinitionError::UnknownPermission(..) => 11,
            DefinitionError::UnknownHook(..) => 12,
            DefinitionError::BadFeedback(_) => 13,
            DefinitionError::UnknownCondition(..) => 14,
        };
        covered[index] = true;
        assert_ne!(expected.to_string(), "");
    }
    assert!(covered.iter().all(|c| *c), "{covered:?}");
}

#[test]
fn a_resolution_needs_a_short_text_and_from_states_must_exist() {
    let blank = edited(|v| v["transitions"][1]["post_functions"][0]["value"] = json!(" "));
    assert_eq!(problems(&blank), [DefinitionError::BadLabel("publish".into())]);
    let long = edited(|v| v["transitions"][1]["post_functions"][0]["value"] = json!("x".repeat(81)));
    assert_eq!(problems(&long), [DefinitionError::BadLabel("publish".into())]);
    let from = edited(|v| v["transitions"][0]["from"] = json!(["gone"]));
    assert!(problems(&from).contains(&DefinitionError::UnknownState("submit".into(), "gone".into())));
    let label = edited(|v| v["transitions"][0]["label"] = json!("x".repeat(81)));
    assert_eq!(problems(&label), [DefinitionError::BadLabel("submit".into())]);
    let exact = edited(|v| v["transitions"][0]["label"] = json!("ü".repeat(80)));
    assert_eq!(problems(&exact), []);
}

#[test]
fn unknown_fields_and_types_are_refused_not_ignored() {
    for value in [
        edited(|v| v["owner"] = json!("x")),
        edited(|v| v["states"][0]["colour"] = json!("red")),
        edited(|v| v["transitions"][0]["conditions"] = json!([{ "type": "anyone" }])),
        edited(|v| v["transitions"][0]["post_functions"] = json!([{ "type": "assign_to_actor", "who": 1 }])),
        edited(|v| v["states"][0]["category"] = json!("later")),
    ] {
        assert!(
            matches!(problems(&value).as_slice(), [DefinitionError::Shape(_)]),
            "{value}"
        );
    }
}

/// Every condition, validator and post-function of the fixture, with one
/// extra field, is refused: none of the tagged variants drops a field it
/// does not know (serde ignores them on unit variants, found with #38).
#[test]
fn no_tagged_variant_accepts_an_extra_field() {
    let base = review();
    let mut checked = 0;
    for (t, transition) in base["transitions"].as_array().into_iter().flatten().enumerate() {
        for list in ["conditions", "validators", "post_functions"] {
            for (i, _) in transition[list].as_array().into_iter().flatten().enumerate() {
                let value = edited(|v| v["transitions"][t][list][i]["extra"] = json!(1));
                assert!(
                    matches!(problems(&value).as_slice(), [DefinitionError::Shape(_)]),
                    "{list} {t}/{i}"
                );
                checked += 1;
            }
        }
    }
    // Every variant of the three enums occurs in the fixture.
    assert_eq!(checked, 10);
}

#[test]
fn reachability_follows_chains_and_global_transitions() {
    // draft -> review -> published only through a chain of two steps.
    let chain = edited(|v| {
        v["transitions"] = json!([
            { "key": "b", "label": "B", "from": ["review"], "to": "published" },
            { "key": "a", "label": "A", "from": ["draft"], "to": "review" }
        ]);
    });
    assert_eq!(problems(&chain), []);
    let global = edited(|v| {
        v["transitions"] = json!([
            { "key": "a", "label": "A", "to": "review" },
            { "key": "b", "label": "B", "to": "published" }
        ]);
    });
    assert_eq!(problems(&global), []);
    let island = edited(|v| {
        v["transitions"] = json!([{ "key": "b", "label": "B", "from": ["review"], "to": "published" }]);
    });
    assert_eq!(
        problems(&island),
        [
            DefinitionError::Unreachable("review".into()),
            DefinitionError::Unreachable("published".into())
        ]
    );
}

#[test]
fn exactly_the_limits_are_allowed() {
    let states: Vec<Value> = (0..MAX_STATES)
        .map(|i| json!({ "key": format!("s{i}"), "label": "S", "category": "todo" }))
        .collect();
    let transitions: Vec<Value> = (0..MAX_TRANSITIONS)
        .map(|i| json!({ "key": format!("t{i}"), "label": "T", "to": format!("s{}", i % MAX_STATES) }))
        .collect();
    let value = json!({ "states": states, "initial": "s0", "transitions": transitions });
    assert_eq!(problems(&value), []);
}

#[test]
fn a_feedback_text_is_short_closed_and_uses_known_placeholders_once() {
    let feedback = |message: Value| edited(|v| v["transitions"][1]["post_functions"][2]["message"] = message);
    let bad = [
        json!("  "),
        json!("x".repeat(MAX_FEEDBACK_CHARS + 1)),
        json!("Stand {{state"),
        json!("{{}} ist da"),
        json!("{{Artifact}}"),
    ];
    for message in bad {
        assert_eq!(
            problems(&feedback(message.clone())),
            [DefinitionError::BadFeedback("publish".into())],
            "{message}"
        );
    }
    assert_eq!(problems(&feedback(json!("ü".repeat(MAX_FEEDBACK_CHARS)))), []);
    assert_eq!(
        problems(&feedback(json!("{{transition}}: {{artifact}} {{state}} } {"))),
        []
    );
    let twice = edited(|v| {
        v["transitions"][1]["post_functions"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "type": "feedback", "message": "Noch einmal" }));
    });
    assert_eq!(problems(&twice), [DefinitionError::BadFeedback("publish".into())]);
    assert!(valid_feedback("a") && !valid_feedback("") && !valid_feedback("{{x}}"));
}

#[test]
fn a_feedback_text_fills_in_every_placeholder() {
    assert_eq!(
        feedback_text(
            " {{artifact}}: {{ transition }} -> {{state}}. ",
            "TK-4",
            "Gelöst",
            "Lösen"
        ),
        "TK-4: Lösen -> Gelöst."
    );
    assert_eq!(feedback_text("Ohne Platzhalter", "TK-4", "s", "t"), "Ohne Platzhalter");
    // Unknown or unclosed placeholders (never stored) stay as written.
    assert_eq!(
        feedback_text("{{x}} und {{state", "TK-4", "s", "t"),
        "{{x}} und {{state"
    );
}
