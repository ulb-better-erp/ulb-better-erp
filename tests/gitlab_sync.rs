//! Bundle gitlab-sync, slice #18 (GRD-01, GRD-03, GRD-10): the operator sees
//! the GitLab connection and links organisation units to GitLab groups, on
//! REST and MCP alike. GitLab is a fake HTTP server that replays the
//! recorded answers of `crates/bundles/gitlab-sync/recorded/`, the same the
//! crate's contract tests use: no live GitLab in CI. The server answers
//! `401` to any request without the token of the token file.

use std::sync::OnceLock;

use app::bundles::gitlab_sync::models::GitLabGroupLink;
use app::models::User;
use app::org::OrgUnit;
use app::registry::Command;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

mod admission;
mod doors;
mod fake_gitlab;

use fake_gitlab::{FakeGitLab, test_token};

fn healthy() -> &'static FakeGitLab {
    static SERVER: OnceLock<FakeGitLab> = OnceLock::new();
    SERVER.get_or_init(|| FakeGitLab::start("healthy"))
}

fn community() -> &'static FakeGitLab {
    static SERVER: OnceLock<FakeGitLab> = OnceLock::new();
    SERVER.get_or_init(|| FakeGitLab::start("community"))
}

fn with_gitlab(server: &FakeGitLab) -> Application {
    server.app()
}

fn with_healthy_gitlab() -> Application {
    with_gitlab(healthy())
}

fn with_community_gitlab() -> Application {
    with_gitlab(community())
}

/// A token file whose token GitLab does not know: the fake answers `401`.
fn with_a_wrong_token() -> Application {
    let file = std::env::temp_dir().join(format!("ulb-gitlab-{}-wrong", std::process::id()));
    std::fs::write(&file, format!("{}-other", test_token())).expect("token file");
    app::testing::configure()
        .with_env("GITLAB_URL", &healthy().url)
        .with_env("GITLAB_TOKEN_FILE", file.to_string_lossy().as_ref())
        .with_env("GITLAB_ROOT_GROUP", "ulb/it")
        .create()
}

fn with_a_missing_token_file() -> Application {
    app::testing::configure()
        .with_env("GITLAB_URL", &healthy().url)
        .with_env("GITLAB_TOKEN_FILE", "/nonexistent/ulb-gitlab-token")
        .with_env("GITLAB_ROOT_GROUP", "ulb/it")
        .create()
}

/// Nothing listens on the port of a closed listener.
fn with_gitlab_down() -> Application {
    // Port 1 is privileged: no test (and no unprivileged process) can
    // listen there. A freed ephemeral port was taken again by a parallel
    // test's fake GitLab, which then answered "ok" (CI of #764).
    app::testing::configure()
        .with_env("GITLAB_URL", "http://127.0.0.1:1")
        .with_env("GITLAB_TOKEN_FILE", &healthy().token_file)
        .with_env("GITLAB_ROOT_GROUP", "ulb/it")
        .create()
}

fn half_configured() -> Application {
    app::testing::configure()
        .with_env("GITLAB_URL", "https://git.example.test")
        .create()
}

/// A member of the root with a root role holding `gitlab_sync.manage`.
async fn operator() -> User {
    let user = admission::member().await;
    let root = admission::root().await;
    app::roles::give_root_role(
        "GitLab-Betrieb",
        |entry| entry.key == "gitlab_sync.manage",
        user.id,
        root.id,
    )
    .await
    .expect("role");
    user
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

/// Calls `name` on both doors and asserts they answer alike; the answer.
async fn both(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    if rest.0 < 300 {
        assert_eq!(rest.1, mcp.1, "{name}");
    }
    rest
}

#[laravel::test]
async fn without_settings_the_operator_sees_not_configured(app: Application) {
    let operator = operator().await;
    let (status, health) = both(&app, &operator, "gitlab_sync.health", &json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(health["state"], "not_configured");
    let (status, body) = doors::rest(&app, &operator, command("gitlab_sync.structure"), &json!({})).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("GitLab is not configured"))
    );
    app.command("gitlab:health")
        .await
        .assert_successful()
        .assert_error_output_contains("GitLab is not configured");
}

#[laravel::test(app = half_configured)]
async fn half_the_settings_are_misconfigured(app: Application) {
    let operator = operator().await;
    let (_, health) = both(&app, &operator, "gitlab_sync.health", &json!({})).await;
    assert_eq!(health["state"], "misconfigured");
    assert_eq!(
        health["problems"],
        json!(["GitLab needs all three settings; missing: GITLAB_TOKEN_FILE, GITLAB_ROOT_GROUP"])
    );
    app.command("gitlab:health").await.assert_exit_code(1);
}

