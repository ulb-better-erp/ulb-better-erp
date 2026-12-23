use crate::lifecycle::{
    Access, CommandFacts, Declared, DeclaredRecords, Known, Practice, offer, out_of_service, problems,
};
use crate::phase::{Phase, Retirement};

fn expected(practice: Practice, phase: Phase) -> Access {
    let early = matches!(practice, Practice::Changes | Practice::Releases)
        || (practice == Practice::Contracts && phase >= Phase::Concretise);
    if phase == Phase::Operate || early {
        Access::Write
    } else {
        Access::NotOffered
    }
}

#[test]
fn offer_follows_phase_and_retirement_for_every_practice() {
    for practice in Practice::ALL {
        for phase in Phase::ALL {
            assert_eq!(
                offer(practice, phase, None),
                expected(practice, phase),
                "{practice:?} in {phase:?}"
            );
        }
        assert_eq!(
            offer(practice, Phase::Operate, Some(Retirement::Announced)),
            Access::Write,
            "{practice:?}"
        );
        assert_eq!(
            offer(practice, Phase::Operate, Some(Retirement::Retired)),
            Access::ReadOnly,
            "{practice:?}"
        );
    }
}

#[test]
fn contracts_start_in_phase_two_and_reviews_in_operation() {
    assert_eq!(offer(Practice::Contracts, Phase::Idea, None), Access::NotOffered);
    assert_eq!(offer(Practice::Contracts, Phase::Concretise, None), Access::Write);
    assert_eq!(offer(Practice::Reviews, Phase::Implement, None), Access::NotOffered);
}

#[test]
fn only_a_service_out_of_service_is_read_only() {
    assert!(out_of_service(Some(Retirement::Retired)));
    assert!(!out_of_service(Some(Retirement::Announced)));
    assert!(!out_of_service(None));
}

#[test]
fn every_practice_has_its_own_key_label_and_fitsm_process() {
    let mut keys: Vec<&str> = Practice::ALL.iter().map(|p| p.key()).collect();
    keys.dedup();
    assert_eq!(keys.len(), 8);
    for practice in Practice::ALL {
        assert_eq!(Practice::parse(practice.key()), Some(practice));
        assert!(practice.fitsm().ends_with(')'), "{practice:?}");
        assert_ne!(practice.label(), "");
    }
    let processes: std::collections::BTreeSet<&str> = Practice::ALL.iter().map(|p| p.fitsm()).collect();
    assert_eq!(processes.len(), 8);
    assert_eq!(Practice::parse("budget"), None);
    assert_eq!(Practice::Status.label(), "Status und Wartung");
    assert_eq!(
        Practice::Knowledge.fitsm(),
        "Incident and Service Request Management (ISRM)"
    );
}

const WRITES: &[&str] = &["work_items.change.create"];

fn records<'a>(table: &'a str, column: &'a str, prefix: Option<&'a str>) -> DeclaredRecords<'a> {
    DeclaredRecords {
        table,
        service_column: column,
        prefix,
        writes: WRITES,
    }
}

fn check(declared: &[Declared<'_>]) -> Vec<String> {
    let facts = |name: &str| {
        let fact = |bundle, read, takes_service| {
            Some(CommandFacts {
                bundle,
                read,
                takes_service,
            })
        };
        match name {
            "work_items.change.create" => fact("work-items", false, true),
            "work_items.change.note" => fact("work-items", false, false),
            "work_items.change.index" => fact("work-items", true, true),
            "tickets.problem.create" => fact("tickets", false, true),
            _ => None,
        }
    };
    let classed = |prefix: &str| prefix == "CH";
    let known = Known {
        bundles: &["work-items", "service-catalog"],
        command: &facts,
        classed: &classed,
    };
    problems(declared, &known)
}

#[test]
fn a_correct_practice_has_no_problem() {
    let good = [
        Declared {
            bundle: "work-items",
            key: "changes",
            records: Some(records("service_changes", "service_id", Some("CH"))),
        },
        Declared {
            bundle: "service-catalog",
            key: "retirement",
            records: None,
        },
    ];
    assert_eq!(check(&good), Vec::<String>::new());
}

#[test]
fn a_double_or_unknown_key_or_bundle_is_a_problem() {
    let wrong = [
        Declared {
            bundle: "service-catalog",
            key: "retirement",
            records: None,
        },
        Declared {
            bundle: "service-catalog",
            key: "retirement",
            records: None,
        },
        Declared {
            bundle: "costs",
            key: "budget",
            records: None,
        },
    ];
    let found = check(&wrong);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[0].contains("registered twice"));
    assert!(found[1].contains("none of the eight"));
    assert!(found[2].contains("unknown bundle `costs`"));
}

#[test]
fn a_practice_without_mandatory_service_column_is_a_problem() {
    for (table, column) in [
        ("service_changes", ""),
        ("", "service_id"),
        ("Changes", "service_id"),
        ("t", "9x"),
    ] {
        let found = check(&[Declared {
            bundle: "work-items",
            key: "changes",
            records: Some(records(table, column, None)),
        }]);
        assert_eq!(found.len(), 1, "{table} {column}: {found:?}");
        assert!(found[0].contains("mandatory service column"));
    }
    let long = "a".repeat(64);
    let found = check(&[Declared {
        bundle: "work-items",
        key: "changes",
        records: Some(records(&long, "service_id", None)),
    }]);
    assert_eq!(found.len(), 1);
    let edge = "a".repeat(63);
    assert_eq!(
        check(&[Declared {
            bundle: "work-items",
            key: "changes",
            records: Some(records(&edge, "s_1", None))
        }]),
        Vec::<String>::new()
    );
}

#[test]
fn a_write_command_without_required_service_is_a_problem() {
    let none = DeclaredRecords {
        writes: &[],
        ..records("service_changes", "service_id", None)
    };
    let found = check(&[Declared {
        bundle: "work-items",
        key: "changes",
        records: Some(none),
    }]);
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("names no command"));
    let bad = DeclaredRecords {
        writes: &["work_items.change.note", "work_items.nothing"],
        ..records("service_changes", "service_id", None)
    };
    let found = check(&[Declared {
        bundle: "work-items",
        key: "changes",
        records: Some(bad),
    }]);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].contains("does not require the integer `service`"));
    assert!(found[1].contains("unknown command `work_items.nothing`"));
}

#[test]
fn own_artefacts_without_class_are_a_problem() {
    let found = check(&[Declared {
        bundle: "work-items",
        key: "changes",
        records: Some(records("service_changes", "service_id", Some("XX"))),
    }]);
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("`XX` have no class"));
}

#[test]
fn a_read_or_foreign_command_is_no_write_of_the_practice() {
    let bad = DeclaredRecords {
        writes: &["work_items.change.index", "tickets.problem.create"],
        ..records("service_changes", "service_id", None)
    };
    let found = check(&[Declared {
        bundle: "work-items",
        key: "changes",
        records: Some(bad),
    }]);
    assert_eq!(
        found,
        [
            "lifecycle practice `changes`: command `work_items.change.index` is a GET and writes nothing",
            "lifecycle practice `changes`: command `tickets.problem.create` belongs to `tickets`, not to `work-items`",
        ]
    );
}

#[test]
fn what_is_known_shows_its_bundles_in_a_debug_line() {
    let none = |_: &str| None;
    let no = |_: &str| false;
    let known = Known {
        bundles: &["work-items"],
        command: &none,
        classed: &no,
    };
    assert_eq!(format!("{known:?}"), r#"Known { bundles: ["work-items"], .. }"#);
}
