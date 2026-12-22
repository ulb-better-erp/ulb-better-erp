use super::answers;

#[test]
fn the_agent_answers_only_when_on_asked_by_a_person_and_mentioned() {
    assert!(answers(true, "Robo", "Hallo @Robo, wie geht es?", false));
    assert!(!answers(false, "Robo", "Hallo @Robo", false), "off");
    assert!(
        !answers(true, "Robo", "Hallo @Robo", true),
        "an agent message never starts an answer"
    );
    assert!(!answers(true, "Robo", "Hallo Robo", false), "no mention");
    assert!(!answers(true, "Robo", "mail@Robotik", false), "not a whole mention");
}
