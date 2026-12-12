use serde_json::json;

use super::*;

fn switch(bundle: &str, space: u64, enabled: bool) -> Switch {
    Switch {
        bundle: bundle.into(),
        space,
        enabled,
    }
}

fn command(name: &str, method: &str, path: &str) -> CommandSpec {
    CommandSpec {
        bundle: "tickets".into(),
        name: name.into(),
        method: method.into(),
        path: path.into(),
        input_schema: json!({ "type": "object" }),
    }
}

#[test]
fn a_bundle_without_switches_stored_on() {
    assert!(stored_on("tickets", None, &[]));
    assert!(stored_on("tickets", Some(7), &[]));
}

#[test]
fn the_core_is_always_on() {
    let off = [switch(CORE, INSTANCE, false), switch(CORE, 7, false)];
    assert!(stored_on(CORE, None, &off));
    assert!(stored_on(CORE, Some(7), &off));
}

#[test]
fn an_instance_switch_decides_without_a_space() {
    assert!(!stored_on("tickets", None, &[switch("tickets", INSTANCE, false)]));
    assert!(stored_on("tickets", None, &[switch("tickets", INSTANCE, true)]));
    assert!(stored_on("tickets", None, &[switch("wiki", INSTANCE, false)]));
}

#[test]
fn an_instance_switch_that_is_off_wins_over_a_space() {
    let switches = [switch("tickets", INSTANCE, false), switch("tickets", 7, true)];
    assert!(!stored_on("tickets", Some(7), &switches));
}

#[test]
fn a_space_can_switch_a_bundle_off_for_itself_only() {
    let switches = [switch("tickets", 7, false)];
    assert!(!stored_on("tickets", Some(7), &switches));
    assert!(stored_on("tickets", Some(8), &switches));
    assert!(stored_on("tickets", None, &switches));
}

#[test]
fn space_zero_means_the_instance() {
    assert!(stored_on("tickets", Some(INSTANCE), &[switch("tickets", 7, false)]));
    assert!(!stored_on(
        "tickets",
        Some(INSTANCE),
        &[switch("tickets", INSTANCE, false)]
    ));
}

#[test]
fn valid_declarations_pass() {
    let commands = [
        command("tickets.list", "GET", "/api/tickets"),
        command("tickets.store", "POST", "/api/tickets"),
        CommandSpec {
            bundle: CORE.into(),
            ..command("core.registry.show", "GET", "/api/registry")
        },
    ];
    assert_eq!(check(&commands, &["tickets"]), []);
}

#[test]
fn names_follow_the_rule() {
    for name in ["tickets.list", "org.units.store", "a.b", "x2.y_z"] {
        assert_eq!(check(&[command(name, "GET", "/api/x")], &["tickets"]), [], "{name}");
    }
    let long = format!("a.{}", "b".repeat(63));
    for name in [
        "tickets",
        "Tickets.list",
        ".list",
        "list.",
        "ti-ckets.list",
        "a b.c",
        "ab",
        long.as_str(),
    ] {
        assert_eq!(
            check(&[command(name, "GET", "/api/x")], &["tickets"]),
            [RegistryError::InvalidName(name.into())],
            "{name}"
        );
    }
    assert_eq!(
        check(
            &[command(&format!("a.{}", "b".repeat(62)), "GET", "/api/x")],
            &["tickets"]
        ),
        []
    );
}

#[test]
fn duplicates_are_refused() {
    let commands = [
        command("tickets.list", "GET", "/api/tickets/{ticket}"),
        command("tickets.list", "GET", "/api/other"),
        command("tickets.show", "GET", "/api/tickets/{id}"),
    ];
    let mut commands = commands.to_vec();
    for command in &mut commands {
        command.input_schema = json!({ "type": "object", "properties": { "ticket": { "type": "integer" }, "id": { "type": "integer" } }, "required": ["ticket", "id"] });
    }
    assert_eq!(
        check(&commands, &["tickets"]),
        [
            RegistryError::DuplicateName("tickets.list".into()),
            RegistryError::DuplicateRoute("tickets.list".into(), "tickets.show".into()),
        ]
    );
}

#[test]
fn the_same_path_with_another_method_is_no_duplicate() {
    let commands = [
        command("tickets.list", "GET", "/api/tickets"),
        command("tickets.store", "POST", "/api/tickets"),
    ];
    assert_eq!(check(&commands, &["tickets"]), []);
}

