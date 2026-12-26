//! CLS-01.4 over the queries a person can reach, not per answer (#951): a
//! person cleared only for the KPI class of a dataset's sources gets
//! aggregates, and no answers together may tell of a group below the
//! minimum. Before, each answer left out its small groups, and a filter, a
//! second grouping or a second time range subtracted them back out.
//!
//! The tests ask every query of a family (groupings, time grains, ranges,
//! filters) over tables with and without small groups and hold the
//! answers against the rows. Whatever can be subtracted is: an answered
//! group minus another one inside it, minus all groups of another answer
//! inside it, and the groups of two answers that cover each other. What
//! is left is no row or at least the minimum.

mod bi_fixture;
mod doors;

use std::collections::{BTreeMap, BTreeSet};

use app::bundles::bi_platform::query::{self, TOO_FINE};
use app::models::User;
use bi_fixture::{dataset, gold_table, org, person};
use laravel::testing::prelude::*;
use serde_json::{Map, Value, json};

const MODEL: &str = "opac_tickets_per_day";
const LEAST: usize = 5;
const CHANNELS: [&str; 3] = ["portal", "mail", "phone"];
const STATES: [&str; 3] = ["open", "solved", "waiting"];
const GRAINS: [&str; 5] = ["day", "week", "month", "quarter", "year"];
const RANGES: [(&str, i64); 6] = [
    ("last_7_days", 7),
    ("last_30_days", 30),
    ("last_90_days", 90),
    ("last_365_days", 365),
    ("last_730_days", 730),
    ("all", i64::MAX),
];

/// One row of the gold table, with the bucket of each grain as PostgreSQL
/// cuts it.
struct Row {
    days_back: i64,
    channel: String,
    state: String,
    buckets: [String; 5],
}

fn today() -> String {
    laravel::now().timestamp().strftime("%Y-%m-%d").to_string()
}

/// Fills the gold table with `rows` (days back from the application's
/// today, state, channel) and reads it back with PostgreSQL's buckets.
async fn load(rows: &[(i64, &str, &str)]) -> Vec<Row> {
    gold_table().await;
    laravel::db::query!("DELETE FROM gold_v2.opac_tickets_per_day")
        .update()
        .await
        .unwrap();
    let today = today();
    let values = serde_json::to_string(rows).unwrap();
    laravel::db::query!(
        "INSERT INTO gold_v2.opac_tickets_per_day
            SELECT CAST({today} AS date) - CAST(r->>0 AS integer), r->>1, r->>2, 1
              FROM json_array_elements(CAST({values} AS json)) r"
    )
    .update()
    .await
    .unwrap();
    let read: Option<String> = laravel::db::query!(
        "SELECT json_agg(json_build_array(
                CAST({today} AS date) - day, channel, state,
                CAST(day AS text),
                CAST(CAST(date_trunc('week', day) AS date) AS text),
                CAST(CAST(date_trunc('month', day) AS date) AS text),
                CAST(CAST(date_trunc('quarter', day) AS date) AS text),
                CAST(CAST(date_trunc('year', day) AS date) AS text)))::text
           FROM gold_v2.opac_tickets_per_day"
    )
    .scalar()
    .await
    .unwrap();
    let read: Vec<Value> = serde_json::from_str(&read.unwrap()).unwrap();
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    read.iter()
        .map(|row| Row {
            days_back: row[0].as_i64().unwrap(),
            channel: text(&row[1]),
            state: text(&row[2]),
            buckets: [3, 4, 5, 6, 7].map(|index| text(&row[index])),
        })
        .collect()
}

