//! Bundle `approvals` (#44; ANF-04, ANF-05): approval rules bind a role to
//! an artifact type and/or a space, whoever wrote a document never
//! approves it, and approvals are a workflow condition. The pure rules are
//! tested in `crates/bundles/approvals/src/rules_tests.rs`; these tests
//! check that the doors apply them with the rights of the caller.

mod doors;

use app::bundles::approvals::{self as approvals, Approval};
use app::bundles::tickets::{Ticket, TicketEntry};
use app::bundles::workflows;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{self, set_switch};
use app::roles::{Role, RoleAssignment};
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::Value;

// Fixture --------------------------------------------------------------------

/// A department with two teams, each with a space; an administrator; the
/// lead of team one (role "Leitung" there: holds `approvals.manage` on the
/// team); the head of the department (role "Leitung" there: holds it on
/// both teams); a plain member of team one; a member of the department
/// without a role (sees the spaces, not the team's persons); a stranger of
/// an isolated institute; and a role "Fachprüfung" owned by team two.
struct Org {
    admin: User,
    lead: User,
    head: User,
    member: User,
    above: User,
    stranger: User,
    space: Space,
    other_space: Space,
    leitung: u64,
    foreign_role: u64,
}

async fn kind(key: &str, isolated: bool, owns_services: bool) -> laravel::Result<OrgUnitKind> {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: owns_services
    })
    .await
}

async fn unit(parent: Option<&OrgUnit>, kind: &OrgUnitKind, name: &str) -> laravel::Result<OrgUnit> {
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
}

async fn join(unit: &OrgUnit) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    Ok(user)
}

async fn org() -> laravel::Result<Org> {
    let top = kind("directorate", false, false).await?;
    let team_kind = kind("team", false, true).await?;
    let root = unit(None, &top, "Organisation").await?;
    let department = unit(Some(&root), &kind("department", false, false).await?, "Department").await?;
    let team = unit(Some(&department), &team_kind, "Team Discovery").await?;
    let other_team = unit(Some(&department), &team_kind, "Team Katalog").await?;
    let institute = unit(Some(&root), &kind("institute", true, false).await?, "Institute").await?;
    let institute_team = unit(Some(&institute), &team_kind, "Institute team").await?;
    let admin = join(&root).await?;
    app::roles::give_root_role(app::roles::ADMINISTRATION, |_| true, admin.id, root.id).await?;
    let lead = join(&team).await?;
    let not_root_only = |entry: &app::roles::PermissionEntry| !entry.root_only;
    app::roles::give_root_role(app::roles::LEAD, not_root_only, lead.id, team.id).await?;
    let head = join(&department).await?;
    app::roles::give_root_role(app::roles::LEAD, not_root_only, head.id, department.id).await?;
    let leitung = Role::first_where(Role::name.eq(app::roles::LEAD))
        .await?
        .or_abort(500)?
        .id;
    let foreign = create!(Role {
        org_unit_id: other_team.id,
        name: "Fachprüfung"
    })
    .await?;
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V2"
    })
    .await?;
    let other_space = create!(Space {
        team_id: other_team.id,
        name: "Katalog",
        class: "V2"
    })
    .await?;
    Ok(Org {
        member: join(&team).await?,
        above: join(&department).await?,
        stranger: join(&institute_team).await?,
        admin,
        lead,
        head,
        space,
        other_space,
        leitung,
        foreign_role: foreign.id,
    })
}

/// A ticket in `space` that `requester` wrote, or a mail request without
/// an account.
async fn ticket(space: &Space, requester: Option<&User>) -> laravel::Result<String> {
    let ticket = create!(Ticket {
        space_id: space.id,
        requester_id: requester.map(|user| user.id),
        requester_email: Some("leser@example.org".to_owned()),
        subject: "Bitte freigeben",
        channel: "mail",
        status: "new"
    })
    .await?;
    Ok(format!("TK-{}", ticket.id))
}

/// `author` writes an answer on ticket `artifact`.
async fn write(artifact: &str, author: &User) -> laravel::Result<()> {
    let number: u64 = artifact.trim_start_matches("TK-").parse().ok().or_abort(500)?;
    create!(TicketEntry {
        ticket_id: number,
        side: "team",
        author_id: Some(author.id),
        body: "Ergänzt.",
        internal: false
    })
    .await?;
    Ok(())
}

