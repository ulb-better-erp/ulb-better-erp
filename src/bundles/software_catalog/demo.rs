//! Demo set `software-catalog`: two domains of an invented library with
//! their systems, components, APIs and resources
//! (`ulb_bundle_software_catalog::DEMO`), stored through the same function
//! as every other source. A second source shows an orphan (#337): a
//! retired component whose file is gone from its repository. The main
//! file stands for the `catalog-info.yaml` of the demo project of Team
//! 1.1.1 (the project gitlab-sync's demo uses), so its entities can be
//! changed by merge request (#339); without a GitLab the change waits in
//! the outbox. Loaded only by `demo:seed`.

use ulb_bundle_software_catalog::gitlab::annotate;
use ulb_bundle_software_catalog::{DEMO, Entity, read_file};

use super::sync::{FILE_GONE, MISSING, READ, SourceRow, put_source};
use super::{KEY, store_source};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

/// The demo project of Team 1.1.1 that holds the demo file.
pub const PROJECT: u64 = 9101;

/// The source of the demo entities: that project.
pub const SOURCE: &str = "gitlab:9101";

/// Path and address of that project.
const PROJECT_PATH: &str = "ulb-demo/katalogdienste/katalog";
const PROJECT_URL: &str = "https://gitlab.example.test/ulb-demo/katalogdienste/katalog";

/// The source of the orphaned demo entity.
pub const ORPHAN_SOURCE: &str = "demo:altsystem";

/// A retired component whose `catalog-info.yaml` is gone.
const ORPHAN: &str = "apiVersion: backstage.io/v1alpha1
kind: Component
metadata:
  name: altkatalog
  title: Alter Katalog
  description: Der Vorgänger des OPAC, abgeschaltet; seine Beschreibung ist aus dem Repository entfernt.
spec:
  type: website
  lifecycle: deprecated
  owner: katalogdienste
  system: katalogsuche
";

fn demo_row<'a>(source: &'a str, path: &'a str, state: &'a str, problem: Option<&'a str>) -> SourceRow<'a> {
    SourceRow {
        source,
        project: None,
        unit: None,
        path,
        web_url: None,
        state,
        blob: None,
        problem,
        refused: &[],
        conflicts: &[],
    }
}

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-org", "core-identity"],
        description: "A software catalog of two domains with systems, components, APIs and resources; the OPAC \
            with owning team and stakeholders",
        seed: seed_catalog,
    }
}

fn seed_catalog(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        let mut entities = entities_of(DEMO).map_err(|message| laravel::abort_with(500, message))?;
        for entity in &mut entities {
            annotate(entity, PROJECT_URL);
        }
        store_source(SOURCE, &entities).await?;
        let team = crate::org::unit_by_ref("Team 1.1.1")
            .await?
            .map_err(|problem| laravel::abort_with(500, problem))?;
        put_source(&SourceRow {
            project: Some(PROJECT),
            unit: Some(team.id),
            web_url: Some(PROJECT_URL),
            ..demo_row(SOURCE, PROJECT_PATH, READ, None)
        })
        .await?;
        let orphan = entities_of(ORPHAN).map_err(|message| laravel::abort_with(500, message))?;
        store_source(ORPHAN_SOURCE, &orphan).await?;
        put_source(&demo_row(ORPHAN_SOURCE, "demo/altkatalog", MISSING, Some(FILE_GONE))).await?;
        seed_meta().await?;
        seed_change().await?;
        seed_docs().await
    })
}

/// The OPAC's docs (#340) as if read from the demo project: the folder's
/// file list and every blob, so the docs show without a GitLab.
async fn seed_docs() -> laravel::Result<()> {
    use std::collections::BTreeMap;
    use ulb_bundle_software_catalog::DEMO_DOCS;
    use ulb_bundle_software_catalog::docs::Files;
    let mut files = Files {
        mkdocs: None,
        blobs: BTreeMap::new(),
    };
    for (index, (path, bytes)) in DEMO_DOCS.iter().enumerate() {
        let blob = format!("de00{index:036x}");
        super::docs::store_blob(&blob, bytes).await?;
        if *path == "mkdocs.yml" {
            files.mkdocs = Some(blob);
        } else {
            files.blobs.insert((*path).to_owned(), blob);
        }
    }
    super::docs::store_files(PROJECT, "", &files).await
}

