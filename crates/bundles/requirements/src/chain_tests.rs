use super::*;

fn requests(list: &[(bool, bool)]) -> Vec<Request> {
    list.iter()
        .map(|&(merged, review_app)| Request { merged, review_app })
        .collect()
}

#[test]
fn a_work_item_without_anything_is_released_only() {
    assert_eq!(item_stage(&Item::default()), Stage::Released);
}

#[test]
fn a_move_by_hand_or_a_merge_request_starts_a_work_item() {
    let moved = Item {
        moved: true,
        ..Item::default()
    };
    let requested = Item {
        requests: requests(&[(false, false)]),
        ..Item::default()
    };
    assert_eq!(item_stage(&moved), Stage::InProgress);
    assert_eq!(item_stage(&requested), Stage::InProgress);
}

#[test]
fn a_review_app_or_a_merge_puts_a_work_item_on_test() {
    let review = Item {
        requests: requests(&[(false, false), (false, true)]),
        ..Item::default()
    };
    let merged = Item {
        requests: requests(&[(false, false), (true, false)]),
        ..Item::default()
    };
    assert_eq!(item_stage(&review), Stage::OnTest);
    assert_eq!(item_stage(&merged), Stage::OnTest);
}

#[test]
fn production_makes_only_a_merged_work_item_live() {
    let open = Item {
        requests: requests(&[(false, true)]),
        production: true,
        ..Item::default()
    };
    let merged = Item {
        requests: requests(&[(true, false)]),
        production: true,
        ..Item::default()
    };
    let nothing = Item {
        production: true,
        ..Item::default()
    };
    assert_eq!(item_stage(&open), Stage::OnTest);
    assert_eq!(item_stage(&merged), Stage::Live);
    assert_eq!(item_stage(&nothing), Stage::Released);
}

#[test]
fn a_work_item_closed_by_hand_is_live() {
    assert_eq!(
        item_stage(&Item {
            closed: true,
            ..Item::default()
        }),
        Stage::Live
    );
}

#[test]
fn an_unreleased_section_is_submitted_whatever_was_built() {
    assert_eq!(section_stage(false, &[Stage::Live]), Stage::Submitted);
    assert_eq!(section_stage(false, &[]), Stage::Submitted);
}

#[test]
fn a_released_section_follows_its_least_advanced_work_item() {
    assert_eq!(section_stage(true, &[]), Stage::Released);
    assert_eq!(section_stage(true, &[Stage::Released]), Stage::Released);
    assert_eq!(section_stage(true, &[Stage::Live, Stage::OnTest]), Stage::OnTest);
    assert_eq!(section_stage(true, &[Stage::Live, Stage::Live]), Stage::Live);
}

#[test]
fn one_started_work_item_makes_a_section_in_progress() {
    assert_eq!(section_stage(true, &[Stage::Released, Stage::Live]), Stage::InProgress);
    assert_eq!(
        section_stage(true, &[Stage::InProgress, Stage::Released]),
        Stage::InProgress
    );
}

#[test]
fn every_stage_is_stored_and_read_back_with_its_own_label() {
    let labels: Vec<&str> = ALL.iter().map(|stage| stage.label()).collect();
    assert_eq!(
        labels,
        ["Eingereicht", "Freigegeben", "In Umsetzung", "Auf Test", "Live"]
    );
    for stage in ALL {
        assert_eq!(Stage::parse(stage.as_str()), Some(stage));
    }
    let texts: Vec<&str> = ALL.iter().map(|stage| stage.as_str()).collect();
    assert_eq!(texts, ["submitted", "released", "in_progress", "on_test", "live"]);
    assert_eq!(Stage::parse("done"), None);
}

#[test]
fn the_feedback_names_the_requirement_the_section_and_the_stage() {
    assert_eq!(
        feedback("Export", "2.1", " Filter ", Stage::OnTest),
        "Export: Abschnitt 2.1 „Filter“ ist jetzt Auf Test."
    );
    assert_eq!(
        feedback("Export", "3", "  ", Stage::Live),
        "Export: Abschnitt 3 ist jetzt Live."
    );
}

#[test]
fn only_a_released_section_without_work_items_beside_started_ones_is_incomplete() {
    assert!(incomplete(true, 0, true));
    assert!(!incomplete(false, 0, true), "not released: submitted is no guess");
    assert!(!incomplete(true, 1, true), "linked: the stage follows its items");
    assert!(
        !incomplete(true, 0, false),
        "nothing started anywhere: released is true"
    );
    assert_eq!(INCOMPLETE, "Stand unvollständig");
}

fn at(name: &str, item: Stage) -> Place<'_> {
    Place {
        name,
        url: Some("https://example.org"),
        available: true,
        production: false,
        open_review_app: false,
        item,
    }
}

#[test]
fn a_section_on_test_is_seen_on_the_review_app_of_an_open_merge_request_first() {
    let staging = at("staging", Stage::OnTest);
    let review = Place {
        url: Some("https://review.example.org"),
        open_review_app: true,
        ..at("review/teil-1", Stage::OnTest)
    };
    assert_eq!(
        place(Stage::OnTest, &[staging, review]),
        Some(("review/teil-1", "https://review.example.org"))
    );
    assert_eq!(
        place(Stage::OnTest, &[staging]),
        Some(("staging", "https://example.org"))
    );
    let production = Place {
        production: true,
        ..staging
    };
    assert_eq!(
        place(Stage::OnTest, &[production]),
        None,
        "production is not where a test is seen"
    );
}

#[test]
fn a_live_section_is_seen_on_production_of_a_live_work_item() {
    let production = Place {
        production: true,
        ..at("production", Stage::Live)
    };
    let review = Place {
        open_review_app: true,
        ..at("review/x", Stage::Live)
    };
    assert_eq!(
        place(Stage::Live, &[review, production]),
        Some(("production", "https://example.org"))
    );
    assert_eq!(place(Stage::Live, &[review]), None);
}

#[test]
fn only_an_available_environment_with_an_address_of_a_work_item_at_the_stage_counts() {
    let gone = Place {
        available: false,
        ..at("staging", Stage::OnTest)
    };
    let nowhere = Place {
        url: None,
        ..at("staging", Stage::OnTest)
    };
    let other = at("staging", Stage::InProgress);
    assert_eq!(place(Stage::OnTest, &[gone, nowhere, other]), None);
}

#[test]
fn before_the_test_a_section_is_nowhere_to_see() {
    for stage in [Stage::Submitted, Stage::Released, Stage::InProgress] {
        let review = Place {
            open_review_app: true,
            ..at("review/x", stage)
        };
        let production = Place {
            production: true,
            ..at("production", stage)
        };
        assert_eq!(place(stage, &[review, production]), None, "{stage:?}");
    }
}
