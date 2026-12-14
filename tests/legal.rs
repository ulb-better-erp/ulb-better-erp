//! Privacy notice and imprint (#271): pages for guests and for signed-in
//! people; without a configured text they say so instead of failing.

use app::models::User;
use laravel::testing::prelude::*;

#[laravel::test]
async fn guests_and_signed_in_people_see_privacy_notice_and_imprint(app: Application) {
    let user = User::factory().create().await.unwrap();
    for (path, which) in [("/datenschutz", "privacy"), ("/impressum", "imprint")] {
        app.get(path)
            .await
            .assert_ok()
            .assert_inertia()
            .component("legal/Text")
            .equals("which", which)
            .equals("blocks", serde_json::json!([]));
        app.get(path)
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .component("legal/Text")
            .equals("which", which);
    }
}

/// The testing application with the organisation's texts configured.
fn with_texts() -> Application {
    app::testing::configure()
        .with_env(
            "LEGAL_PRIVACY_PATH",
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/legal/datenschutz.txt"),
        )
        .with_env(
            "LEGAL_IMPRINT_PATH",
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/legal/impressum.txt"),
        )
        .create()
}

#[laravel::test(app = with_texts)]
async fn the_organisations_texts_are_shown_as_headings_and_paragraphs(app: Application) {
    app.get("/datenschutz")
        .await
        .assert_ok()
        .assert_inertia()
        .component("legal/Text")
        .equals(
            "blocks",
            serde_json::json!([
                { "kind": "heading", "text": "Verantwortlich" },
                { "kind": "paragraph", "lines": ["Beispiel-Bibliothek", "Beispielweg 1"] },
                { "kind": "paragraph", "lines": ["Text der Datenschutzhinweise."] },
            ]),
        );
    app.get("/impressum")
        .await
        .assert_ok()
        .assert_inertia()
        .component("legal/Text")
        .equals(
            "blocks",
            serde_json::json!([{ "kind": "paragraph", "lines": ["Beispiel-Bibliothek", "Beispielweg 1"] }]),
        );
}
