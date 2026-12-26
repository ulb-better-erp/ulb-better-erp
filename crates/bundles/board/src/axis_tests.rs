use super::*;

fn value(key: &str, label: &str) -> Value {
    Value {
        key: key.to_owned(),
        label: label.to_owned(),
    }
}

fn state() -> Field {
    Field {
        key: "state".to_owned(),
        options: vec![value("opened", "Offen"), value("closed", "Erledigt")],
    }
}

fn team() -> Field {
    Field {
        key: "team".to_owned(),
        options: vec![value("1", "Web"), value("2", "Daten")],
    }
}

fn labels(pairs: &[&[(&str, &str)]]) -> Vec<BTreeMap<String, String>> {
    pairs
        .iter()
        .map(|field| {
            field
                .iter()
                .map(|(key, label)| ((*key).to_owned(), (*label).to_owned()))
                .collect()
        })
        .collect()
}

fn some(values: &[&str]) -> Key {
    values.iter().map(|value| Some((*value).to_owned())).collect()
}

fn names(columns: &[Derived]) -> Vec<(String, bool)> {
    columns
        .iter()
        .map(|column| (column.name.clone(), column.selected))
        .collect()
}

#[test]
fn an_axis_names_known_fields_once_and_a_matching_subset() {
    let known = ["state", "team"];
    let fields = |list: &[&str]| list.iter().map(|field| (*field).to_owned()).collect::<Vec<_>>();
    assert_eq!(check_axis(&fields(&["state", "team"]), &Mode::All, &known), Ok(()));
    assert_eq!(check_axis(&[], &Mode::All, &known), Err(AxisError::FieldCount));
    assert_eq!(
        check_axis(&fields(&["state", "team", "state", "team"]), &Mode::All, &known),
        Err(AxisError::FieldCount)
    );
    assert_eq!(
        check_axis(&fields(&["owner"]), &Mode::All, &known),
        Err(AxisError::UnknownField("owner".to_owned()))
    );
    assert_eq!(
        check_axis(&fields(&["state", "state"]), &Mode::All, &known),
        Err(AxisError::DuplicateField("state".to_owned()))
    );
    let pair = Mode::Manual(vec![some(&["opened", "1"]), vec![None, Some("2".to_owned())]]);
    assert_eq!(check_axis(&fields(&["state", "team"]), &pair, &known), Ok(()));
    for subset in [
        vec![some(&["opened"])],
        vec![some(&["opened", "1"]), some(&["opened", "1"])],
    ] {
        assert_eq!(
            check_axis(&fields(&["state", "team"]), &Mode::Manual(subset), &known),
            Err(AxisError::Subset)
        );
    }
}

#[test]
fn an_axis_takes_up_to_three_fields_and_up_to_100_columns() {
    let known = ["state", "team"];
    let fields = |list: &[&str]| list.iter().map(|field| (*field).to_owned()).collect::<Vec<_>>();
    let three = ["state", "team", "kind"];
    assert_eq!(
        check_axis(&fields(&three), &Mode::All, &three),
        Ok(()),
        "three fields are allowed"
    );
    let widest = Mode::Manual((0..MAX_COLUMNS).map(|n| some(&[&n.to_string()])).collect());
    assert_eq!(
        check_axis(&fields(&["state"]), &widest, &known),
        Ok(()),
        "100 columns are allowed"
    );
    let wide = Mode::Manual((0..=MAX_COLUMNS).map(|n| some(&[&n.to_string()])).collect());
    assert_eq!(
        check_axis(&fields(&["state"]), &wide, &known),
        Err(AxisError::TooWide(101))
    );
}

#[test]
fn a_card_has_one_key_per_value_combination() {
    let values = |fields: &[&[&str]]| -> Vec<Vec<String>> {
        fields
            .iter()
            .map(|field| field.iter().map(|value| (*value).to_owned()).collect())
            .collect()
    };
    assert_eq!(card_keys(&values(&[&["opened"]])), [some(&["opened"])]);
    assert_eq!(card_keys(&values(&[&[]])), [vec![None]]);
    assert_eq!(
        card_keys(&values(&[&["a", "b", "a"], &["1"]])),
        [some(&["a", "1"]), some(&["b", "1"])]
    );
    assert_eq!(card_keys(&values(&[&["a"], &[]])), [vec![Some("a".to_owned()), None]]);
}

