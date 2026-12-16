//! A category of the central catalog (TKT-07, TKT-08).

use serde_json::json;

use crate::category::{Input, MAX_NAME, check};

fn input(name: &str) -> Input {
    serde_json::from_value(json!({
        "name": name,
        "workflow_id": 3,
        "sla": { "resolve_minutes": 60, "clock": { "kind": "always" } }
    }))
    .unwrap()
}

// req: TKT-07.1
#[test]
fn a_category_names_its_flow_and_its_sla() {
    let checked = check(input("  VPN-Zugang für Gast ")).unwrap();
    assert_eq!(
        (checked.name.as_str(), checked.workflow_id),
        ("VPN-Zugang für Gast", Some(3))
    );
    let without: Input = serde_json::from_value(json!({
        "name": "Allgemein", "sla": { "resolve_minutes": 60, "clock": { "kind": "always" } }
    }))
    .unwrap();
    assert_eq!(without.workflow_id, None, "the workflow bound to tickets");
    assert!(serde_json::from_value::<Input>(json!({ "name": "A", "sla": {}, "colour": 1 })).is_err());
}

#[test]
fn the_check_refuses_names_and_slas() {
    assert_eq!(check(input(" ")), Err(format!("name is 1 to {MAX_NAME} characters")));
    assert_eq!(
        check(input(&"x".repeat(MAX_NAME + 1))),
        Err(format!("name is 1 to {MAX_NAME} characters"))
    );
    assert_eq!(check(input(&"x".repeat(MAX_NAME))).map(|i| i.name.len()), Ok(MAX_NAME));
    assert_eq!(
        check(input("A\u{7}B")),
        Err("name holds a control character".to_owned())
    );
    let mut zero = input("A");
    zero.sla.resolve_minutes = 0;
    assert!(check(zero).unwrap_err().starts_with("resolve_minutes"));
}
