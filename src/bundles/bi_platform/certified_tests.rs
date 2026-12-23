use super::{DEMO_FILES, FILES, problem, slug};

#[test]
fn every_certified_and_demo_dashboard_file_validates() {
    let problems: Vec<String> = FILES
        .iter()
        .chain(DEMO_FILES)
        .filter_map(|(path, text)| problem(path, text))
        .collect();
    assert_eq!(problems, Vec::<String>::new());
    assert!(!super::DEMO_FILES.is_empty(), "the bundle ships a demo dashboard");
}

#[test]
fn a_file_needs_a_slug_space_a_snake_name_and_a_valid_spec() {
    let valid = super::DEMO_FILES[0].1;
    assert_eq!(problem("team-1-1-1/opac.json", valid), None);
    for path in [
        "Team 1.1.1/opac.json",
        "team/Opac.json",
        "team/opac.yaml",
        "opac.json",
        "a/b/c.json",
        "team/.json",
    ] {
        assert!(
            problem(path, valid).is_some_and(|text| text.contains("<space>/<snake_case>.json")),
            "{path}"
        );
    }
    assert!(problem("team/opac.json", "{").is_some_and(|text| text.contains("no JSON")));
    let refused = problem("team/opac.json", r#"{"spec":"ulb-dashboard/1","title":"x","tiles":[]}"#);
    assert!(
        refused.is_some_and(|text| text.starts_with("team/opac.json: tiles")),
        "path and rule"
    );
}

#[test]
fn a_slug_is_lowercase_with_single_dashes() {
    assert_eq!(slug("Team 1.1.1"), "team-1-1-1");
    assert_eq!(slug("  Digitale  Sammlungen!"), "digitale-sammlungen");
    assert_eq!(slug("Katalogdienste"), "katalogdienste");
    assert_eq!(slug("Öffentlich"), "oeffentlich");
    assert_eq!(slug("Ämter"), "aemter");
    assert_eq!(slug("Übersicht Straße für Bücher"), "uebersicht-strasse-fuer-buecher");
}

#[test]
fn a_path_fits_its_column_with_the_demo_prefix() {
    let spec = r#"{"spec":"ulb-dashboard/1"}"#;
    let at = format!("team/{}.json", "a".repeat(super::MAX_PATH - "team/.json".len()));
    assert!(
        !problem(&at, spec).is_some_and(|problem| problem.contains("at most 195 characters")),
        "{at}"
    );
    let over = format!("team/{}.json", "a".repeat(super::MAX_PATH + 1 - "team/.json".len()));
    assert_eq!(problem(&over, spec), Some(format!("{over}: at most 195 characters")));
    assert!(super::MAX_PATH + "demo/".len() <= 200);
}

#[test]
fn an_import_reports_one_line_per_file_and_refusals_as_errors() {
    use super::{FileOutcome, report_lines};
    use crate::bundles::bi_platform::dashboards::Imported;
    let outcome = |path: &str, imported: Option<Imported>, problem: Option<&str>| FileOutcome {
        path: path.to_owned(),
        dashboard_id: imported.map(|_| 7),
        imported,
        space: imported.map(|_| "Katalog (3)".to_owned()),
        problem: problem.map(str::to_owned),
    };
    let lines = report_lines(&[
        outcome("katalog/a.json", Some(Imported::Created), None),
        outcome("katalog/b.json", Some(Imported::Unchanged), None),
        outcome("x/c.json", None, Some("x/c.json: no single space named `x`")),
        outcome("y/d.json", None, None),
    ]);
    assert_eq!(
        lines,
        vec![
            Ok("katalog/a.json: Created in space Katalog (3)".to_owned()),
            Ok("katalog/b.json: Unchanged in space Katalog (3)".to_owned()),
            Err("x/c.json: no single space named `x`".to_owned()),
        ]
    );
}
