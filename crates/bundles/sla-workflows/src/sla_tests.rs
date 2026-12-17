//! Deadlines from an SLA with a fixed clock (TKT-05.4): service hours,
//! holidays, the change to summer time, around the clock.

use jiff::Timestamp;
use jiff::civil::date;

use crate::sla::{Clock, MAX_HOLIDAYS, MAX_MINUTES, ServiceHours, Sla, check, due, weekday};

fn at(text: &str) -> Timestamp {
    text.parse().expect("timestamp")
}

fn office(minutes: u32) -> Sla {
    Sla {
        resolve_minutes: minutes,
        clock: Clock::ServiceHours(ServiceHours {
            days: vec![1, 2, 3, 4, 5],
            from: 8 * 60,
            to: 16 * 60,
            holidays: vec![date(2026, 12, 24), date(2026, 12, 25)],
        }),
    }
}

// req: TKT-05.4
#[test]
fn service_hours_carry_the_rest_over_to_the_next_service_day() {
    // Winter: Berlin is UTC+1. Friday 15:00 plus four service hours.
    assert_eq!(
        due(at("2026-12-18T14:00:00Z"), &office(240)),
        Ok(at("2026-12-21T10:00:00Z"))
    );
    // Before the hours start, after they end, and to their very end.
    assert_eq!(
        due(at("2026-12-21T05:00:00Z"), &office(60)),
        Ok(at("2026-12-21T08:00:00Z"))
    );
    assert_eq!(
        due(at("2026-12-21T16:00:00Z"), &office(60)),
        Ok(at("2026-12-22T08:00:00Z"))
    );
    assert_eq!(
        due(at("2026-12-21T14:00:00Z"), &office(60)),
        Ok(at("2026-12-21T15:00:00Z"))
    );
    // Two full service days later.
    assert_eq!(
        due(at("2026-12-14T07:00:00Z"), &office(16 * 60)),
        Ok(at("2026-12-15T15:00:00Z"))
    );
}

#[test]
fn holidays_and_the_change_of_time_count_no_service() {
    // Wednesday 23rd 15:00, Christmas Eve and Day are holidays, then a weekend.
    assert_eq!(
        due(at("2026-12-23T14:00:00Z"), &office(120)),
        Ok(at("2026-12-28T08:00:00Z"))
    );
    // Summer time starts on Sunday 29 March 2026: Monday 11:00 is UTC+2.
    assert_eq!(
        due(at("2026-03-27T14:00:00Z"), &office(240)),
        Ok(at("2026-03-30T09:00:00Z"))
    );
}

#[test]
fn around_the_clock_counts_every_minute() {
    let sla = Sla {
        resolve_minutes: 24 * 60,
        clock: Clock::Always {},
    };
    assert_eq!(due(at("2026-03-28T12:00:00Z"), &sla), Ok(at("2026-03-29T12:00:00Z")));
}

#[test]
fn the_check_names_what_is_wrong() {
    let hours = |days: Vec<u8>, from: u16, to: u16| Sla {
        resolve_minutes: 60,
        clock: Clock::ServiceHours(ServiceHours {
            days,
            from,
            to,
            holidays: vec![],
        }),
    };
    let cases = [
        (
            hours(vec![], 480, 960),
            "service hours need at least one day".to_owned(),
        ),
        (
            hours(vec![8], 480, 960),
            "day 8 is no weekday (1 = Monday to 7 = Sunday)".to_owned(),
        ),
        (
            hours(vec![0], 480, 960),
            "day 0 is no weekday (1 = Monday to 7 = Sunday)".to_owned(),
        ),
        (hours(vec![1, 1], 480, 960), "day 1 is listed twice".to_owned()),
        (
            hours(vec![1], 960, 960),
            "service hours end after they start and by midnight".to_owned(),
        ),
        (
            hours(vec![1], 0, 1441),
            "service hours end after they start and by midnight".to_owned(),
        ),
    ];
    for (sla, expected) in cases {
        assert_eq!(check(&sla), Err(expected.clone()), "{sla:?}");
        assert_eq!(due(at("2026-12-21T08:00:00Z"), &sla), Err(expected));
    }
    assert_eq!(check(&hours(vec![7], 0, 1440)), Ok(()), "a whole Sunday");
}

