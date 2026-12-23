use super::{Evidence, FIELDS_BY, evidence_for, may_link};
use crate::parties::Role;
use crate::phase::Phase;

#[test]
fn a_draft_links_a_project_from_phase_two() {
    assert!(!may_link(Phase::Idea));
    for phase in [Phase::Concretise, Phase::Design, Phase::Implement, Phase::Operate] {
        assert!(may_link(phase), "{phase:?}");
    }
}

#[test]
fn user_stories_from_point_two_and_a_prototype_from_point_three() {
    assert_eq!(evidence_for(1), Vec::<Evidence>::new());
    assert_eq!(evidence_for(2), [Evidence::UserStories]);
    assert_eq!(evidence_for(3), [Evidence::UserStories, Evidence::Prototype]);
    assert_eq!(evidence_for(4), [Evidence::UserStories, Evidence::Prototype]);
}

#[test]
fn each_need_names_who_delivers_it() {
    assert_eq!(FIELDS_BY, Role::ProductOwner);
    assert_eq!(Evidence::UserStories.delivered_by(), Role::ProductOwner);
    assert_eq!(Evidence::Prototype.delivered_by(), Role::ProjectLead);
    assert_eq!(Evidence::UserStories.label(), "User Stories");
    assert_eq!(Evidence::Prototype.label(), "Prototyp");
    assert_eq!(Evidence::UserStories.key(), "user_stories");
    assert_eq!(Evidence::Prototype.key(), "prototype");
}
