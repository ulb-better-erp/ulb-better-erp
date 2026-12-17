use serde_json::{Map, json};

use super::text_of;

#[test]
fn a_path_value_is_text_also_when_it_arrives_as_a_number() {
    let input: Map<String, serde_json::Value> = json!({
        "text": "katalog", "digits": 2024, "blank": "  ", "flag": true, "nothing": null
    })
    .as_object()
    .cloned()
    .unwrap_or_default();
    assert_eq!(text_of(&input, "text").as_deref(), Some("katalog"));
    assert_eq!(text_of(&input, "digits").as_deref(), Some("2024"));
    for name in ["blank", "flag", "nothing", "missing"] {
        assert_eq!(text_of(&input, name), None, "{name}");
    }
}