/// Rows with groups of every size: `phone` and `waiting` are rare and the
/// rows thin out with age, so some groupings hold only large groups and
/// others small ones, in some slices of time and not in others. The rows
/// depend on the seed only, never on the day the test runs.
fn seeded() -> Vec<(i64, &'static str, &'static str)> {
    let mut seed: u64 = 951;
    let mut next = |below: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((seed >> 33) % below).unwrap()
    };
    let mut rows = Vec::new();
    for _ in 0..1500 {
        let days_back = match next(12) {
            0..=1 => next(7),
            2..=3 => 7 + next(23),
            4..=5 => 30 + next(60),
            6..=7 => 90 + next(275),
            8..=9 => 365 + next(365),
            _ => 730 + next(400),
        };
        // The rows gather on few days, fewer the older, so that every day
        // with rows holds the minimum and a time bucket can be answered.
        let step = match days_back {
            0..30 => 3,
            30..90 => 10,
            _ => 30,
        };
        let days_back = days_back - days_back % step;
        // Not on the last day of a range: the day may change while the
        // test runs.
        let days_back = if RANGES.iter().any(|(_, days)| *days == days_back + 1) {
            days_back - 1
        } else {
            days_back
        };
        let channel = match next(40) {
            0 => "phone",
            1..=12 => "mail",
            _ => "portal",
        };
        let state = match next(40) {
            0..=1 => "waiting",
            2..=17 => "solved",
            _ => "open",
        };
        rows.push((days_back, state, channel));
    }
    rows
}

/// What a query's text says of the rows of one answered group.
struct Cell {
    /// The values each dimension may have, for the dimensions the query
    /// groups or filters by.
    dimensions: BTreeMap<&'static str, BTreeSet<&'static str>>,
    /// The time bucket: the grain's index and the bucket.
    bucket: Option<(usize, String)>,
    /// The range in days.
    days: i64,
}

impl Cell {
    fn holds(&self, row: &Row) -> bool {
        let value = |dimension: &str| {
            if dimension == "channel" {
                &row.channel
            } else {
                &row.state
            }
        };
        self.dimensions
            .iter()
            .all(|(dimension, values)| values.contains(value(dimension).as_str()))
            && self
                .bucket
                .as_ref()
                .is_none_or(|(grain, bucket)| row.buckets[*grain] == *bucket)
            && row.days_back < self.days
    }
}

/// The rows of a group, as the set of their places in the table.
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Rows(Vec<u64>);

impl Rows {
    fn of(places: impl Iterator<Item = usize>, table: usize) -> Self {
        let mut bits = vec![0; table.div_ceil(64)];
        for place in places {
            bits[place / 64] |= 1 << (place % 64);
        }
        Self(bits)
    }

    fn len(&self) -> usize {
        self.0.iter().map(|word| word.count_ones() as usize).sum()
    }

    fn is_subset(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).all(|(ours, theirs)| ours & !theirs == 0)
    }

    fn is_disjoint(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).all(|(ours, theirs)| ours & theirs == 0)
    }

    fn add(&mut self, other: &Self) {
        if self.0.is_empty() {
            self.0 = vec![0; other.0.len()];
        }
        for (ours, theirs) in self.0.iter_mut().zip(&other.0) {
            *ours |= theirs;
        }
    }
}

fn value_of(dimension: &str, value: &str) -> &'static str {
    let values = if dimension == "channel" { CHANNELS } else { STATES };
    values.into_iter().find(|known| *known == value).unwrap()
}

/// Every filter list of the family: none, one dimension to one value, to
/// all but one, to two, and both dimensions to one value each.
fn filters() -> Vec<Vec<Value>> {
    let filter =
        |dimension: &str, op: &str, values: &[&str]| json!({ "dimension": dimension, "op": op, "values": values });
    let mut all = vec![Vec::new()];
    for (dimension, values) in [("channel", CHANNELS), ("state", STATES)] {
        for value in values {
            all.push(vec![filter(dimension, "in", &[value])]);
            all.push(vec![filter(dimension, "not_in", &[value])]);
        }
        all.push(vec![filter(dimension, "in", &values[..2])]);
        all.push(vec![filter(dimension, "in", &values[1..])]);
    }
    for channel in CHANNELS {
        for state in STATES {
            all.push(vec![
                filter("channel", "in", &[channel]),
                filter("state", "not_in", &[state]),
            ]);
        }
    }
    // Mixed, so that the first few hold filters of every kind.
    let mixed = (0..all.len()).map(|index| all[index * 7 % all.len()].clone());
    mixed.collect()
}

