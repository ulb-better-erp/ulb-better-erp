use super::{
    Forecast, MAX_PARTS, MAX_TITLE_CHARS, MeasureError, Part, check_date, check_new_part, check_title, forecast,
};

fn part(item: u64, team: u64, done: bool, forecast: Option<&str>) -> Part {
    Part {
        item,
        team,
        done,
        forecast: forecast.map(str::to_owned),
    }
}

#[test]
fn the_forecast_follows_the_slowest_open_part() {
    let parts = [
        part(1, 10, false, Some("2027-03-01")),
        part(2, 20, false, Some("2027-05-15")),
        part(3, 30, false, Some("2027-04-30")),
    ];
    assert_eq!(
        forecast(&parts),
        Forecast::On {
            date: "2027-05-15".into(),
            slowest: 2
        }
    );
}

#[test]
fn done_parts_do_not_hold_the_measure_back() {
    let parts = [
        part(1, 10, true, Some("2027-09-01")),
        part(2, 20, true, None),
        part(3, 30, false, Some("2027-02-01")),
    ];
    assert_eq!(
        forecast(&parts),
        Forecast::On {
            date: "2027-02-01".into(),
            slowest: 3
        }
    );
    assert_eq!(
        forecast(&[part(1, 10, true, None), part(2, 20, true, None)]),
        Forecast::Done
    );
}

#[test]
fn an_open_part_without_forecast_leaves_the_measure_without_one() {
    let parts = [
        part(1, 10, false, Some("2027-03-01")),
        part(2, 20, false, None),
        part(3, 30, true, None),
        part(4, 40, false, None),
    ];
    assert_eq!(forecast(&parts), Forecast::Unknown { missing: vec![2, 4] });
    assert_eq!(forecast(&[]), Forecast::Unknown { missing: vec![] });
}

#[test]
fn equal_days_name_the_smaller_number() {
    let parts = [
        part(7, 10, false, Some("2027-03-01")),
        part(5, 20, false, Some("2027-03-01")),
        part(9, 30, false, Some("2027-03-01")),
    ];
    assert_eq!(
        forecast(&parts),
        Forecast::On {
            date: "2027-03-01".into(),
            slowest: 5
        }
    );
}

#[test]
fn one_work_item_per_team_and_at_most_twenty_teams() {
    let parts: Vec<Part> = (1..=3).map(|n| part(n, n * 10, false, None)).collect();
    assert_eq!(check_new_part(&parts, 40), Ok(()));
    assert_eq!(check_new_part(&parts, 20), Err(MeasureError::SameTeam));
    let almost: Vec<Part> = (1..MAX_PARTS as u64).map(|n| part(n, n, false, None)).collect();
    assert_eq!(check_new_part(&almost, 999), Ok(()));
    let full: Vec<Part> = (1..=MAX_PARTS as u64).map(|n| part(n, n, false, None)).collect();
    assert_eq!(check_new_part(&full, 999), Err(MeasureError::TooMany));
    assert_eq!(check_new_part(&[], 1), Ok(()));
}

#[test]
fn titles_are_trimmed_and_bounded() {
    assert_eq!(
        check_title("  Neues Discovery-System  "),
        Ok("Neues Discovery-System".into())
    );
    assert_eq!(check_title("   "), Err(MeasureError::Title));
    assert_eq!(check_title(""), Err(MeasureError::Title));
    let longest = "ä".repeat(MAX_TITLE_CHARS);
    assert_eq!(check_title(&longest), Ok(longest.clone()));
    assert_eq!(check_title(&format!("{longest}a")), Err(MeasureError::Title));
}

#[test]
fn forecasts_are_real_days() {
    for good in [
        "2027-01-31",
        "2028-02-29",
        "2000-02-29",
        "2027-04-30",
        "2027-12-01",
        "2999-12-31",
    ] {
        assert_eq!(check_date(good), Ok(good.to_owned()), "{good}");
    }
    for bad in [
        "2027-02-29",
        "2100-02-29",
        "2027-04-31",
        "2027-13-01",
        "2027-00-10",
        "2027-01-00",
        "2027-01-32",
        "1999-12-31",
        "3000-01-01",
        "2027-1-01",
        "2027/01/01",
        "2027-01-01T00:00",
        "20x7-01-01",
        "+027-01-01",
        "2027-+1-01",
        "",
    ] {
        assert_eq!(check_date(bad), Err(MeasureError::Date), "{bad}");
    }
}

#[test]
fn refusals_have_status_and_german_text() {
    let cases = [
        (MeasureError::Title, 422, "Titel"),
        (MeasureError::Date, 422, "JJJJ-MM-TT"),
        (MeasureError::TooMany, 422, "20 Teams"),
        (MeasureError::SameTeam, 409, "dieses Teams"),
        (MeasureError::AlreadyInMeasure, 409, "schon zu einer"),
        (MeasureError::NoMeasure, 409, "keiner Maßnahme"),
    ];
    for (error, status, text) in cases {
        assert_eq!(error.status(), status, "{error:?}");
        assert!(error.to_string().contains(text), "{error:?}");
    }
}