#[test]
fn methods_paths_and_bundles_are_checked() {
    assert_eq!(
        check(&[command("tickets.x", "HEAD", "/api/x")], &["tickets"]),
        [RegistryError::InvalidMethod("tickets.x".into(), "HEAD".into())]
    );
    for method in ["GET", "POST", "PUT", "PATCH", "DELETE"] {
        assert_eq!(check(&[command("tickets.x", method, "/api/x")], &["tickets"]), []);
    }
    assert_eq!(
        check(&[command("tickets.x", "GET", "/tickets")], &["tickets"]),
        [RegistryError::InvalidPath("tickets.x".into(), "/tickets".into())]
    );
    assert_eq!(
        check(&[command("tickets.x", "GET", "/api/x")], &["wiki"]),
        [RegistryError::UnknownBundle("tickets.x".into(), "tickets".into())]
    );
}

#[test]
fn the_schema_must_be_an_object_schema_with_every_path_parameter_required() {
    let mut bad = command("tickets.x", "GET", "/api/x");
    bad.input_schema = json!({ "type": "array" });
    assert_eq!(
        check(&[bad], &["tickets"]),
        [RegistryError::InvalidSchema("tickets.x".into())]
    );

    let mut missing = command("tickets.show", "GET", "/api/tickets/{ticket}/notes/{note}");
    missing.input_schema = json!({
        "type": "object",
        "properties": { "ticket": { "type": "integer" }, "note": { "type": "integer" } },
        "required": ["ticket"],
    });
    assert_eq!(
        check(&[missing.clone()], &["tickets"]),
        [RegistryError::PathParameterNotInSchema(
            "tickets.show".into(),
            "note".into()
        )]
    );

    missing.input_schema = json!({ "type": "object", "required": ["ticket", "note"] });
    assert_eq!(
        check(&[missing.clone()], &["tickets"]).len(),
        2,
        "required but no properties"
    );

    missing.input_schema = json!({
        "type": "object",
        "properties": { "ticket": { "type": "integer" }, "note": { "type": ["integer", "null"] } },
        "required": ["ticket", "note"],
    });
    assert_eq!(check(&[missing], &["tickets"]), []);
}

/// A property built as `null` (or `{}`, a wrong type name, an empty list)
/// tells callers and models nothing: every input property names its type.
#[test]
fn every_input_property_names_its_json_type() {
    for (property, typed) in [
        (json!({ "type": "string" }), true),
        (json!({ "type": "integer", "minimum": 1 }), true),
        (json!({ "type": "number" }), true),
        (json!({ "type": "boolean" }), true),
        (json!({ "type": "object" }), true),
        (json!({ "type": "array" }), true),
        (json!({ "type": "null" }), true),
        (json!({ "type": ["integer", "null"] }), true),
        (Value::Null, false),
        (json!({}), false),
        (json!({ "minimum": 1 }), false),
        (json!({ "type": "int" }), false),
        (json!({ "type": 1 }), false),
        (json!({ "type": [] }), false),
        (json!({ "type": ["integer", "int"] }), false),
        (json!({ "type": ["int", "integer"] }), false),
        (json!("string"), false),
    ] {
        let mut spec = command("tickets.x", "POST", "/api/x");
        spec.input_schema = json!({
            "type": "object",
            "properties": { "fine": { "type": "string" }, "field": property },
        });
        let expected = if typed {
            vec![]
        } else {
            vec![RegistryError::UntypedProperty("tickets.x".into(), "field".into())]
        };
        assert_eq!(check(&[spec], &["tickets"]), expected, "{property}");
    }
}

#[test]
fn path_parameters_and_shapes() {
    assert_eq!(path_params("/api/a/{x}/b/{y}"), ["x", "y"]);
    assert_eq!(path_params("/api/a"), [] as [&str; 0]);
    assert_eq!(route_shape("/api/a/{x}/b/{y}"), "/api/a/{}/b/{}");
    assert_eq!(route_shape("/api/{x"), "/api/{x");
}

#[test]
fn rest_input_merges_body_and_path() {
    let path = [
        ("unit".to_owned(), "12".to_owned()),
        ("key".to_owned(), "abc".to_owned()),
    ];
    let input = rest_input(&path, Some(json!({ "name": "A" }))).ok();
    assert_eq!(
        input.map(Value::Object),
        Some(json!({ "name": "A", "unit": 12, "key": "abc" }))
    );
}

#[test]
fn rest_input_accepts_a_body_that_repeats_the_path() {
    let path = [("unit".to_owned(), "12".to_owned())];
    let input = rest_input(&path, Some(json!({ "unit": 12 }))).ok();
    assert_eq!(input.map(Value::Object), Some(json!({ "unit": 12 })));
}

