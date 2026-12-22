//! The personal data check in zone V3 (CLS-02.8): accepting its proposal
//! raises the class to V3 and ends the proposal; a V3 artefact, also one in
//! a V3 space, gets none; an artefact without a class row gets one.

use app::bundles::requirements::{create_classed, update};
use app::references::classes::{Asked, view};
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

use super::{clear_v3, join, run, unit};

const MAIL: &str = "Rückfragen an anna.beispiel@example.org.";

#[laravel::test]
async fn accepting_the_proposal_raises_the_class_to_v3(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    clear_v3(&lead, &root, &team).await;
    let space = create!(Space {
        team_id: team.id,
        name: "Discovery",
        class: "V2"
    })
    .await
    .unwrap();
    let sections = json!([{ "key": "1", "heading": "Ziel", "text": MAIL }]);
    let created = create_classed(lead.id, space.id, "Akte", &sections, &Asked::default())
        .await
        .unwrap();
    assert_eq!(created.class.class, "V2", "a proposal never changes the class");
    let proposal = created.class.proposal.clone().expect("a mail address proposes V3");
    assert_eq!(proposal.class, "V3");
    assert!(proposal.acceptable, "zone V3 admits V3 and a requirement carries it");
    let accepted = run(
        "references.class.update",
        &lead,
        json!({ "reference": format!("REQ-{}", created.id), "class": "V3" }),
        false,
    )
    .await
    .unwrap();
    assert_eq!(accepted["class"]["class"], "V3");
    assert!(accepted["class"]["proposal"].is_null(), "{accepted}");
    // A V3 artefact gets no proposal on its next save either.
    let next =
        json!([{ "key": "1", "heading": "Ziel", "text": "anna.beispiel@example.org, IBAN DE89370400440532013000" }]);
    let saved = update(lead.id, created.id, 1, "Akte", &next).await.unwrap();
    assert_eq!(saved.class.class, "V3");
    assert!(saved.class.proposal.is_none());
    // Accepting ended the proposal itself, not only its display: set back
    // to V2 (the default, no four eyes), nothing is proposed until a save.
    let back = run(
        "references.class.update",
        &lead,
        json!({ "reference": format!("REQ-{}", created.id), "class": "V2" }),
        false,
    )
    .await
    .unwrap();
    assert_eq!(back["class"]["class"], "V2");
    assert!(back["class"]["proposal"].is_null(), "{back}");
}

#[laravel::test]
async fn a_v3_space_proposes_nothing_and_a_row_less_artefact_gets_a_proposal(_app: Application) {
    let root = unit(None, "directorate").await;
    let team = unit(Some(&root), "team").await;
    let lead = join(&team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, team.id)
        .await
        .unwrap();
    clear_v3(&lead, &root, &team).await;
    let secret = create!(Space {
        team_id: team.id,
        name: "Amt",
        class: "V3"
    })
    .await
    .unwrap();
    let sections = json!([{ "key": "1", "heading": "Ziel", "text": MAIL }]);
    let inside = create_classed(lead.id, secret.id, "Akte", &sections, &Asked::default())
        .await
        .unwrap();
    assert_eq!(inside.class.class, "V3");
    assert!(inside.class.proposal.is_none(), "V3 already: nothing to propose");
    // A requirement stored before classes existed has no class row: its
    // next save stores the proposal on a new V2 row.
    let other_team = unit(Some(&root), "team-2").await;
    let other_lead = join(&other_team).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, other_lead.id, other_team.id)
        .await
        .unwrap();
    let open = create!(Space {
        team_id: other_team.id,
        name: "Discovery",
        class: "V2"
    })
    .await
    .unwrap();
    let plain = json!([{ "key": "1", "heading": "Ziel", "text": "Titel merken." }]);
    let legacy = create_classed(other_lead.id, open.id, "Altakte", &plain, &Asked::default())
        .await
        .unwrap();
    laravel::db::query!("DELETE FROM artifact_classes WHERE artifact_prefix = 'REQ' AND artifact_number = {legacy.id}")
        .statement()
        .await
        .unwrap();
    let saved = update(other_lead.id, legacy.id, 1, "Altakte", &sections).await.unwrap();
    assert_eq!(saved.class.class, "V2");
    assert_eq!(saved.class.default_class, "V2");
    assert_eq!(
        saved.class.proposal.map(|proposal| proposal.kinds),
        Some(vec!["mail".to_owned()])
    );
    assert_eq!(view("REQ", legacy.id).await.unwrap().class, "V2");
}