#[laravel::test(app = with_healthy_gitlab)]
async fn a_healthy_gitlab_shows_version_and_edition_never_the_token_req_grd_03_1_eb9f(app: Application) {
    let operator = operator().await;
    let server = healthy();
    let (status, health) = both(&app, &operator, "gitlab_sync.health", &json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(
        health,
        json!({
            "state": "ok", "url": server.url, "root_group": "ulb/it", "version": "18.6.1-ee",
            "revision": "6a1f0c2b9e3", "enterprise": true, "problems": [],
        })
    );
    assert!(!health.to_string().contains(&server.token));
    // Other tests send wrong tokens to the same server; none sends none.
    let seen = server.seen();
    assert!(
        seen.iter()
            .any(|seen| seen.key == "GET /api/v4/metadata" && seen.token.as_deref() == Some(server.token.as_str())),
        "the request carries the token of the file"
    );
    assert!(
        seen.iter().all(|seen| seen.token.is_some()),
        "every request carries a token"
    );
    app.command("gitlab:health")
        .await
        .assert_successful()
        .assert_error_output_contains("(version 18.6.1-ee): Ok");
}

#[laravel::test(app = with_community_gitlab)]
async fn a_community_edition_is_degraded_req_grd_03_1_eb9f(app: Application) {
    let operator = operator().await;
    let (_, health) = both(&app, &operator, "gitlab_sync.health", &json!({})).await;
    assert_eq!(health["state"], "degraded");
    assert_eq!(health["enterprise"], false);
    app.command("gitlab:health").await.assert_exit_code(1);
}

#[laravel::test(app = with_a_wrong_token)]
async fn a_wrong_token_fails(app: Application) {
    let operator = operator().await;
    let (_, health) = both(&app, &operator, "gitlab_sync.health", &json!({})).await;
    assert_eq!(health["state"], "failing");
    assert_eq!(health["problems"], json!(["GitLab refused the token (401)"]));
    let (status, body) = doors::rest(&app, &operator, command("gitlab_sync.structure"), &json!({})).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (502, Some("GitLab refused the token (401)"))
    );
}

#[laravel::test(app = with_a_missing_token_file)]
async fn an_unreadable_token_file_is_misconfigured(app: Application) {
    let operator = operator().await;
    let (_, health) = both(&app, &operator, "gitlab_sync.health", &json!({})).await;
    assert_eq!(health["state"], "misconfigured");
    assert_eq!(health["url"], healthy().url.as_str());
    assert_eq!(
        health["problems"],
        json!(["`GITLAB_TOKEN_FILE` cannot be read: entity not found"])
    );
}

#[laravel::test(app = with_gitlab_down)]
async fn an_unreachable_gitlab_fails(app: Application) {
    let operator = operator().await;
    let (_, health) = both(&app, &operator, "gitlab_sync.health", &json!({})).await;
    assert_eq!(health["state"], "failing");
    assert!(
        health["problems"][0]
            .as_str()
            .is_some_and(|problem| problem.starts_with("GitLab cannot be reached")),
        "{health}"
    );
}

async fn unit(parent: &OrgUnit, name: &str) -> OrgUnit {
    create!(OrgUnit {
        parent_id: Some(parent.id),
        kind_id: parent.kind_id,
        name: name
    })
    .await
    .expect("unit")
}

fn teams(structure: &Value) -> Vec<(String, Value)> {
    structure["teams"]
        .as_array()
        .expect("teams")
        .iter()
        .map(|team| {
            (
                team["group"]["full_path"].as_str().unwrap_or_default().to_owned(),
                team["unit_id"].clone(),
            )
        })
        .collect()
}

#[laravel::test(app = with_healthy_gitlab)]
async fn groups_map_to_department_teams_and_projects_req_grd_10_1_199f(app: Application) {
    let operator = operator().await;
    let root = admission::root().await;
    let department = unit(&root, "IT").await;
    let web = unit(&department, "Web").await;
    let (status, structure) = both(&app, &operator, "gitlab_sync.structure", &json!({})).await;
    assert_eq!(status, 200);
    assert_eq!(structure["department"]["group"]["full_path"], "ulb/it");
    assert_eq!(
        teams(&structure),
        vec![
            ("ulb/it/data".to_owned(), Value::Null),
            ("ulb/it/web".to_owned(), Value::Null)
        ]
    );
    assert_eq!(
        structure["teams"][1]["projects"][1]["path_with_namespace"],
        "ulb/it/web/tools/cli"
    );
    assert_eq!(
        structure["problems"],
        json!(["project ulb/it/handbook belongs to no team"])
    );

    let store = |unit: u64, group: u64| json!({ "org_unit_id": unit, "group_id": group });
    let (status, body) = doors::rest(&app, &operator, command("gitlab_sync.links.store"), &store(web.id, 11)).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("link the department to the root group first"))
    );
    let (status, body) = doors::rest(
        &app,
        &operator,
        command("gitlab_sync.links.store"),
        &store(department.id, 10),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        (body["group_path"].as_str(), body["level"].as_str()),
        (Some("ulb/it"), Some("department"))
    );
    let department_link = body["id"].clone();
    let (status, body) = doors::tool(&app, &operator, command("gitlab_sync.links.store"), &store(web.id, 11)).await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(
        (body["group_path"].as_str(), body["level"].as_str()),
        (Some("ulb/it/web"), Some("team"))
    );
    let web_link = body["id"].clone();

    let (_, structure) = both(&app, &operator, "gitlab_sync.structure", &json!({})).await;
    assert_eq!(structure["department"]["unit_id"], department.id);
    assert_eq!(teams(&structure)[1], ("ulb/it/web".to_owned(), json!(web.id)));

    let destroy = command("gitlab_sync.links.destroy");
    let (status, body) = doors::rest(&app, &operator, destroy, &json!({ "link_id": department_link })).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("remove the links of the teams first"))
    );
    let (status, body) = doors::tool(&app, &operator, destroy, &json!({ "link_id": web_link })).await;
    assert_eq!((status, body), (200, json!({ "id": web_link, "deleted": true })));
    assert_eq!(
        doors::rest(&app, &operator, destroy, &json!({ "link_id": department_link }))
            .await
            .0,
        200
    );
    assert_eq!(GitLabGroupLink::query().get().await.expect("links").len(), 0);
}