async fn call(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let command = registry::command(name).unwrap_or_else(|| panic!("no command {name}"));
    doors::rest(app, user, command, input).await
}

async fn add_rule(app: &Application, user: &User, input: Value) -> (u16, Value) {
    call(app, user, "approvals.rules.store", &input).await
}

async fn approve(app: &Application, user: &User, artifact: &str) -> (u16, Value) {
    call(app, user, "approvals.approve", &json!({ "artifact": artifact })).await
}

async fn show(app: &Application, user: &User, artifact: &str) -> Value {
    let (status, body) = call(app, user, "approvals.show", &json!({ "artifact": artifact })).await;
    assert_eq!(status, 200, "{body}");
    body
}

// Rules ------------------------------------------------------------------------

/// AC 1: a rule binds a role to a type, to a space, or to both.
#[laravel::test]
async fn a_rule_binds_a_role_to_a_type_and_or_a_space_req_anf_05_1_d0fe(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let by_type = json!({ "role_id": org.leitung, "artifact_type": "TK" });
    let by_space = json!({ "role_id": org.leitung, "space": org.space.id });
    let by_both = json!({ "role_id": org.leitung, "artifact_type": "TK", "space": org.space.id });
    let mut ids = Vec::new();
    for input in [&by_type, &by_space, &by_both] {
        let (status, body) = add_rule(&app, &org.admin, input.clone()).await;
        assert_eq!(status, 201, "{input}: {body}");
        assert_eq!(body["role"]["name"], app::roles::LEAD);
        ids.push(body["id"].as_u64().unwrap_or_default());
    }
    let (_, listed) = call(&app, &org.member, "approvals.rules.index", &json!({})).await;
    let rules = listed["rules"].as_array().cloned().unwrap_or_default();
    assert_eq!(rules.len(), 3, "{listed}");
    assert_eq!(rules[0]["artifact_type"], "TK");
    assert_eq!(rules[0]["space"], Value::Null);
    assert_eq!(rules[1]["artifact_type"], Value::Null);
    assert_eq!(rules[1]["space"]["name"], "Discovery");
    assert_eq!(rules[2]["space"]["id"], org.space.id);

    // Neither a type nor a space, a type that names no writers, the same
    // rule twice.
    let refused = [
        (json!({ "role_id": org.leitung }), 422),
        (
            json!({ "role_id": org.leitung, "artifact_type": null, "space": null }),
            422,
        ),
        (json!({ "role_id": org.leitung, "artifact_type": "ORG" }), 422),
        (by_type.clone(), 409),
        (by_both.clone(), 409),
        (json!({ "role_id": 999_999, "artifact_type": "TK" }), 404),
        (json!({ "role_id": org.leitung, "space": 999_999 }), 404),
    ];
    for (input, expected) in refused {
        let (status, body) = add_rule(&app, &org.admin, input.clone()).await;
        assert_eq!(status, expected, "{input}: {body}");
    }

    // Removing a rule removes it from the list.
    let (status, body) = call(
        &app,
        &org.admin,
        "approvals.rules.destroy",
        &json!({ "rule_id": ids[0] }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let (_, listed) = call(&app, &org.member, "approvals.rules.index", &json!({})).await;
    assert_eq!(listed["rules"].as_array().map(Vec::len), Some(2));
    let (status, _) = call(
        &app,
        &org.admin,
        "approvals.rules.destroy",
        &json!({ "rule_id": ids[0] }),
    )
    .await;
    assert_eq!(status, 404);
    Ok(())
}

#[laravel::test]
async fn only_managers_change_rules_where_they_take_effect(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    // The lead of team one holds approvals.manage on its team only.
    let own = json!({ "role_id": org.leitung, "space": org.space.id });
    let (status, body) = add_rule(&app, &org.lead, own.clone()).await;
    assert_eq!(status, 201, "{body}");
    let rule = body["id"].as_u64().unwrap_or_default();
    for input in [
        json!({ "role_id": org.leitung, "artifact_type": "TK" }),
        json!({ "role_id": org.leitung, "space": org.other_space.id }),
    ] {
        assert_eq!(add_rule(&app, &org.lead, input.clone()).await.0, 403, "{input}");
    }
    let mine = json!({ "role_id": org.leitung, "artifact_type": "TK", "space": org.space.id });
    assert_eq!(add_rule(&app, &org.member, mine.clone()).await.0, 403);
    // A stranger does not learn that the space exists.
    assert_eq!(add_rule(&app, &org.stranger, mine.clone()).await.0, 404);
    // A role of team two takes no effect in team one's space, nor for a
    // rule of every space (found in review: documents outside team two
    // could never be approved).
    for input in [
        json!({ "role_id": org.foreign_role, "artifact_type": "TK" }),
        json!({ "role_id": org.foreign_role, "artifact_type": "TK", "space": org.other_space.id }),
    ] {
        let expected = if input.get("space").is_some() { 201 } else { 422 };
        assert_eq!(add_rule(&app, &org.admin, input.clone()).await.0, expected, "{input}");
    }
    let foreign = json!({ "role_id": org.foreign_role, "space": org.space.id });
    let (status, body) = add_rule(&app, &org.admin, foreign).await;
    assert_eq!(status, 422, "{body}");
    // Removing needs the same right as adding.
    let destroy = json!({ "rule_id": rule });
    assert_eq!(
        call(&app, &org.member, "approvals.rules.destroy", &destroy).await.0,
        403
    );
    assert_eq!(
        call(&app, &org.stranger, "approvals.rules.destroy", &destroy).await.0,
        404
    );
    assert_eq!(call(&app, &org.lead, "approvals.rules.destroy", &destroy).await.0, 200);
    // Switched off in the rule's space, the rule cannot be removed there
    // (the switch check finds the space through the rule). The space is
    // not id 1, so a rule answering any fixed space would be caught.
    let (space, role) = if org.space.id == 1 {
        (org.other_space.id, org.foreign_role)
    } else {
        (org.space.id, org.leitung)
    };
    let (status, body) = add_rule(&app, &org.admin, json!({ "role_id": role, "space": space })).await;
    assert_eq!(status, 201, "{body}");
    let spaced = json!({ "rule_id": body["id"] });
    set_switch("approvals", space, false).await?;
    assert_ne!(call(&app, &org.admin, "approvals.rules.destroy", &spaced).await.0, 200);
    set_switch("approvals", space, true).await?;
    assert_eq!(call(&app, &org.admin, "approvals.rules.destroy", &spaced).await.0, 200);
    // A stranger sees no rule of a space they do not see.
    add_rule(&app, &org.admin, own).await;
    let (_, listed) = call(&app, &org.stranger, "approvals.rules.index", &json!({})).await;
    assert_eq!(listed["rules"], json!([]));
    Ok(())
}

// Approving --------------------------------------------------------------------

/// AC 2: whoever wrote a document cannot approve it, also with the role;
/// and who writes after approving loses the approval.
#[laravel::test]
async fn whoever_wrote_a_document_cannot_approve_it(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    add_rule(
        &app,
        &org.admin,
        json!({ "role_id": org.leitung, "artifact_type": "TK" }),
    )
    .await;
    // The lead requested it: a writer.
    let requested = ticket(&org.space, Some(&org.lead)).await?;
    let (status, body) = approve(&app, &org.lead, &requested).await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(body["message"], "whoever wrote a document cannot approve it");
    assert_eq!(show(&app, &org.lead, &requested).await["may_approve"], false);
    // The head answered it: a writer too.
    let answered = ticket(&org.space, None).await?;
    write(&answered, &org.head).await?;
    assert_eq!(approve(&app, &org.head, &answered).await.0, 403);
    // The lead did not write it and approves.
    assert_eq!(show(&app, &org.lead, &answered).await["may_approve"], true);
    let (status, body) = approve(&app, &org.lead, &answered).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["approved"], true);
    assert_eq!(body["rules"][0]["approval"]["approver"]["id"], org.lead.id);
    // The lead writes afterwards: the approval no longer counts.
    write(&answered, &org.lead).await?;
    let after = show(&app, &org.member, &answered).await;
    assert_eq!(after["approved"], false);
    assert_eq!(after["rules"][0]["approval"], Value::Null);
    assert_eq!(approve(&app, &org.lead, &answered).await.0, 403);
    // A requester's ticket the head did not write: the head approves; an
    // approval by an earlier approver who wrote since is replaced.
    let plain = ticket(&org.space, Some(&org.member)).await?;
    assert_eq!(approve(&app, &org.lead, &plain).await.0, 200);
    write(&plain, &org.lead).await?;
    let (status, body) = approve(&app, &org.head, &plain).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["approved"], true);
    assert_eq!(body["rules"][0]["approval"]["approver"]["id"], org.head.id);
    assert_eq!(
        Approval::query()
            .filter(Approval::artifact.eq(plain.as_str()))
            .count()
            .await?,
        1
    );
    Ok(())
}