/// Every query of the family with the first `lists` filter lists.
fn queries(lists: usize) -> Vec<Value> {
    let mut all = Vec::new();
    for dimensions in [vec![], vec!["channel"], vec!["state"], vec!["channel", "state"]] {
        for grain in std::iter::once(None).chain(GRAINS.into_iter().map(Some)) {
            for (range, _) in RANGES {
                for filter in filters().into_iter().take(lists) {
                    let mut time = Map::new();
                    time.insert("range".to_owned(), json!(range));
                    if let Some(grain) = grain {
                        time.insert("grain".to_owned(), json!(grain));
                    }
                    all.push(json!({
                        "model": MODEL,
                        "measures": ["days_with_tickets"],
                        "dimensions": dimensions,
                        "time": time,
                        "where": filter,
                    }));
                }
            }
        }
    }
    all
}

/// The groups of `query`'s answer `rows`, each as the rows of `table` its
/// text names; the count the platform answered must be theirs.
fn cells(query: &Value, rows: &[Value], table: &[Row]) -> Vec<Rows> {
    let mut filtered: BTreeMap<&'static str, BTreeSet<&'static str>> = BTreeMap::new();
    for filter in query["where"].as_array().unwrap() {
        let dimension = if filter["dimension"] == "channel" {
            "channel"
        } else {
            "state"
        };
        let domain = if dimension == "channel" { CHANNELS } else { STATES };
        let named: BTreeSet<&str> = filter["values"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value_of(dimension, value.as_str().unwrap()))
            .collect();
        let allowed: BTreeSet<&'static str> = domain
            .into_iter()
            .filter(|value| named.contains(value) == (filter["op"] == "in"))
            .collect();
        let entry = filtered
            .entry(dimension)
            .or_insert_with(|| domain.into_iter().collect());
        *entry = entry.intersection(&allowed).copied().collect();
    }
    let range = query["time"]["range"].as_str().unwrap();
    let days = RANGES.iter().find(|(name, _)| *name == range).unwrap().1;
    let grain = query["time"]["grain"]
        .as_str()
        .map(|grain| GRAINS.iter().position(|known| *known == grain).unwrap());
    rows.iter()
        .map(|row| {
            let mut dimensions = filtered.clone();
            for dimension in query["dimensions"].as_array().unwrap() {
                let dimension = if dimension == "channel" { "channel" } else { "state" };
                let value = value_of(dimension, row[dimension].as_str().unwrap());
                let entry = dimensions.entry(dimension).or_insert_with(|| BTreeSet::from([value]));
                entry.retain(|allowed| *allowed == value);
            }
            let cell = Cell {
                dimensions,
                bucket: grain.map(|grain| (grain, row["time"].as_str().unwrap().to_owned())),
                days,
            };
            let held = Rows::of((0..table.len()).filter(|at| cell.holds(&table[*at])), table.len());
            assert_eq!(
                row["days_with_tickets"].as_u64(),
                Some(held.len() as u64),
                "the answer counts other rows than the query names: {query}"
            );
            held
        })
        .collect()
}

fn too_small(rest: usize) -> bool {
    (1..LEAST).contains(&rest)
}

/// What the family's answers over a table were.
#[derive(Default)]
struct Asked {
    answered: usize,
    refused: usize,
}

fn all_of<'a>(groups: impl Iterator<Item = &'a Rows>) -> Rows {
    let mut all = Rows::default();
    for group in groups {
        all.add(group);
    }
    all
}

