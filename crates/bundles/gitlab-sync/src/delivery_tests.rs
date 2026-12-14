use serde_json::json;

use super::*;
use crate::recorded::{Recorded, block_on};

fn recorded() -> Recorded {
    Recorded::load("delivery")
}

#[test]
fn requests_are_built_as_gitlab_documents_them() {
    assert_eq!(
        related_merge_requests(101, 7).page(1).key(),
        "GET /api/v4/projects/101/issues/7/related_merge_requests?per_page=100&page=1"
    );
    assert_eq!(
        latest_pipeline(101, 3).key(),
        "GET /api/v4/projects/101/merge_requests/3/pipelines?per_page=1"
    );
    assert_eq!(
        environments(101).page(1).key(),
        "GET /api/v4/projects/101/environments?per_page=100&page=1"
    );
}

#[test]
fn a_work_items_merge_requests_come_with_their_latest_pipeline() {
    let gitlab = recorded();
    let linked = block_on(merge_requests_of(&gitlab, 101, 7)).expect("linked");
    let shown: Vec<(u64, u64, &str, Option<&str>)> = linked
        .iter()
        .map(|link| {
            (
                link.merge_request.project_id,
                link.merge_request.iid,
                link.merge_request.state.as_str(),
                link.pipeline.as_ref().map(|pipeline| pipeline.status.as_str()),
            )
        })
        .collect();
    assert_eq!(
        shown,
        vec![(101, 3, "opened", Some("running")), (102, 2, "merged", None)],
        "ordered by project and number; a merge request in another project too"
    );
    assert_eq!(
        linked[0].pipeline.as_ref().map(|pipeline| pipeline.web_url.as_str()),
        Some("https://git.example.test/ulb/it/web/portal/-/pipelines/8801")
    );
    assert_eq!(linked[0].merge_request.source_branch, "feature/Export-Batch");
    assert_eq!(block_on(merge_requests_of(&gitlab, 101, 8)), Ok(Vec::new()));
    // A pipeline the token may not read costs only the pipeline.
    let partly = block_on(merge_requests_of(&gitlab, 101, 9)).expect("linked");
    assert_eq!(partly.len(), 1);
    assert_eq!(partly[0].merge_request.iid, 4);
    assert_eq!(partly[0].pipeline, None);
    assert_eq!(
        block_on(merge_requests_of(&gitlab, 101, 404)),
        Err(Failure::NotFound(
            "/projects/101/issues/404/related_merge_requests".to_owned()
        ))
    );
}

#[test]
fn every_environment_of_the_project_is_read() {
    let found = block_on(environments_of(&recorded(), 101)).expect("environments");
    let names: Vec<(&str, &str, Option<&str>)> = found
        .iter()
        .map(|environment| {
            (
                environment.name.as_str(),
                environment.state.as_str(),
                environment.tier.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        names,
        vec![
            ("production", "available", Some("production")),
            ("review/feature-export-batch", "available", Some("development")),
            ("review/old-branch", "stopped", Some("development")),
            ("staging", "available", Some("staging")),
        ]
    );
    assert_eq!(found[2].external_url, None);
}

#[test]
fn a_review_app_is_named_after_its_branchs_slug() {
    assert_eq!(ref_slug("feature/Export-Batch"), "feature-export-batch");
    assert_eq!(ref_slug("--Fix__ä--"), "fix");
    assert_eq!(ref_slug(&"a".repeat(70)).len(), 63);
    assert_eq!(
        ref_slug(&format!("{}-b", "a".repeat(62))),
        "a".repeat(62),
        "cut, then trimmed"
    );
    assert_eq!(ref_slug("main"), "main");
    assert_eq!(review_app_name("feature/Export-Batch"), "review/feature-export-batch");
}

// req: GRD-08.2
#[test]
fn a_merge_requests_text_names_issues_of_its_project() {
    assert_eq!(mentioned_issues("Closes #7, relates to #12 and #7."), vec![7, 12]);
    assert_eq!(mentioned_issues("#3\n#4"), vec![3, 4]);
    for none in [
        "",
        "no reference",
        "group/project#7",
        "a#7",
        "!7",
        "#",
        "#x7",
        "#7a",
        "#7_",
        "#0",
        "&#7",
        "#99999999999999999999999",
    ] {
        assert_eq!(mentioned_issues(none), Vec::<u64>::new(), "{none}");
    }
    let many = (1..=30).map(|n| format!("#{n}")).collect::<Vec<_>>().join(" ");
    assert_eq!(mentioned_issues(&many).len(), MAX_MENTIONS);
}

#[test]
fn webhooks_say_what_to_refresh() {
    let merge_request = json!({
        "object_kind": "merge_request",
        "project": { "id": 101 },
        "object_attributes": { "iid": 3, "title": "Export (#7)", "description": "Closes #9" },
    });
    assert_eq!(
        read_hook("Merge Request Hook", &merge_request),
        Hook::MergeRequest {
            project: 101,
            iid: 3,
            mentions: vec![7, 9]
        }
    );
    let bare = json!({ "project": { "id": 101 }, "object_attributes": { "iid": 3 } });
    assert_eq!(
        read_hook("Merge Request Hook", &bare),
        Hook::MergeRequest {
            project: 101,
            iid: 3,
            mentions: Vec::new()
        }
    );
    let pipeline = json!({ "project": { "id": 101 }, "merge_request": { "iid": 3 } });
    assert_eq!(
        read_hook("Pipeline Hook", &pipeline),
        Hook::Pipeline {
            project: 101,
            merge_request: Some(3)
        }
    );
    let branch = json!({ "project": { "id": 101 }, "merge_request": null });
    assert_eq!(
        read_hook("Pipeline Hook", &branch),
        Hook::Pipeline {
            project: 101,
            merge_request: None
        }
    );
    assert_eq!(
        read_hook("Deployment Hook", &json!({ "project": { "id": 101 } })),
        Hook::Deployment { project: 101 }
    );
}

#[test]
fn other_or_broken_webhooks_are_ignored() {
    let project = json!({ "project": { "id": 101 } });
    for (event, body) in [
        ("Push Hook", project.clone()),
        ("Issue Hook", project.clone()),
        ("Merge Request Hook", project.clone()),
        ("Merge Request Hook", json!({ "object_attributes": { "iid": 3 } })),
        ("Pipeline Hook", json!({ "project": { "id": "101" } })),
        ("Deployment Hook", json!([])),
        ("", project),
    ] {
        assert_eq!(read_hook(event, &body), Hook::Ignored, "{event} {body}");
    }
}

#[test]
fn only_the_same_token_matches() {
    assert!(token_matches("s3cret-token", "s3cret-token"));
    for wrong in ["", "s3cret-toke", "s3cret-tokeN", "s3cret-token ", "x3cret-token"] {
        assert!(!token_matches("s3cret-token", wrong), "{wrong}");
    }
    assert!(!token_matches("", "x"));
}