#[laravel::test]
async fn only_a_holder_of_an_applicable_role_approves_req_anf_04_1_c0f0(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let artifact = ticket(&org.space, None).await?;
    // No rule applies yet.
    let (status, body) = approve(&app, &org.head, &artifact).await;
    assert_eq!(status, 422, "{body}");
    let none = show(&app, &org.member, &artifact).await;
    assert_eq!(
        (none["approvable"].clone(), none["approved"].clone()),
        (json!(true), json!(false))
    );
    // A rule of team one's space: it applies there, not in team two's.
    add_rule(
        &app,
        &org.admin,
        json!({ "role_id": org.leitung, "space": org.space.id }),
    )
    .await;
    let elsewhere = ticket(&org.other_space, None).await?;
    assert_eq!(approve(&app, &org.head, &elsewhere).await.0, 422);
    // A member without the role, a department member without the role,
    // a stranger who does not see the ticket.
    assert_eq!(approve(&app, &org.member, &artifact).await.0, 403);
    assert_eq!(approve(&app, &org.above, &artifact).await.0, 403);
    assert_eq!(approve(&app, &org.stranger, &artifact).await.0, 404);
    // The head holds Leitung on the department, so on team one too.
    let (status, body) = approve(&app, &org.head, &artifact).await;
    assert_eq!((status, &body["approved"]), (200, &json!(true)), "{body}");
    // Nothing left to approve.
    assert_eq!(approve(&app, &org.lead, &artifact).await.0, 409);
    // Two rules apply in team two's space: Leitung, and the role
    // Fachprüfung of team two; each needs its own approval.
    let lead_two = json!({ "role_id": org.leitung, "space": org.other_space.id });
    assert_eq!(add_rule(&app, &org.admin, lead_two).await.0, 201);
    let review = json!({ "role_id": org.foreign_role, "space": org.other_space.id });
    assert_eq!(add_rule(&app, &org.admin, review).await.0, 201);
    let reviewer = User::factory().create().await?;
    let team_two = org.other_space.team_id;
    create!(OrgUnitMember {
        org_unit_id: team_two,
        user_id: reviewer.id
    })
    .await?;
    create!(RoleAssignment {
        role_id: org.foreign_role,
        user_id: reviewer.id,
        org_unit_id: team_two
    })
    .await?;
    let (status, body) = approve(&app, &org.head, &elsewhere).await;
    assert_eq!((status, &body["approved"]), (200, &json!(false)), "{body}");
    let (status, body) = approve(&app, &reviewer, &elsewhere).await;
    assert_eq!((status, &body["approved"]), (200, &json!(true)), "{body}");
    Ok(())
}