#[test]
fn rest_input_refuses_a_body_that_contradicts_the_path() {
    let path = [("unit".to_owned(), "12".to_owned())];
    assert_eq!(
        rest_input(&path, Some(json!({ "unit": 13 }))),
        Err("`unit` in the body does not match the path".to_owned())
    );
}

#[test]
fn rest_input_needs_an_object_body() {
    assert_eq!(rest_input(&[], None), Ok(Map::new()));
    assert_eq!(rest_input(&[], Some(Value::Null)), Ok(Map::new()));
    assert!(rest_input(&[], Some(json!([1]))).is_err());
}

#[test]
fn the_space_comes_from_space_id() {
    let input = |value| rest_input(&[], Some(value)).unwrap_or_default();
    assert_eq!(space_of(&input(json!({ "space_id": 7 }))), Some(7));
    assert_eq!(space_of(&input(json!({ "space_id": "7" }))), None);
    assert_eq!(space_of(&input(json!({}))), None);
}

#[test]
fn parity_gaps_are_api_routes_without_a_command() {
    let commands = [command("tickets.show", "GET", "/api/tickets/{ticket}")];
    let routes = [
        ("GET".to_owned(), "/api/tickets/{id}".to_owned()),
        ("HEAD".to_owned(), "/api/tickets/{id}".to_owned()),
        ("DELETE".to_owned(), "/api/tickets/{id}".to_owned()),
        ("POST".to_owned(), "/api/other".to_owned()),
        ("GET".to_owned(), "/tickets".to_owned()),
    ];
    assert_eq!(
        parity_gaps(&routes, &commands),
        [
            ("DELETE".to_owned(), "/api/tickets/{id}".to_owned()),
            ("POST".to_owned(), "/api/other".to_owned()),
        ]
    );
}

#[test]
fn query_strings_decode() {
    let pairs = |query| parse_query(query);
    assert_eq!(
        pairs("a=1&b=x+y&c=%C3%A4%2F&flag&&d="),
        [
            ("a".to_owned(), "1".to_owned()),
            ("b".to_owned(), "x y".to_owned()),
            ("c".to_owned(), "ä/".to_owned()),
            ("flag".to_owned(), String::new()),
            ("d".to_owned(), String::new()),
        ]
    );
    assert_eq!(pairs(""), []);
    assert_eq!(pairs("a=%zz&b=%2&c=%FF&d=2"), [("d".to_owned(), "2".to_owned())]);
    assert_eq!(pairs("e=%4"), []);
}

#[test]
fn query_input_turns_digits_into_numbers() {
    assert_eq!(
        query_input("unit=12&name=a1&unit=13"),
        json!({ "unit": 13, "name": "a1" })
    );
    assert_eq!(query_input(""), json!({}));
}

#[test]
fn views_need_own_prefixes() {
    let ok = [
        ("tickets", "/tickets"),
        ("wiki", "/wiki/pages"),
        (CORE, "/admin"),
        ("desk", "/service-desk-2/level_"),
    ];
    assert_eq!(
        check_views(&ok, &["tickets", "wiki", "desk"]),
        [RegistryError::InvalidPrefix(
            "desk".into(),
            "/service-desk-2/level_".into()
        )],
        "lower-case letters, digits, `-` and `/` only"
    );
    assert_eq!(check_views(&ok[..3], &["tickets", "wiki"]), []);
    assert_eq!(check_views(&[("desk", "/service-desk-2/a1")], &["desk"]), []);
    for prefix in [
        "/",
        "tickets",
        "/tickets/",
        "/Tickets",
        "/api",
        "/api/x",
        "/mcp",
        "/mcp/x",
        "/a b",
        "",
    ] {
        assert_eq!(
            check_views(&[("tickets", prefix)], &["tickets"]),
            [RegistryError::InvalidPrefix("tickets".into(), prefix.into())],
            "{prefix:?}"
        );
    }
    assert_eq!(check_views(&[("tickets", "/apis")], &["tickets"]), []);
    assert_eq!(
        check_views(&[("tickets", "/t")], &[]),
        [RegistryError::UnknownViewsBundle("tickets".into(), "/t".into())]
    );
}

#[test]
fn views_prefixes_must_not_overlap() {
    let views = [("tickets", "/t"), ("wiki", "/w"), ("mail", "/t/mail"), ("chat", "/w")];
    assert_eq!(
        check_views(&views, &["tickets", "wiki", "mail", "chat"]),
        [
            RegistryError::OverlappingPrefix("tickets".into(), "mail".into()),
            RegistryError::OverlappingPrefix("wiki".into(), "chat".into()),
        ]
    );
    assert_eq!(
        check_views(&[("tickets", "/t"), ("wiki", "/tt")], &["tickets", "wiki"]),
        []
    );
}