#[test]
fn an_sla_lists_a_bounded_number_of_holidays() {
    let mut many = office(60);
    if let Clock::ServiceHours(hours) = &mut many.clock {
        hours.holidays = (1..=u8::try_from(MAX_HOLIDAYS + 1).unwrap())
            .map(|n| date(2027, 1, 1).saturating_add(jiff::Span::new().days(i64::from(n))))
            .collect();
    }
    assert_eq!(
        check(&many),
        Err(format!("an SLA lists at most {MAX_HOLIDAYS} holidays"))
    );
}

#[test]
fn a_clock_is_read_from_its_json_and_days_have_german_names() {
    let sla: Sla = serde_json::from_value(serde_json::json!({
        "resolve_minutes": 480,
        "clock": { "kind": "service_hours", "days": [1, 2], "from": 480, "to": 960, "holidays": ["2026-12-24"] }
    }))
    .unwrap();
    assert_eq!(
        sla.clock,
        Clock::ServiceHours(ServiceHours {
            days: vec![1, 2],
            from: 480,
            to: 960,
            holidays: vec![date(2026, 12, 24)],
        })
    );
    let always: Clock = serde_json::from_value(serde_json::json!({ "kind": "always" })).unwrap();
    assert_eq!(always, Clock::Always {});
    assert!(serde_json::from_value::<Clock>(serde_json::json!({ "kind": "always", "x": 1 })).is_err());
    assert_eq!(
        (1..=7).map(|day| weekday(day).unwrap()).collect::<Vec<_>>(),
        [
            "Montag",
            "Dienstag",
            "Mittwoch",
            "Donnerstag",
            "Freitag",
            "Samstag",
            "Sonntag"
        ]
    );
    assert_eq!(weekday(0), None);
    assert_eq!(weekday(8), None);
}

#[test]
fn the_time_to_resolve_is_bounded() {
    for minutes in [0, MAX_MINUTES + 1] {
        let sla = Sla {
            resolve_minutes: minutes,
            clock: Clock::Always {},
        };
        assert_eq!(check(&sla), Err(format!("resolve_minutes is 1 to {MAX_MINUTES}")));
    }
    let sla = Sla {
        resolve_minutes: MAX_MINUTES,
        clock: Clock::Always {},
    };
    assert_eq!(check(&sla), Ok(()));
}

#[test]
fn an_sla_reads_as_german_words() {
    use crate::sla::describe;
    assert_eq!(
        describe(&office(480)),
        "8 Stunden in den Servicezeiten Montag bis Freitag 8:00 bis 16:00 (2 Feiertage)"
    );
    let sla = |minutes, days: Vec<u8>, holidays| Sla {
        resolve_minutes: minutes,
        clock: Clock::ServiceHours(ServiceHours {
            days,
            from: 450,
            to: 1020,
            holidays,
        }),
    };
    assert_eq!(
        describe(&sla(90, vec![3, 1], vec![date(2026, 12, 24)])),
        "1 Stunde 30 Minuten in den Servicezeiten Montag, Mittwoch 7:30 bis 17:00 (1 Feiertag)"
    );
    assert_eq!(
        describe(&sla(60, vec![1, 2], vec![])),
        "1 Stunde in den Servicezeiten Montag, Dienstag 7:30 bis 17:00"
    );
    let always = |minutes| Sla {
        resolve_minutes: minutes,
        clock: Clock::Always {},
    };
    assert_eq!(describe(&always(45)), "45 Minuten rund um die Uhr");
    assert_eq!(describe(&always(24 * 60)), "24 Stunden rund um die Uhr");
    assert_eq!(describe(&always(125)), "2 Stunden 5 Minuten rund um die Uhr");
}