/// An earlier change of the OPAC whose merge request was merged (#339);
/// once only, so a second run adds nothing.
async fn seed_change() -> laravel::Result<()> {
    use super::change::MERGED;
    use super::models::CatalogChange;
    let reference = "component:default/opac";
    if CatalogChange::first_where(CatalogChange::entity_ref.eq(reference))
        .await?
        .is_some()
    {
        return Ok(());
    }
    let person = crate::identity::demo::account("ben.schulz@example.org").await?;
    laravel::model::create!(CatalogChange {
        entity_ref: reference,
        gitlab_project_id: PROJECT,
        requested_by: person.id,
        edit: laravel::db::Json(serde_json::Map::from_iter([(
            "metadata.description".to_owned(),
            serde_json::Value::String("Der Online-Katalog der Bibliothek.".to_owned()),
        )])),
        branch: Some("catalog/opac-1".to_owned()),
        state: MERGED,
        merge_request_iid: Some(12_u64),
        merge_request_url: Some(format!("{PROJECT_URL}/-/merge_requests/12"))
    })
    .await?;
    Ok(())
}

/// The entities of a catalog file, or a message naming its first problem:
/// the demo set stores nothing rather than half a catalog.
fn entities_of(text: &str) -> Result<Vec<Entity>, String> {
    let read = read_file(text).map_err(|error| format!("demo catalog: {error}"))?;
    match read.problems.first() {
        Some((document, problem)) => Err(format!("demo catalog, document {document}: {problem}")),
        None => Ok(read.entities),
    }
}

#[cfg(test)]
#[path = "demo_tests.rs"]
mod tests;

/// The OPAC's extra information (#338): owned by Team 1.1.1, a person of
/// that team and Team 1.1.2 as stakeholders; a waiting class change of the
/// harvester (CLS-01.7).
async fn seed_meta() -> laravel::Result<()> {
    let unit = |reference: &'static str| async move {
        crate::org::unit_by_ref(reference)
            .await?
            .map_err(|problem| laravel::abort_with(500, problem))
    };
    let owner = unit("Team 1.1.1").await?;
    let operations = unit("Team 1.1.2").await?;
    let person = crate::identity::demo::account("ben.schulz@example.org").await?;
    let input = serde_json::json!({
        "confidentiality_data": "V2",
        "confidentiality_code": "V1",
        "confidentiality_docs": "V1",
        "owning_unit": owner.id,
        "stakeholders": [
            { "person": person.id, "role": "Fachverantwortung" },
            { "unit": operations.id, "role": "Betrieb der Suchindizes" },
        ],
    });
    let definition = super::meta::definition()?;
    let values =
        ulb_bundle_software_catalog::meta::check(&definition, input.as_object().unwrap_or(&serde_json::Map::new()))
            .map_err(|refusals| laravel::abort_with(500, format!("demo meta: {refusals:?}")))?;
    super::meta::store("component:default/opac", &values).await?;
    // CLS-01.7: the harvester's data class going up to V3 waits for a
    // second person of Team 1.1.1 (asked by the OPAC's stakeholder).
    // A request holds classes only.
    let json = serde_json::json!({ "confidentiality_data": "V3", "confidentiality_kpi": "V3" }).to_string();
    let (reference, requester, now) = ("component:default/harvester", person.id, laravel::now().timestamp());
    laravel::db::query!(
        "INSERT INTO catalog_class_requests (entity_ref, field_values, requested_by, created_at, updated_at)
         VALUES ({reference}, CAST({json} AS jsonb), {requester}, {now}, {now})
         ON CONFLICT (entity_ref) DO NOTHING"
    )
    .statement()
    .await?;
    Ok(())
}
