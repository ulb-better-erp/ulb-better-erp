//! Demo set `service-catalog`: three services of Team 1.1.1 in different
//! phases and visibilities, created and filled through the same functions as
//! the commands by the team's lead. The phase of an older service is set
//! directly (its decision points lie before the demo); each demo service
//! fills every field its phase needs. Decision points are approved by the
//! role Leitung, named by DACI (#91); the idea "Digitalisierung auf Abruf"
//! waits ready for decision point 1, which the lead of Abteilung 1.1 may
//! approve (the team's lead wrote it). Fernleihe has health metrics (SVC-11)
//! that holders of `service_catalog.health` show on request. The team
//! takes service ideas from the portal (SLC-09.3); Discovery-Suche's project
//! is the team's space (SLC-09.5).

use serde_json::{Map, Value, json};
use ulb_bundle_service_catalog::phase::Phase;

use ulb_bundle_approvals::{Method, Part};

use super::{KEY, PREFIX, Service, ServiceFeedbackRequest, ServiceHealth, create, ready};
use crate::bundles::approvals::{ApprovalRule, create as add_rule, set_method};
use crate::identity::demo::ADMIN;
use crate::identity::demo::account;
use crate::org::unit_by_ref;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};
use crate::roles::{LEAD, Role};
use laravel::time::ToSpan as _;

/// The team that looks after the demo services, and its lead.
const TEAM: (&str, &str) = ("Team 1.1.1", "ben.schulz@example.org");
/// A member of the team, asked for feedback.
const COLLEAGUE: &str = "clara.hoffmann@example.org";

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-identity", "core-org", "core-roles", "core-spaces"],
        description: "Service catalog: Fernleihe (in operation, public), Discovery-Suche (design, local), \
            Digitalisierung auf Abruf (idea, private, ready for decision point 1), all of Team 1.1.1; role Leitung \
            approves decision points (DACI); health metrics of Fernleihe; the team's open idea intake; Discovery-Suche's project is the team's space",
        seed: seed_services,
    }
}

fn fernleihe() -> Value {
    json!({
        "visibilityLevel": "öffentlich",
        "name": "Fernleihe",
        "shortDescription": "Bücher und Aufsätze aus anderen Bibliotheken bestellen.",
        "mediumDescription": "Was die ULB nicht besitzt, kommt über die Fernleihe aus anderen Bibliotheken.",
        "longDescription": "Bestellung im Katalog, Lieferung an die Ausleihtheke oder als Kopie.",
        "webInfo": "Seite Fernleihe im Webauftritt der ULB",
        "families": ["Literaturversorgung"],
        "groups": ["Ausleihe"],
        "keywords": ["Fernleihe", "Bestellung", "Aufsatz"],
        "features": "Bücher bestellen, Aufsatzkopien bestellen, Bestellstatus verfolgen.",
        "variants": "Buch, Aufsatzkopie, Eilbestellung.",
        "targetGroups": ["Studierende", "Forschende", "Lehrende"],
        "requesters": "Alle mit Bibliotheksausweis.",
        "provider": "ULB",
        "maintainer": ["Team 1.1.1"],
        "deploymentTime": "Bücher in ein bis zwei Wochen, Kopien in drei Tagen.",
        "accessPoint": "Katalog der ULB, Ausleihtheke",
        "operatingHours": "24/7",
        "supportHours": "Mo-Fr 9-16 Uhr",
        "contactOrganizations": ["Ausleihe"],
        "contactPeople": ["Fernleihstelle"],
        "quality": "Lieferung nach den Regeln des Leihverkehrs.",
        "serviceLevel": "Service Level Statement Fernleihe",
        "price": "1,50 Euro je Bestellung",
        "requirements": "Gültiger Bibliotheksausweis.",
        "regulations": "Leihverkehrsordnung, Benutzungsordnung der ULB."
    })
}

fn discovery() -> Value {
    json!({
        "visibilityLevel": "lokal",
        "name": "Discovery-Suche",
        "shortDescription": "Eine Suche über Katalog, Aufsätze und Datenbanken.",
        "mediumDescription": "Ein Suchschlitz für alle Bestände der ULB statt vieler einzelner Kataloge.",
        "families": ["Recherche"],
        "groups": ["Kataloge"],
        "keywords": ["Suche", "Katalog", "Discovery"],
        "features": "Suchen, filtern, merken und bestellen in einer Oberfläche.",
        "targetGroups": ["Studierende", "Forschende"],
        "requesters": "Alle Mitglieder der Universität.",
        "maintainer": ["Team 1.1.1"]
    })
}

