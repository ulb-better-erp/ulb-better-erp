use app::models::User;
use laravel::testing::prelude::*;

/// The shell's pages need a signed-in account (issue #8).
async fn signed_in() -> User {
    User::factory().create().await.expect("account")
}

#[laravel::test]
async fn the_shell_pages_need_sign_in(app: Application) {
    for path in ["/", "/assigned", "/search"] {
        app.get(path).await.assert_redirect_to("/login");
    }
}

// Issue #15: the shell's pages (start, "Mir zugewiesen", search) render through Inertia.

#[laravel::test]
async fn the_start_page_renders_in_the_shell(app: Application) {
    app.get("/")
        .acting_as(&signed_in().await)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Home");
}

#[laravel::test]
async fn the_page_language_is_german_req_ux_06_1_3849(app: Application) {
    app.get("/")
        .acting_as(&signed_in().await)
        .await
        .assert_ok()
        .assert_see("<html lang=\"de\"");
}

#[laravel::test]
async fn assigned_to_me_renders(app: Application) {
    app.get("/assigned")
        .acting_as(&signed_in().await)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Assigned");
}

#[laravel::test]
async fn search_echoes_the_query(app: Application) {
    app.get("/search?q=Antrag")
        .acting_as(&signed_in().await)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Search")
        .equals("query", "Antrag");
}

#[laravel::test]
async fn an_empty_search_has_an_empty_query(app: Application) {
    app.get("/search?q=")
        .acting_as(&signed_in().await)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Search")
        .equals("query", "");
}

#[laravel::test]
async fn an_overlong_search_is_cut_to_200_characters(app: Application) {
    let long = "a".repeat(500);
    app.get(format!("/search?q={long}"))
        .acting_as(&signed_in().await)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Search")
        .satisfies("query", |query: String| query.chars().count() == 200);
}

#[laravel::test]
async fn a_search_without_query_has_an_empty_query(app: Application) {
    app.get("/search")
        .acting_as(&signed_in().await)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Search")
        .equals("query", "");
}