/// Asks every query of the family with the first `lists` filter lists as
/// a person cleared for the KPI class only and holds the answers against
/// `table`.
async fn hold_the_minimum(reader: &User, table: &[Row], lists: usize) -> Asked {
    let queries = queries(lists);
    let mut asked = Asked::default();
    // Each answer: its groups, and one query that got it.
    let mut answers: BTreeMap<BTreeSet<Rows>, usize> = BTreeMap::new();
    // The grain and whether a time is named at all, and whether queries of
    // that kind were answered.
    let mut by_time: BTreeMap<String, BTreeSet<bool>> = BTreeMap::new();
    for (index, query) in queries.iter().enumerate() {
        // The rule itself, asked more often than a door admits per minute.
        let (status, body) = match query::run(reader.id, query.as_object().unwrap()).await {
            Ok(answer) => (200, serde_json::to_value(answer).unwrap()),
            Err(error) => (error.status().as_u16(), json!(error.to_string())),
        };
        let time = &query["time"];
        let kind = format!(
            "{} {}",
            time["grain"],
            time["range"] != "all" || time["grain"].is_string()
        );
        by_time.entry(kind).or_default().insert(status == 200);
        if status != 200 {
            assert_eq!(status, 422, "{query}: {body}");
            assert!(body.to_string().contains(TOO_FINE), "{query}: {body}");
            asked.refused += 1;
            continue;
        }
        asked.answered += 1;
        let groups: BTreeSet<Rows> = cells(query, body["rows"].as_array().unwrap(), table)
            .into_iter()
            // An answer without a grouping counts no row as 0: no group.
            .filter(|group| group.len() > 0)
            .collect();
        answers.entry(groups).or_insert(index);
    }

    // Whether a query is answered depends on its time only: not on its
    // dimensions, its filters or which range it names.
    for (kind, outcomes) in &by_time {
        assert_eq!(outcomes.len(), 1, "more than the time decides the answer: {kind}");
    }

    let groups: BTreeMap<&Rows, usize> = answers
        .iter()
        .flat_map(|(groups, query)| groups.iter().map(move |group| (group, *query)))
        .collect();
    // No answered group is below the minimum, and none minus another.
    for (outer, query) in &groups {
        assert!(outer.len() >= LEAST, "a group of {}: {}", outer.len(), queries[*query]);
        for (inner, other) in &groups {
            let rest = outer.len().saturating_sub(inner.len());
            assert!(
                !(inner.is_subset(outer) && too_small(rest)),
                "{rest} rows are left of {} minus {}",
                queries[*query],
                queries[*other]
            );
        }
    }
    // Two answers against each other.
    for (one, query) in &answers {
        for (other, other_query) in &answers {
            let left = |rest: usize, what: &str| {
                assert!(
                    !too_small(rest),
                    "{rest} rows are left of {what} of {} minus those of {}",
                    queries[*query],
                    queries[*other_query]
                );
            };
            // A group minus all groups of the other answer inside it.
            for outer in one {
                let inside = all_of(other.iter().filter(|inner| inner.is_subset(outer)));
                left(outer.len() - inside.len(), "a group");
            }
            // Groups of both answers that hang together through shared
            // rows: all of the one's minus all of the other's, where the
            // other's lie inside.
            let mut open: Vec<&Rows> = one.iter().collect();
            while let Some(start) = open.pop() {
                let (mut ours, mut theirs) = (start.clone(), Rows::default());
                loop {
                    let before = (ours.len(), theirs.len());
                    theirs.add(&all_of(other.iter().filter(|group| !group.is_disjoint(&ours))));
                    ours.add(&all_of(one.iter().filter(|group| !group.is_disjoint(&theirs))));
                    if before == (ours.len(), theirs.len()) {
                        break;
                    }
                }
                open.retain(|group| group.is_disjoint(&ours));
                if theirs.is_subset(&ours) {
                    left(ours.len() - theirs.len(), "the groups that hang together");
                }
            }
        }
    }
    asked
}

/// A person cleared for the KPI class of the model's source only.
async fn reader() -> User {
    let org = org().await;
    let [team, _] = &org.teams;
    let mut classes = Map::new();
    for (field, value) in [
        ("confidentiality_data", json!("V2")),
        ("confidentiality_code", json!("V1")),
        ("confidentiality_docs", json!("V1")),
        ("confidentiality_kpi", json!("V1")),
        ("owning_unit", json!(team.id)),
    ] {
        classes.insert(field.to_owned(), value);
    }
    app::bundles::software_catalog::meta::store("component:default/opac", &classes)
        .await
        .unwrap();
    dataset(MODEL, &["component:default/opac"]).await;
    person(team, &[], team, &org.root).await
}