/// A type that names no writers cannot be approved: the four-eyes rule
/// could not be kept.
#[laravel::test]
async fn a_document_whose_type_names_no_writers_is_never_approved(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    add_rule(
        &app,
        &org.admin,
        json!({ "role_id": org.leitung, "space": org.space.id }),
    )
    .await;
    let unit = format!("ORG-{}", org.space.team_id);
    let body = show(&app, &org.head, &unit).await;
    assert_eq!(
        (body["approvable"].clone(), body["rules"].clone()),
        (json!(false), json!([]))
    );
    let (status, body) = approve(&app, &org.head, &unit).await;
    assert_eq!(status, 422, "{body}");
    assert!(!approvals::is_approved(&unit, Some(org.space.id)).await?);
    assert!(!approvals::is_approved("nonsense", None).await?);
    Ok(())
}

#[laravel::test]
async fn approvers_are_named_only_to_who_sees_them(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    add_rule(
        &app,
        &org.admin,
        json!({ "role_id": org.leitung, "artifact_type": "TK" }),
    )
    .await;
    let artifact = ticket(&org.space, None).await?;
    assert_eq!(approve(&app, &org.lead, &artifact).await.0, 200);
    let command = registry::command("approvals.show").or_abort(500)?;
    let input = json!({ "artifact": artifact });
    for (viewer, named) in [(&org.lead, true), (&org.member, true), (&org.above, false)] {
        for (status, body) in [
            doors::rest(&app, viewer, command, &input).await,
            doors::tool(&app, viewer, command, &input).await,
        ] {
            assert_eq!(status, 200, "{body}");
            assert_eq!(body["approved"], true);
            let expected = if named { json!(org.lead.id) } else { Value::Null };
            assert_eq!(body["rules"][0]["approval"]["approver"]["id"], expected, "approver");
        }
    }
    Ok(())
}