#[laravel::test(app = with_healthy_gitlab)]
async fn links_follow_the_organisation(app: Application) {
    let operator = operator().await;
    let root = admission::root().await;
    let department = unit(&root, "IT").await;
    let other = unit(&root, "Benutzung").await;
    let store = command("gitlab_sync.links.store");
    let input = |unit: u64, group: u64| json!({ "org_unit_id": unit, "group_id": group });
    assert_eq!(
        doors::rest(&app, &operator, store, &input(department.id, 10)).await.0,
        201
    );
    for (unit, group, status, message) in [
        (other.id, 11, 422, "is not below the department's unit"),
        (department.id, 12, 422, "is already linked"),
        (other.id, 10, 422, "GitLab group 10 is already linked"),
        (
            other.id,
            13,
            422,
            "neither the root group nor one of its direct subgroups",
        ),
        (999_999_999, 11, 404, ""),
    ] {
        let (rest, body) = doors::rest(&app, &operator, store, &input(unit, group)).await;
        let (mcp, _) = doors::tool(&app, &operator, store, &input(unit, group)).await;
        assert_eq!((rest, mcp), (status, status), "{unit} -> {group}: {body}");
        assert!(body["message"].as_str().unwrap_or_default().contains(message), "{body}");
    }
    assert_eq!(
        doors::rest(
            &app,
            &operator,
            command("gitlab_sync.links.destroy"),
            &json!({ "link_id": 999_999_999 })
        )
        .await
        .0,
        404
    );
}

#[laravel::test(app = with_gitlab_down)]
async fn links_need_gitlab_to_answer(app: Application) {
    let operator = operator().await;
    let root = admission::root().await;
    let input = json!({ "org_unit_id": root.id, "group_id": 10 });
    let (status, body) = doors::rest(&app, &operator, command("gitlab_sync.links.store"), &input).await;
    assert_eq!(status, 502, "{body}");
    assert_eq!(GitLabGroupLink::query().get().await.expect("links").len(), 0);
}

#[laravel::test(app = with_healthy_gitlab)]
async fn without_the_key_every_command_is_refused(app: Application) {
    let root = admission::root().await;
    let link = create!(GitLabGroupLink {
        org_unit_id: root.id,
        group_id: 10_u64,
        group_path: "ulb/it",
        level: "department"
    })
    .await
    .expect("link");
    // A lead of the root holds every key that is not root-only, not this one.
    for user in [admission::member().await, admission::lead().await] {
        for (name, input) in [
            ("gitlab_sync.health", json!({})),
            ("gitlab_sync.structure", json!({})),
            (
                "gitlab_sync.links.store",
                json!({ "org_unit_id": root.id, "group_id": 11 }),
            ),
            ("gitlab_sync.links.destroy", json!({ "link_id": link.id })),
        ] {
            assert_eq!(both(&app, &user, name, &input).await.0, 403, "{name}");
        }
    }
    assert_eq!(GitLabGroupLink::query().get().await.expect("links").len(), 1);
}

/// The transport's debug form names the instance and never the token, so
/// a `{:?}` in a log or a panic does not leak it.
#[test]
fn the_transport_shows_its_instance_but_never_its_token() {
    let token = test_token();
    let shown = format!(
        "{:?}",
        app::bundles::gitlab_sync::transport::Http::new("https://gitlab.example.org", &token)
    );
    assert_eq!(shown, "Http { base: \"https://gitlab.example.org\", .. }");
    assert!(!shown.contains(token.as_str()));
}
