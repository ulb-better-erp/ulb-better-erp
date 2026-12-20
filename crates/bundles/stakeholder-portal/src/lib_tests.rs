use super::*;

#[test]
fn every_reason_that_holds_is_named_in_order() {
    assert_eq!(
        reasons(true, true, true),
        [Why::Submitted, Why::Stakeholder, Why::ProductOwner]
    );
    assert_eq!(reasons(false, true, false), [Why::Stakeholder]);
    assert_eq!(reasons(false, false, true), [Why::ProductOwner]);
    assert_eq!(reasons(true, false, false), [Why::Submitted]);
    assert_eq!(reasons(false, false, false), []);
}

#[test]
fn every_reason_reads_in_plain_words() {
    assert_eq!(Why::Submitted.label(), "Von Ihnen eingereicht");
    assert_eq!(Why::Stakeholder.label(), "Sie sind Stakeholder");
    assert_eq!(Why::ProductOwner.label(), "Sie sind Product Owner");
}