#[test]
fn prefixes_contain_paths_below_them() {
    assert!(prefix_contains("/a", "/a"));
    assert!(prefix_contains("/a", "/a/b"));
    assert!(!prefix_contains("/a", "/ab"));
    assert!(!prefix_contains("/a/b", "/a"));
}

#[test]
fn a_space_must_be_a_path_parameter() {
    let mut free = command("tickets.store", "POST", "/api/tickets");
    free.input_schema = json!({ "type": "object", "properties": { "space_id": { "type": "integer" } } });
    assert_eq!(
        check(&[free], &["tickets"]),
        [RegistryError::SpaceOutsidePath("tickets.store".into())]
    );

    let mut scoped = command("tickets.store", "POST", "/api/spaces/{space_id}/tickets");
    scoped.input_schema = json!({
        "type": "object",
        "properties": { "space_id": { "type": "integer" } },
        "required": ["space_id"],
    });
    assert_eq!(check(&[scoped], &["tickets"]), []);
}

fn with_schema(spec: CommandSpec, properties: &serde_json::Value) -> CommandSpec {
    CommandSpec {
        input_schema: json!({ "type": "object", "properties": properties }),
        ..spec
    }
}

#[test]
fn fitting_space_declarations_pass() {
    let commands = [
        command("tickets.list", "GET", "/api/tickets"),
        command("tickets.show", "GET", "/api/tickets/{ticket}"),
        command("tickets.in_space", "GET", "/api/spaces/{space_id}/tickets/{ticket}"),
        with_schema(
            command("tickets.move", "POST", "/api/tickets/move"),
            &json!({ "ticket_id": {} }),
        ),
        CommandSpec {
            bundle: CORE.into(),
            ..command("core.registry.show", "GET", "/api/registry/{x}")
        },
    ];
    let sources = [
        ("tickets.list", SpaceSource::Instance),
        ("tickets.show", SpaceSource::Object),
        ("tickets.in_space", SpaceSource::Path),
        ("tickets.move", SpaceSource::Object),
    ];
    assert_eq!(check_spaces(&commands, &sources), []);
}

#[test]
fn a_bundle_command_must_declare_its_space() {
    let commands = [command("tickets.show", "GET", "/api/tickets/{ticket}")];
    assert_eq!(
        check_spaces(&commands, &[]),
        [RegistryError::MissingSpaceSource("tickets.show".into())]
    );
}

#[test]
fn an_object_parameter_cannot_be_instance_wide() {
    let commands = [
        command("tickets.show", "GET", "/api/tickets/{ticket}"),
        with_schema(
            command("tickets.move", "POST", "/api/tickets/move"),
            &json!({ "ticket_id": {}, "text": {} }),
        ),
        with_schema(
            command("tickets.find", "POST", "/api/tickets/find"),
            &json!({ "id": {} }),
        ),
    ];
    let sources = [
        ("tickets.show", SpaceSource::Instance),
        ("tickets.move", SpaceSource::Instance),
        ("tickets.find", SpaceSource::Instance),
    ];
    assert_eq!(
        check_spaces(&commands, &sources),
        [
            RegistryError::InstanceWithObject("tickets.show".into(), "ticket".into()),
            RegistryError::InstanceWithObject("tickets.move".into(), "ticket_id".into()),
            RegistryError::InstanceWithObject("tickets.find".into(), "id".into()),
        ]
    );
}

#[test]
fn the_space_comes_from_the_path_exactly_when_it_is_there() {
    let commands = [
        command("tickets.a", "GET", "/api/spaces/{space_id}/tickets"),
        command("tickets.b", "GET", "/api/spaces/{space_id}/tickets/{ticket}"),
        command("tickets.c", "GET", "/api/tickets/{ticket}"),
    ];
    let sources = [
        ("tickets.a", SpaceSource::Instance),
        ("tickets.b", SpaceSource::Object),
        ("tickets.c", SpaceSource::Path),
    ];
    assert_eq!(
        check_spaces(&commands, &sources),
        [
            RegistryError::SpacePathMismatch("tickets.a".into()),
            RegistryError::SpacePathMismatch("tickets.b".into()),
            RegistryError::SpacePathMismatch("tickets.c".into()),
        ]
    );
}

