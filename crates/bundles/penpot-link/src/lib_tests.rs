use super::*;

const FILE: &str = "502b4555-3f5f-807a-8008-846dcb0f4417";

fn design(url: &str) -> Result<Design, String> {
    check_url(url, "design.penpot.app")
}

#[test]
fn an_instance_is_an_https_host() {
    assert_eq!(instance_host(DEFAULT_INSTANCE), Ok("design.penpot.app".to_owned()));
    assert_eq!(
        instance_host("https://Penpot.Example.org/"),
        Ok("penpot.example.org".to_owned())
    );
    assert_eq!(
        instance_host("https://penpot.example.org:8443"),
        Ok("penpot.example.org:8443".to_owned())
    );
    for bad in [
        "http://penpot.example.org",
        "https://",
        "https://penpot.example.org/x",
        "penpot",
    ] {
        assert!(instance_host(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_design_is_a_file_of_our_penpot() {
    let workspace = format!("https://design.penpot.app/#/workspace?team-id=1&file-id={FILE}&page-id=2");
    assert_eq!(
        design(&workspace),
        Ok(Design {
            url: workspace.clone(),
            file_id: FILE.to_owned()
        })
    );
    let view = format!(
        "  https://Design.Penpot.app/#/view?file-id={}&section=interactions ",
        FILE.to_uppercase()
    );
    assert_eq!(design(&view).map(|found| found.file_id), Ok(FILE.to_owned()));
}

#[test]
fn every_other_address_is_refused_with_its_reason() {
    let cases = [
        (String::new(), "Die Adresse fehlt."),
        (
            format!("http://design.penpot.app/#/view?file-id={FILE}"),
            "Die Adresse muss mit https:// beginnen.",
        ),
        (
            format!("https://evil.example/#/view?file-id={FILE}"),
            "Die Adresse führt nicht zu unserem Penpot (design.penpot.app).",
        ),
        (
            format!("https://design.penpot.app.evil.example/?file-id={FILE}"),
            "Die Adresse führt nicht zu unserem Penpot (design.penpot.app).",
        ),
        (
            format!("https://user@design.penpot.app/?file-id={FILE}"),
            "Die Adresse darf keine Anmeldedaten enthalten.",
        ),
        (
            "https://design.penpot.app/#/dashboard".to_owned(),
            "Die Adresse nennt keine Penpot-Datei (file-id fehlt).",
        ),
        (
            "https://design.penpot.app/#/view?file-id=123".to_owned(),
            "Die file-id der Adresse ist keine Penpot-Kennung.",
        ),
        (
            format!("https://design.penpot.app/ #/view?file-id={FILE}"),
            "Die Adresse enthält Leer- oder Steuerzeichen.",
        ),
        (
            format!("https://design.penpot.app/{}?file-id={FILE}", "a".repeat(MAX_URL_CHARS)),
            "Die Adresse hat mehr als 1000 Zeichen.",
        ),
    ];
    for (url, reason) in cases {
        assert_eq!(design(&url), Err(reason.to_owned()), "{url}");
    }
}

#[test]
fn a_title_is_trimmed_and_limited() {
    assert_eq!(check_title("  Trefferliste "), Ok("Trefferliste".to_owned()));
    assert_eq!(check_title(" "), Err("Der Titel fehlt.".to_owned()));
    assert!(check_title(&"a".repeat(MAX_TITLE_CHARS)).is_ok());
    assert_eq!(
        check_title(&"a".repeat(MAX_TITLE_CHARS + 1)),
        Err("Der Titel hat mehr als 200 Zeichen.".to_owned())
    );
    assert_eq!(
        check_title("a\u{7}"),
        Err("Der Titel enthält Steuerzeichen.".to_owned())
    );
}

#[test]
fn a_file_id_is_exactly_five_hex_groups_of_8_4_4_4_12() {
    for bad in [
        format!("{FILE}-1234"),
        "502b4555-3f5f-807a-8008-846dcb0f441g".to_owned(),
        "502b45550-3f5f-807a-8008-846dcb0f441".to_owned(),
    ] {
        let url = format!("https://design.penpot.app/#/view?file-id={bad}");
        assert_eq!(
            design(&url),
            Err("Die file-id der Adresse ist keine Penpot-Kennung.".to_owned()),
            "{bad}"
        );
    }
}

#[test]
fn an_address_of_exactly_the_limit_is_taken() {
    let head = format!("https://design.penpot.app/#/view?file-id={FILE}&x=");
    let url = format!("{head}{}", "a".repeat(MAX_URL_CHARS - head.chars().count()));
    assert_eq!(url.chars().count(), MAX_URL_CHARS);
    assert_eq!(design(&url).map(|found| found.file_id), Ok(FILE.to_owned()));
}

#[test]
fn a_missing_or_blank_penpot_url_means_penpot_s_cloud() {
    assert_eq!(instance(None), DEFAULT_INSTANCE);
    assert_eq!(instance(Some("  ")), DEFAULT_INSTANCE);
    assert_eq!(
        instance(Some("https://penpot.example.org")),
        "https://penpot.example.org"
    );
}