// Workflows ----------------------------------------------------------------------

/// Draft, review, published; publish needs the approvals.
fn gated() -> Value {
    json!({
        "states": [
            { "key": "draft", "label": "Entwurf", "category": "todo" },
            { "key": "review", "label": "In Prüfung", "category": "in_progress" },
            { "key": "published", "label": "Veröffentlicht", "category": "done" }
        ],
        "initial": "draft",
        "transitions": [
            { "key": "submit", "label": "Zur Prüfung", "from": ["draft"], "to": "review" },
            { "key": "publish", "label": "Veröffentlichen", "from": ["review"], "to": "published",
              "conditions": [{ "type": "hook", "key": "approvals.approved" }] }
        ]
    })
}

fn keys(body: &Value) -> Vec<String> {
    body["transitions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["key"].as_str().map(str::to_owned))
        .collect()
}

async fn transition(app: &Application, user: &User, artifact: &str, key: &str) -> (u16, Value) {
    let input = json!({ "artifact": artifact, "transition": key });
    call(app, user, "workflows.documents.transition", &input).await
}

/// AC 3: approvals are a workflow condition: a transition that needs them
/// is neither shown nor run before every rule has an approval, and not
/// while the bundle is off for the space.
#[laravel::test]
async fn approvals_are_workflow_conditions(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let (status, created) = call(
        &app,
        &org.admin,
        "workflows.store",
        &json!({ "key": "gated", "name": "Mit Freigabe", "definition": gated() }),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    let binding = json!({ "artifact_type": "TK", "workflow_id": created["id"] });
    assert_eq!(
        call(&app, &org.admin, "workflows.bindings.update", &binding).await.0,
        200
    );
    add_rule(
        &app,
        &org.admin,
        json!({ "role_id": org.leitung, "artifact_type": "TK" }),
    )
    .await;
    let artifact = ticket(&org.space, Some(&org.member)).await?;
    assert_eq!(transition(&app, &org.member, &artifact, "submit").await.0, 200);
    let document = json!({ "artifact": artifact });
    let (_, before) = call(&app, &org.member, "workflows.documents.show", &document).await;
    assert_eq!(keys(&before), Vec::<String>::new(), "{before}");
    let (status, body) = transition(&app, &org.lead, &artifact, "publish").await;
    assert_eq!(status, 403, "{body}");
    assert_eq!(
        body["message"],
        "transition `publish` is not allowed: a condition of the workflow does not hold"
    );
    assert_eq!(approve(&app, &org.lead, &artifact).await.0, 200);
    // Approved: everyone who may run transitions sees and runs it.
    let (_, after) = call(&app, &org.member, "workflows.documents.show", &document).await;
    assert_eq!(keys(&after), ["publish"], "{after}");
    // Switched off for the space, the condition does not hold.
    set_switch("approvals", org.space.id, false).await?;
    let (_, off) = call(&app, &org.member, "workflows.documents.show", &document).await;
    assert_eq!(keys(&off), Vec::<String>::new(), "{off}");
    assert_eq!(transition(&app, &org.member, &artifact, "publish").await.0, 403);
    set_switch("approvals", org.space.id, true).await?;
    let (status, body) = transition(&app, &org.member, &artifact, "publish").await;
    assert_eq!((status, &body["state"]["key"]), (200, &json!("published")), "{body}");
    // A definition that names a condition nobody registers is refused.
    let mut unknown = gated();
    unknown["transitions"][1]["conditions"][0]["key"] = json!("no.condition");
    let (status, body) = call(
        &app,
        &org.admin,
        "workflows.store",
        &json!({ "key": "unknown", "name": "Unbekannt", "definition": unknown }),
    )
    .await;
    assert_eq!(status, 422, "{body}");
    Ok(())
}

// Registrations ------------------------------------------------------------------

#[test]
fn every_writer_source_and_condition_is_registered_once_for_a_known_type() {
    assert_eq!(approvals::writer_problems(), Vec::<String>::new());
    assert_eq!(workflows::condition_problems(), Vec::<String>::new());
    assert!(workflows::condition("approvals.approved").is_some());
    assert!(approvals::approvable().contains(&"TK"));
}

// RACI/DACI and the panel (#45) ------------------------------------------------

/// AC 1: every rule names the part of its role's holders; only approving
/// rules gate; the type's method names the parts (RACI unless DACI).
#[laravel::test]
async fn raci_and_daci_name_the_parts_and_only_approvers_gate_req_anf_06_1_561d(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let artifact = ticket(&org.space, None).await?;
    for (role, part) in [(org.leitung, "inform"), (org.foreign_role, "consult")] {
        let space = if role == org.leitung {
            org.space.id
        } else {
            org.other_space.id
        };
        let (status, body) = add_rule(
            &app,
            &org.admin,
            json!({ "role_id": role, "space": space, "part": part }),
        )
        .await;
        assert_eq!((status, &body["part"]), (201, &json!(part)), "{body}");
    }
    // Only watchers: nothing to approve, never approved.
    let watched = show(&app, &org.member, &artifact).await;
    assert_eq!(
        (watched["approved"].clone(), watched["method"].clone()),
        (json!(false), json!("raci"))
    );
    assert_eq!(watched["rules"][0]["letter"], "I", "{watched}");
    assert_eq!(approve(&app, &org.head, &artifact).await.0, 422);
    let gate = json!({ "role_id": org.leitung, "artifact_type": "TK", "part": "approve" });
    assert_eq!(add_rule(&app, &org.admin, gate.clone()).await.0, 201);
    assert_eq!(add_rule(&app, &org.admin, gate).await.0, 409, "each part once");
    let lead_do = json!({ "role_id": org.leitung, "artifact_type": "TK", "space": org.space.id, "part": "do" });
    assert_eq!(add_rule(&app, &org.admin, lead_do).await.0, 201);
    let body = show(&app, &org.member, &artifact).await;
    let letters: Vec<Value> = body["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|rule| rule["letter"].clone())
        .collect();
    assert_eq!(letters, [json!("R"), json!("A"), json!("I")], "ordered by part: {body}");
    // DACI names the same parts differently; who approves is unchanged.
    let daci = json!({ "artifact_type": "TK", "method": "daci" });
    assert_eq!(call(&app, &org.member, "approvals.methods.update", &daci).await.0, 403);
    assert_eq!(call(&app, &org.lead, "approvals.methods.update", &daci).await.0, 403);
    let (status, body) = call(&app, &org.admin, "approvals.methods.update", &daci).await;
    assert_eq!(status, 200, "{body}");
    let body = show(&app, &org.member, &artifact).await;
    assert_eq!(
        (body["method"].clone(), body["rules"][0]["letter"].clone()),
        (json!("daci"), json!("D"))
    );
    let (_, listed) = call(&app, &org.member, "approvals.methods.index", &json!({})).await;
    let tickets: Vec<&Value> = listed["methods"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| entry["artifact_type"] == "TK")
        .collect();
    assert_eq!(
        tickets,
        [&json!({ "artifact_type": "TK", "label": "Ticket", "method": "daci" })],
        "every approvable type is listed; tickets by the method set"
    );
    let (status, body) = approve(&app, &org.lead, &artifact).await;
    assert_eq!((status, &body["approved"]), (200, &json!(true)), "{body}");
    for bad in [
        json!({ "artifact_type": "ORG", "method": "raci" }),
        json!({ "artifact_type": "TK", "method": "rasci" }),
    ] {
        assert_eq!(
            call(&app, &org.admin, "approvals.methods.update", &bad).await.0,
            422,
            "{bad}"
        );
    }
    Ok(())
}

/// AC 2: the panel names, per role, every holder the viewer may see with
/// their state: approved, open, wrote it, or involved without approving.
#[laravel::test]
async fn the_panel_shows_the_state_per_role_and_person(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    add_rule(
        &app,
        &org.admin,
        json!({ "role_id": org.leitung, "artifact_type": "TK" }),
    )
    .await;
    add_rule(
        &app,
        &org.admin,
        json!({ "role_id": org.leitung, "space": org.space.id, "part": "inform" }),
    )
    .await;
    let artifact = ticket(&org.space, Some(&org.head)).await?;
    let states = |body: &Value, index: usize| -> Vec<(u64, String)> {
        body["rules"][index]["holders"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|holder| {
                (
                    holder["person"]["id"].as_u64().unwrap_or_default(),
                    holder["state"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    };
    let mut expected = vec![(org.lead.id, "open".to_owned()), (org.head.id, "wrote".to_owned())];
    expected.sort();
    let before = show(&app, &org.admin, &artifact).await;
    let mut got = states(&before, 0);
    got.sort();
    assert_eq!(got, expected, "{before}");
    assert_eq!(approve(&app, &org.lead, &artifact).await.0, 200);
    let after = show(&app, &org.admin, &artifact).await;
    let mut got = states(&after, 0);
    got.sort();
    expected[0].1 = "approved".to_owned();
    expected.sort();
    assert_eq!(got, expected);
    let mut informed = states(&after, 1);
    informed.sort();
    let mut both = vec![
        (org.lead.id, "involved".to_owned()),
        (org.head.id, "involved".to_owned()),
    ];
    both.sort();
    assert_eq!(informed, both);
    // Another holder of an approved rule has nothing left to give.
    let plain = ticket(&org.space, Some(&org.member)).await?;
    assert_eq!(approve(&app, &org.lead, &plain).await.0, 200);
    let mut got = states(&show(&app, &org.admin, &plain).await, 0);
    got.sort();
    let mut done = vec![(org.lead.id, "approved".to_owned()), (org.head.id, "done".to_owned())];
    done.sort();
    assert_eq!(got, done);
    // The level above sees the states, not the team's persons (RCH-02).
    let above = show(&app, &org.above, &artifact).await;
    assert_eq!(above["rules"][0]["approval"]["approver"], Value::Null);
    let names: Vec<u64> = states(&above, 0).into_iter().map(|(id, _)| id).collect();
    assert!(!names.contains(&org.lead.id), "{above}");
    assert_eq!(
        above["rules"][0]["unnamed"].as_u64().unwrap_or_default() + names.len() as u64,
        2,
        "every holder is named or counted: {above}"
    );
    Ok(())
}

/// Each rule of the panel names its own role, also when several roles take
/// part in one document (a mutant swapping the role match survived #600).
#[laravel::test]
async fn each_rule_of_the_panel_names_its_own_role(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let mut expected = Vec::new();
    for (rule, name) in [
        (
            json!({ "role_id": org.leitung, "artifact_type": "TK", "part": "approve" }),
            app::roles::LEAD,
        ),
        (
            json!({ "role_id": org.foreign_role, "space": org.other_space.id, "part": "consult" }),
            "Fachprüfung",
        ),
    ] {
        let (status, body) = add_rule(&app, &org.admin, rule).await;
        assert_eq!(status, 201, "{body}");
        expected.push((body["id"].as_u64().unwrap_or_default(), json!(name)));
    }
    let artifact = ticket(&org.other_space, None).await?;
    let body = show(&app, &org.admin, &artifact).await;
    let mut named: Vec<(u64, Value)> = body["rules"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|rule| (rule["rule_id"].as_u64().unwrap_or_default(), rule["role"].clone()))
        .collect();
    named.sort_by_key(|(id, _)| *id);
    expected.sort_by_key(|(id, _)| *id);
    assert_eq!(named, expected, "{body}");
    Ok(())
}
