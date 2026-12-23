use super::*;

fn input(key: &str, sources: &[&str]) -> DatasetInput {
    DatasetInput {
        key: key.to_owned(),
        title: " Durchlaufzeit je Team ".to_owned(),
        description: String::new(),
        sources: sources.iter().map(|source| (*source).to_owned()).collect(),
    }
}

#[test]
fn a_dataset_without_a_source_is_refused() {
    assert_eq!(check(&input("lead_time", &[])), Err(DatasetError::NoSource));
    assert_eq!(
        check(&input("lead_time", &["  "])),
        Err(DatasetError::Reference(String::new()))
    );
}

#[test]
fn sources_are_lowercased_sorted_and_unique() {
    let dataset = check(&input(
        "lead_time",
        &[
            "Component:Default/OPAC",
            "component:default/opac",
            "system:default/discovery",
        ],
    ))
    .expect("valid");
    assert_eq!(dataset.sources, ["component:default/opac", "system:default/discovery"]);
    assert_eq!(dataset.title, "Durchlaufzeit je Team");
}

#[test]
fn keys_and_references_keep_their_shape() {
    for key in ["", "Lead", "1lead", "lead-time", "lead time", &"a".repeat(65)] {
        assert_eq!(
            check(&input(key, &["component:default/opac"])),
            Err(DatasetError::Key),
            "{key:?}"
        );
    }
    assert!(is_key(&"a".repeat(64)));
    for reference in [
        "opac",
        "component:opac",
        ":default/opac",
        "component:/opac",
        "component:default/",
        "component:default/o pac",
        "component:default/a/b",
    ] {
        assert!(!is_reference(reference), "{reference}");
    }
    assert!(is_reference("resource:ulb-it/pg_main.v2"));
}

#[test]
fn texts_and_sources_have_limits() {
    let mut long = input("lead_time", &["component:default/opac"]);
    long.title = "x".repeat(MAX_TITLE + 1);
    assert_eq!(check(&long), Err(DatasetError::Title));
    long.title = "x".repeat(MAX_TITLE);
    assert!(check(&long).is_ok());
    long.description = "x".repeat(MAX_DESCRIPTION + 1);
    assert_eq!(check(&long), Err(DatasetError::Description));
    let many: Vec<String> = (0..=MAX_SOURCES).map(|n| format!("component:default/s{n}")).collect();
    let refs: Vec<&str> = many.iter().map(String::as_str).collect();
    assert_eq!(check(&input("lead_time", &refs)), Err(DatasetError::TooManySources));
    assert!(check(&input("lead_time", &refs[..MAX_SOURCES])).is_ok());
}

#[test]
fn a_description_of_the_longest_length_passes() {
    let mut full = input("lead_time", &["component:default/opac"]);
    full.description = "x".repeat(MAX_DESCRIPTION);
    assert_eq!(check(&full).map(|dataset| dataset.description), Ok(full.description));
}

#[test]
fn the_sources_of_a_pipeline_are_the_services_of_its_source_nodes() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../bi/pipelines/opac_tickets.py"
    ))
    .expect("the demo pipeline");
    let mut spec = pipeline::parse(&text).expect("valid");
    assert_eq!(pipeline_sources(&spec), ["component:default/opac"]);
    let mut second = spec.nodes[0].clone();
    second.name = "bronze_more".to_owned();
    second.kind = pipeline::Kind::Source {
        api: "/api/more".to_owned(),
        services: vec!["Component:Default/OPAC".to_owned(), "component:default/a".to_owned()],
    };
    spec.nodes.push(second);
    assert_eq!(
        pipeline_sources(&spec),
        ["component:default/a", "component:default/opac"]
    );
    spec.nodes
        .retain(|node| !matches!(node.kind, pipeline::Kind::Source { .. }));
    assert_eq!(pipeline_sources(&spec), Vec::<String>::new());
}