/// An operated service whose end is announced (SLC-01.9): it holds what
/// every decision point needed, like Fernleihe.
fn microfilm() -> Value {
    let mut values = fernleihe();
    let overrides = json!({
        "name": "Mikrofilm-Lesegeräte",
        "shortDescription": "Mikrofilme und Mikrofiches im Lesesaal lesen und scannen.",
        "mediumDescription": "Die Lesegeräte werden abgelöst; die Bestände kommen in die Digitalisierung.",
        "longDescription": "Lesegeräte mit Scanfunktion im Lesesaal, Ausgabe der Filme an der Theke.",
        "webInfo": "Seite Mikroformen im Webauftritt der ULB",
        "families": ["Literaturversorgung"],
        "keywords": ["Mikrofilm", "Mikrofiche", "Lesegerät"],
        "features": "Filme lesen, Seiten scannen und als PDF speichern.",
        "variants": "Mikrofilm, Mikrofiche.",
        "deploymentTime": "Sofort im Lesesaal.",
        "accessPoint": "Lesesaal der ULB",
        "operatingHours": "Öffnungszeiten des Lesesaals",
        "serviceLevel": "Service Level Statement Mikroformen",
        "price": "kostenlos",
        "regulations": "Benutzungsordnung der ULB."
    });
    if let (Some(values), Some(overrides)) = (values.as_object_mut(), overrides.as_object()) {
        values.extend(overrides.clone());
    }
    values
}

/// An operated service that is out of service (SLC-01.9).
fn card_catalogue() -> Value {
    let mut values = microfilm();
    let overrides = json!({
        "name": "Zettelkatalog",
        "shortDescription": "Der alte Zettelkatalog im Lesesaal.",
        "mediumDescription": "Die Karten sind im Katalog erfasst; der Zettelkatalog ist außer Betrieb.",
        "longDescription": "Bis 1985 erworbene Bestände, heute vollständig im Online-Katalog.",
        "webInfo": "Seite Alte Kataloge im Webauftritt der ULB",
        "keywords": ["Zettelkatalog", "Karten", "Altbestand"],
        "features": "Karten nachschlagen.",
        "variants": "Autorenkatalog, Sachkatalog.",
        "serviceLevel": "Service Level Statement Alte Kataloge"
    });
    if let (Some(values), Some(overrides)) = (values.as_object_mut(), overrides.as_object()) {
        values.extend(overrides.clone());
    }
    values
}

fn digitisation() -> Value {
    json!({
        "name": "Digitalisierung auf Abruf",
        "shortDescription": "Gemeinfreie Bücher auf Wunsch digitalisieren.",
        "mediumDescription": "Wer ein gemeinfreies Buch der ULB digital braucht, bestellt den Scan.",
        "targetGroups": ["Forschende", "Gäste"]
    })
}

/// Health metrics of Fernleihe: one indicator off target.
fn fernleihe_health() -> Value {
    json!([
        { "key": "availability", "label": "Verfügbarkeit", "value": 99.7, "unit": "%", "target": 99.5 },
        { "key": "delivery_days", "label": "Lieferzeit Bücher", "value": 9, "unit": "Tage", "target": 10,
          "direction": "lower" },
        { "key": "open_incidents", "label": "Offene Störungen", "value": 3, "target": 2, "direction": "lower" },
        { "key": "requests_month", "label": "Bestellungen im Monat", "value": 1840 }
    ])
}