type Entry = (i64, &'static str, &'static str);

/// Every channel and state together, on one day of every slice of time
/// between the ranges, with 5 to 7 rows each: no part is small, whatever
/// the day the test runs.
fn dense() -> Vec<Entry> {
    let mut rows = Vec::new();
    let mut size = 0;
    for days_back in [0, 7, 30, 90, 365, 735] {
        for channel in CHANNELS {
            for state in STATES {
                size = (size + 1) % 3;
                rows.extend(vec![(days_back, state, channel); LEAST + size]);
            }
        }
    }
    rows
}

/// The family over a table without a small part: everything is answered,
/// with filters, ranges and time buckets, and the answers hold.
#[laravel::test]
async fn answers_over_large_groups_hold_against_each_other(_app: Application) {
    let reader = reader().await;
    let table = load(&dense()).await;
    let asked = hold_the_minimum(&reader, &table, 9).await;
    assert_eq!(asked.refused, 0);
    assert_eq!(asked.answered, queries(9).len());
    assert!(asked.answered > 1000, "{}", asked.answered);
}

/// Tables with a small group each, where it could be subtracted out
/// before. No answers together tell of it, and what is refused is refused
/// for every grouping and filter alike.
#[laravel::test]
async fn a_small_group_shows_in_no_difference(_app: Application) {
    let reader = reader().await;
    // A first day of a month that is no Monday, in days back, older than
    // every range, so that no range cuts between the rows around it.
    let today = today();
    let boundary: Option<i64> = laravel::db::query!(
        "SELECT min(CAST({today} AS date) - CAST(first AS date))
           FROM generate_series(date_trunc('month', CAST({today} AS date)) - interval '30 months',
                                date_trunc('month', CAST({today} AS date)) - interval '27 months',
                                interval '1 month') first
          WHERE extract(isodow FROM first) <> 1"
    )
    .scalar()
    .await
    .unwrap();
    let boundary = boundary.unwrap();
    let many = |days_back: i64, state: &'static str, channel: &'static str| vec![(days_back, state, channel); 10];
    let one = |days_back: i64, state: &'static str, channel: &'static str| vec![(days_back, state, channel)];
    // The large groups, and on some days one row more: a time bucket
    // finer than the slices is small, the rest is not.
    let mut thin_days = dense();
    for (index, (_, state, channel)) in dense().into_iter().take(9 * 7).step_by(7).enumerate() {
        thin_days.push((100 + i64::try_from(index).unwrap(), state, channel));
    }
    let tables = [
        // One row among others of its day and state, of a channel of its own there.
        [
            vec![(400, "solved", "phone"); 5],
            one(400, "solved", "portal"),
            vec![(400, "open", "portal"); 5],
            vec![(401, "solved", "portal"); 5],
        ]
        .concat(),
        // One old row of a channel of its own.
        [
            many(1, "open", "portal"),
            many(1, "open", "mail"),
            one(22, "open", "phone"),
        ]
        .concat(),
        // One row between two ranges, in a week with many others.
        [
            many(22, "open", "portal"),
            one(8, "open", "portal"),
            many(5, "open", "portal"),
            many(1, "open", "portal"),
        ]
        .concat(),
        // One row on the last day of a month, its week's other rows in the next.
        [
            many(boundary + 15, "open", "portal"),
            one(boundary + 1, "open", "portal"),
            many(boundary, "open", "portal"),
        ]
        .concat(),
        // A group one row short of the minimum.
        [many(1, "open", "portal"), vec![(1, "open", "mail"); LEAST - 1]].concat(),
        thin_days,
        seeded(),
    ];
    let mut answered = 0;
    for rows in tables {
        let table = load(&rows).await;
        let asked = hold_the_minimum(&reader, &table, 9).await;
        assert!(asked.refused > 0, "nothing was refused");
        answered += asked.answered;
    }
    assert!(answered > 200, "{answered} answers over the tables with a small group");
}