#[test]
fn one_field_in_mode_all_shows_every_option_new_values_and_no_value() {
    let cards = vec![
        vec![some(&["closed"])],
        vec![some(&["blocked"])],
        vec![vec![None]],
        vec![some(&["archived"])],
    ];
    let shown = derive(
        &[state()],
        &Mode::All,
        &cards,
        &labels(&[&[("opened", "Offen"), ("closed", "Erledigt"), ("blocked", "Gesperrt")]]),
    );
    assert_eq!(
        names(&shown),
        [
            ("Offen".to_owned(), true),
            ("Erledigt".to_owned(), true),
            ("archived".to_owned(), true),
            ("Gesperrt".to_owned(), true),
            ("Ohne Wert".to_owned(), true),
        ]
    );
    // Without cards the options and "Ohne Wert" still stand.
    assert_eq!(derive(&[state()], &Mode::All, &[], &[]).len(), 3);
}

#[test]
fn a_tuple_in_mode_all_shows_only_occurring_tuples_in_option_order() {
    let cards = vec![
        vec![some(&["closed", "1"])],
        vec![some(&["opened", "2"]), some(&["opened", "1"])],
        vec![vec![None, Some("2".to_owned())]],
        vec![some(&["opened", "9"])],
    ];
    let shown = derive(
        &[state(), team()],
        &Mode::All,
        &cards,
        &labels(&[
            &[("opened", "Offen"), ("closed", "Erledigt")],
            &[("1", "Web"), ("2", "Daten")],
        ]),
    );
    let shown: Vec<String> = shown.into_iter().map(|column| column.name).collect();
    assert_eq!(
        shown,
        [
            "Offen · Web",
            "Offen · Daten",
            "Offen · 9",
            "Erledigt · Web",
            "Ohne Wert · Daten"
        ]
    );
}

#[test]
fn a_manual_subset_keeps_its_order_and_marks_values_outside_it() {
    let subset = Mode::Manual(vec![some(&["closed"]), some(&["opened"])]);
    let cards = vec![vec![some(&["opened"])], vec![vec![None]], vec![some(&["blocked"])]];
    let shown = derive(
        &[state()],
        &subset,
        &cards,
        &labels(&[&[("opened", "Offen"), ("closed", "Erledigt")]]),
    );
    assert_eq!(
        names(&shown),
        [
            ("Erledigt".to_owned(), true),
            ("Offen".to_owned(), true),
            ("blocked".to_owned(), false),
            ("Ohne Wert".to_owned(), false),
        ]
    );
}

#[test]
fn an_axis_over_one_hundred_columns_is_refused_with_the_reason() {
    let cards: Vec<Vec<Key>> = (0..MAX_COLUMNS).map(|n| vec![some(&[&format!("v{n}")])]).collect();
    let wide = derive(&[state()], &Mode::All, &cards, &[]);
    assert_eq!(wide.len(), 103, "a read never hides a card");
    let error = check_width(wide.len()).expect_err("too wide");
    assert_eq!(error, AxisError::TooWide(103));
    assert!(error.to_string().contains("höchstens 100"));
    assert_eq!(
        check_width(derive(&[state()], &Mode::All, &cards[..97], &[]).len()),
        Ok(())
    );
}

#[test]
fn a_filter_lets_a_card_pass_when_every_condition_holds() {
    let open_or_empty = vec![Some("opened".to_owned()), None];
    let team_one = vec![Some("1".to_owned())];
    let card = |state: &[&str], team: &[&str]| -> Vec<Vec<String>> {
        vec![
            state.iter().map(|value| (*value).to_owned()).collect(),
            team.iter().map(|value| (*value).to_owned()).collect(),
        ]
    };
    let conditions = [open_or_empty, team_one];
    assert!(passes(&conditions, &card(&["opened"], &["1"])));
    assert!(passes(&conditions, &card(&[], &["2", "1"])));
    assert!(!passes(&conditions, &card(&["closed"], &["1"])));
    assert!(!passes(&conditions, &card(&["opened"], &[])));
    assert!(passes(&[], &card(&["closed"], &[])));
    assert_eq!(name_of(&vec![None, Some("x".to_owned())], &[]), "Ohne Wert · x");
}
