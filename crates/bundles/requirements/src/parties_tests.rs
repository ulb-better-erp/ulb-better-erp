use super::*;

#[test]
fn stakeholders_and_a_product_owner_are_named_in_order() {
    let parties = check(&[3, 4], Some(5), |_| true);
    assert_eq!(
        parties,
        Ok(vec![
            (3, Role::Stakeholder),
            (4, Role::Stakeholder),
            (5, Role::ProductOwner)
        ])
    );
    assert_eq!(check(&[], None, |_| false), Ok(vec![]));
}

#[test]
fn the_product_owner_may_also_be_a_stakeholder() {
    assert_eq!(
        check(&[3], Some(3), |_| true),
        Ok(vec![(3, Role::Stakeholder), (3, Role::ProductOwner)])
    );
}

#[test]
fn a_stakeholder_named_twice_is_refused() {
    assert_eq!(
        check(&[3, 3], None, |_| true),
        Err(vec!["account 3 is named twice".to_owned()])
    );
}

#[test]
fn only_accounts_the_writer_may_name_are_taken() {
    assert_eq!(
        check(&[3, 4], Some(9), |id| id == 4),
        Err(vec![
            "account 3 is no person you can name".to_owned(),
            "account 9 is no person you can name".to_owned()
        ])
    );
}

#[test]
fn the_stakeholders_have_a_limit() {
    let full: Vec<u64> = (1..=MAX_STAKEHOLDERS as u64).collect();
    assert!(check(&full, None, |_| true).is_ok());
    let over: Vec<u64> = (1..=MAX_STAKEHOLDERS as u64 + 1).collect();
    assert_eq!(
        check(&over, None, |_| true),
        Err(vec![format!("at most {MAX_STAKEHOLDERS} stakeholders")])
    );
}

#[test]
fn every_role_is_stored_and_read_back_with_its_own_label() {
    for role in [Role::Stakeholder, Role::ProductOwner] {
        assert_eq!(Role::parse(role.as_str()), Some(role));
    }
    assert_eq!(Role::parse("owner"), None);
    assert_eq!(Role::Stakeholder.label(), "Stakeholder");
    assert_eq!(Role::ProductOwner.label(), "Product Owner");
    assert_eq!(Role::ProductOwner.as_str(), "product_owner");
}