#[test]
fn an_object_source_needs_an_id() {
    let commands = [with_schema(
        command("tickets.list", "GET", "/api/tickets"),
        &json!({ "space_id": {}, "q": {} }),
    )];
    assert_eq!(
        check_spaces(&commands, &[("tickets.list", SpaceSource::Object)]),
        [RegistryError::ObjectWithoutId("tickets.list".into())]
    );
}

#[test]
fn space_declarations_name_one_bundle_command_once() {
    let commands = [
        command("tickets.list", "GET", "/api/tickets"),
        CommandSpec {
            bundle: CORE.into(),
            ..command("core.registry.show", "GET", "/api/registry")
        },
    ];
    let sources = [
        ("tickets.list", SpaceSource::Instance),
        ("tickets.list", SpaceSource::Instance),
        ("tickets.gone", SpaceSource::Instance),
        ("core.registry.show", SpaceSource::Instance),
    ];
    assert_eq!(
        check_spaces(&commands, &sources),
        [
            RegistryError::DuplicateSpaceSource("tickets.list".into()),
            RegistryError::UnknownSpaceSource("tickets.gone".into()),
            RegistryError::SpaceSourceForCore("core.registry.show".into()),
        ]
    );
}

#[test]
fn id_fields_list_path_parameters_first_without_the_space() {
    let spec = with_schema(
        command("tickets.x", "POST", "/api/spaces/{space_id}/tickets/{ticket}"),
        &json!({ "space_id": {}, "ticket": {}, "owner_id": {}, "idea": {}, "id": {} }),
    );
    assert_eq!(id_fields(&spec), ["ticket", "id", "owner_id"]);
}

/// A dependency table like the registry's: wiki needs gitlab-sync and
/// files, board needs work-items, work-items needs gitlab-sync; chat and
/// tickets need nothing.
fn graph(key: &str) -> &'static [&'static str] {
    match key {
        "wiki" => &["gitlab-sync", "files"],
        "board" => &["work-items"],
        "work-items" => &["gitlab-sync"],
        "loop-a" => &["loop-b"],
        "loop-b" => &["loop-a"],
        _ => &[],
    }
}

const KEYS: [&str; 7] = ["board", "chat", "files", "gitlab-sync", "tickets", "wiki", "work-items"];

fn closure(key: &str) -> BTreeSet<&'static str> {
    let mut all = BTreeSet::new();
    let mut next: Vec<&'static str> = graph(key).to_vec();
    while let Some(dependency) = next.pop() {
        if all.insert(dependency) {
            next.extend(graph(dependency));
        }
    }
    all
}

#[test]
fn a_switched_off_bundle_switches_off_exactly_its_dependents() {
    for off in KEYS {
        for scope in [INSTANCE, 7] {
            let switches = [switch(off, scope, false)];
            for key in KEYS {
                let expected_off = key == off || closure(key).contains(off);
                let space = Some(7);
                assert_eq!(
                    !is_on(key, space, &switches, &graph),
                    expected_off,
                    "{off} off in {scope}: {key}"
                );
                assert_eq!(
                    first_off(key, space, &switches, &graph).as_deref(),
                    expected_off.then_some(off),
                    "{off}: {key}"
                );
                // Another space is untouched by a space switch.
                assert_eq!(
                    !is_on(key, Some(8), &switches, &graph),
                    expected_off && scope == INSTANCE
                );
            }
        }
    }
}

#[test]
fn a_bundle_without_dependencies_runs_with_every_other_bundle_off() {
    for key in ["chat", "tickets", "files", "gitlab-sync"] {
        let switches: Vec<Switch> = KEYS
            .iter()
            .filter(|other| **other != key)
            .map(|other| switch(other, INSTANCE, false))
            .collect();
        assert!(is_on(key, Some(7), &switches, &graph), "{key}");
    }
}

#[test]
fn the_own_switch_is_named_before_a_dependency() {
    let switches = [switch("board", INSTANCE, false), switch("gitlab-sync", INSTANCE, false)];
    assert_eq!(first_off("board", None, &switches, &graph).as_deref(), Some("board"));
    assert_eq!(
        first_off("wiki", None, &switches, &graph).as_deref(),
        Some("gitlab-sync")
    );
}

#[test]
fn a_dependency_cycle_ends_the_walk() {
    assert!(is_on("loop-a", None, &[], &graph));
    assert!(!is_on("loop-a", None, &[switch("loop-b", INSTANCE, false)], &graph));
}

#[test]
fn the_core_is_on_whatever_its_dependencies_say() {
    assert!(is_on(CORE, Some(7), &[switch("gitlab-sync", INSTANCE, false)], &|_| &[
        "gitlab-sync"
    ]));
}