fn object(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// Role Leitung approves every service's decision points, named by DACI.
async fn decision_rule() -> laravel::Result<()> {
    let admin = account(ADMIN).await?;
    let lead = Role::first_where(Role::name.eq(LEAD))
        .await?
        .ok_or_else(|| laravel::abort_with(500, "demo role Leitung is missing"))?;
    let exists = ApprovalRule::query()
        .filter(ApprovalRule::role_id.eq(lead.id))
        .get()
        .await?
        .iter()
        .any(|rule| rule.artifact_type.as_deref() == Some(PREFIX) && rule.space_id.is_none());
    if !exists {
        add_rule(admin.id, lead.id, Some(PREFIX), None, Part::Approve).await?;
    }
    set_method(admin.id, PREFIX, Method::Daci.key()).await?;
    Ok(())
}

/// The demo service named like `values`, created and moved to `phase` if it
/// is missing; Fernleihe gets its health metrics if it has none.
async fn seed_one(lead: u64, team: u64, values: &Map<String, Value>, phase: Phase) -> laravel::Result<()> {
    let name = values.get("name").and_then(Value::as_str).unwrap_or_default();
    let existing = Service::query()
        .get()
        .await?
        .into_iter()
        .find(|row| row.field_values.0.get("name").and_then(Value::as_str) == Some(name))
        .map(|row| row.id);
    let id = match existing {
        Some(id) => id,
        None => {
            let id = create(lead, team, values, None).await?.summary.id;
            if phase == Phase::Idea {
                ready(lead, id).await?;
            } else {
                let key = phase.key();
                laravel::db::query!("UPDATE services SET phase = {key} WHERE id = {id}")
                    .statement()
                    .await?;
            }
            id
        }
    };
    if name == "Fernleihe"
        && ServiceHealth::first_where(ServiceHealth::service_id.eq(id))
            .await?
            .is_none()
    {
        super::health::record(lead, id, &fernleihe_health()).await?;
    }
    Ok(())
}

fn seed_services(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        decision_rule().await?;
        let (team, lead) = TEAM;
        let lead = account(lead).await?;
        let team = unit_by_ref(team)
            .await?
            .map_err(|problem| laravel::abort_with(500, problem))?;
        for (values, phase) in [
            (fernleihe(), Phase::Operate),
            (discovery(), Phase::Design),
            (digitisation(), Phase::Idea),
            (microfilm(), Phase::Operate),
            (card_catalogue(), Phase::Operate),
        ] {
            seed_one(lead.id, team.id, &object(values), phase).await?;
        }
        // Until SLC-08 builds the steps, the demo sets the end directly.
        for (name, retirement) in [("Mikrofilm-Lesegeräte", "announced"), ("Zettelkatalog", "retired")] {
            laravel::db::query!(
                "UPDATE services SET retirement = {retirement}
                  WHERE phase = 'operate' AND retirement IS NULL AND field_values->>'name' = {name}"
            )
            .statement()
            .await?;
        }
        // The team takes service ideas from anyone in the library (SLC-09.3).
        super::ideas::set_intake(lead.id, team.id, "Ideen für Team 1.1.1", true).await?;
        // Discovery-Suche, in design, is the project of the team's space (SLC-09.5).
        let space = crate::spaces::demo_space("Katalogdienste").await?;
        let discovery = Service::query()
            .get()
            .await?
            .into_iter()
            .find(|row| super::text(&row.field_values.0, "name") == "Discovery-Suche")
            .ok_or_else(|| laravel::abort_with(500, "the demo service Discovery-Suche is missing"))?;
        super::project::set(lead.id, discovery.id, Some(space.id)).await?;
        ask_feedback(lead.id).await
    })
}

/// The product owner of Digitalisierung auf Abruf, an idea, asks a
/// colleague for feedback, who answers (SLC-09.10, SLC-09.11).
fn ask_feedback(lead: u64) -> DemoFuture<'static> {
    Box::pin(async move {
        let idea = Service::query()
            .get()
            .await?
            .into_iter()
            .find(|row| super::text(&row.field_values.0, "name") == "Digitalisierung auf Abruf")
            .ok_or_else(|| laravel::abort_with(500, "the demo idea is missing"))?;
        if ServiceFeedbackRequest::first_where(ServiceFeedbackRequest::service_id.eq(idea.id))
            .await?
            .is_some()
        {
            return Ok(());
        }
        let colleague = account(COLLEAGUE).await?;
        let due = laravel::now()
            .checked_add(14.days())
            .map_err(|error| laravel::abort_with(500, error.to_string()))?
            .strftime("%Y-%m-%d")
            .to_string();
        super::feedback::ask(
            lead,
            idea.id,
            "Würden Sie den Dienst in Ihrem Team nutzen?",
            &due,
            &[colleague.id],
        )
        .await?;
        if let Some(question) = super::feedback::mine(colleague.id).await?.first() {
            super::feedback::answer(colleague.id, question.feedback_id, "Ja, für die Fernleihe-Scans.").await?;
        }
        Ok(())
    })
}
