//! Health metrics (#93, SVC-11): the check of a recorded set and the rating
//! against a target.

use serde_json::json;

use crate::health::{Direction, MAX_INDICATORS, Rating, check, rating};

// req: SVC-11.1
#[test]
fn an_indicator_is_on_target_only_on_the_good_side_of_it() {
    assert_eq!(rating(99.9, Some(99.5), Direction::Higher), Rating::OnTarget);
    assert_eq!(
        rating(99.5, Some(99.5), Direction::Higher),
        Rating::OnTarget,
        "the target itself counts"
    );
    assert_eq!(rating(99.0, Some(99.5), Direction::Higher), Rating::OffTarget);
    assert_eq!(rating(2.0, Some(3.0), Direction::Lower), Rating::OnTarget);
    assert_eq!(rating(3.0, Some(3.0), Direction::Lower), Rating::OnTarget);
    assert_eq!(rating(4.0, Some(3.0), Direction::Lower), Rating::OffTarget);
    assert_eq!(rating(4.0, None, Direction::Lower), Rating::Unrated);
}

#[test]
fn ratings_and_directions_have_words() {
    assert_eq!(
        [Rating::OnTarget, Rating::OffTarget, Rating::Unrated].map(Rating::label),
        ["im Ziel", "außerhalb des Ziels", "ohne Ziel"]
    );
    assert_eq!(Direction::parse("lower"), Some(Direction::Lower));
    assert_eq!(Direction::parse(Direction::Higher.key()), Some(Direction::Higher));
    assert_eq!(Direction::parse("up"), None);
}

#[test]
fn a_recorded_set_is_checked_whole() {
    let set = check(&json!([
        { "key": "availability", "label": "Verfügbarkeit", "value": 99.7, "unit": "%", "target": 99.5 },
        { "key": "open_incidents", "label": " Offene Störungen ", "value": 2, "direction": "lower", "target": null }
    ]))
    .unwrap();
    assert_eq!(set.len(), 2);
    assert_eq!(set[0].direction, Direction::Higher, "higher unless named");
    assert_eq!(
        (set[1].label.as_str(), set[1].unit.as_str(), set[1].target),
        ("Offene Störungen", "", None)
    );
    assert_eq!(check(&json!([])).unwrap(), []);
}

#[test]
fn a_service_has_a_bounded_number_of_indicators() {
    let too_many: Vec<_> = (0..=MAX_INDICATORS)
        .map(|n| json!({ "key": format!("k{n}"), "label": "K", "value": 1 }))
        .collect();
    assert_eq!(
        check(&json!(too_many)),
        Err(format!("a service has at most {MAX_INDICATORS} indicators"))
    );
    assert_eq!(
        check(&json!(too_many[..MAX_INDICATORS])).map(|set| set.len()),
        Ok(MAX_INDICATORS)
    );
}

#[test]
fn the_check_names_what_is_wrong_and_where() {
    let good = json!({ "key": "a", "label": "A", "value": 1 });
    let cases = [
        (json!({}), "indicators must be a list".to_owned()),
        (json!([1]), "indicator 1: an indicator must be an object".to_owned()),
        (json!([good, good]), "indicator 2: key a is listed twice".to_owned()),
        (
            json!([{ "key": "A", "label": "A", "value": 1 }]),
            "indicator 1: key holds only a-z, 0-9 and _".to_owned(),
        ),
        (
            json!([{ "key": "", "label": "A", "value": 1 }]),
            "indicator 1: key is 1 to 40 characters".to_owned(),
        ),
        (
            json!([{ "key": "a", "label": "A", "value": 1, "colour": "red" }]),
            "indicator 1: colour is no part of an indicator".to_owned(),
        ),
        (
            json!([{ "key": "a", "label": 1, "value": 1 }]),
            "indicator 1: label must be text".to_owned(),
        ),
        (
            json!([{ "key": "a", "label": "A\u{7}", "value": 1 }]),
            "indicator 1: label holds a control character".to_owned(),
        ),
        (
            json!([{ "key": "a", "label": "A", "unit": "x".repeat(17), "value": 1 }]),
            "indicator 1: unit is 0 to 16 characters".to_owned(),
        ),
        (
            json!([{ "key": "a", "label": "A" }]),
            "indicator 1: value must be a finite number".to_owned(),
        ),
        (
            json!([{ "key": "a", "label": "A", "value": "1" }]),
            "indicator 1: value must be a number".to_owned(),
        ),
        (
            json!([{ "key": "a", "label": "A", "value": 1, "direction": "up" }]),
            "indicator 1: direction \"up\" is neither higher nor lower".to_owned(),
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(check(&input), Err(expected), "{input}");
    }
}
