//! The semantic layer at run time (#411, BI-09): the models of
//! `bi/semantic/`, embedded at build time, shown to a person only when the
//! dataset each names is registered and readable to them by
//! [`super::access`] (in full, or as aggregates by the KPI classes,
//! CLS-01.4). They are
//! what the builder and the LLM may ask for (#412-#416); a model of a
//! missing or hidden dataset answers `404` like a missing model.

use std::sync::LazyLock;

use serde::Serialize;
use ulb_bundle_bi_platform::semantic::{self as rules, Model};

use super::BiDataset;
use crate::org::load_tree;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/bi_semantic.rs"));
}

/// The model files of the build: `(file name, text)`.
#[must_use]
pub fn files() -> &'static [(&'static str, &'static str)] {
    embedded::SEMANTIC_MODELS
}

/// Every model file of the build, parsed; a broken file is a build fault
/// that a test reports (`every_semantic_model_of_the_build_reads`).
static MODELS: LazyLock<Vec<Model>> = LazyLock::new(|| {
    files()
        .iter()
        .filter_map(|(file, text)| rules::parse(file, text).ok())
        .collect()
});

/// Every model of the build, whoever asks: for imports by the platform
/// itself (demo and certified dashboards), never for a person's answer.
#[must_use]
pub fn all() -> &'static [Model] {
    &MODELS
}

/// The problems of a layer of `files`: files that do not read, and the
/// rules of the whole layer.
#[must_use]
pub fn problems(files: &[(&str, &str)]) -> Vec<String> {
    let mut models = Vec::new();
    let mut problems = Vec::new();
    for (file, text) in files {
        match rules::parse(file, text) {
            Ok(model) => models.push(model),
            Err(error) => problems.push(error.to_string()),
        }
    }
    problems.extend(rules::layer_problems(&models, None));
    problems
}

/// A field as the builder and the LLM see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldView {
    pub name: String,
    pub description: String,
    pub synonyms: Vec<String>,
    /// For a measure: its aggregate, such as `sum`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aggregate: Option<&'static str>,
}

/// A model as the builder and the LLM see it: no table, no column, no SQL.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelView {
    pub name: String,
    pub description: String,
    pub dataset: String,
    /// The grains of its time column, empty without one.
    pub time_grains: Vec<&'static str>,
    pub dimensions: Vec<FieldView>,
    pub measures: Vec<FieldView>,
}

fn view(model: &Model) -> ModelView {
    ModelView {
        name: model.name.clone(),
        description: model.description.clone(),
        dataset: model.dataset.clone(),
        time_grains: model
            .time
            .iter()
            .flat_map(|time| time.grains.iter().map(|grain| grain.key()))
            .collect(),
        dimensions: model
            .dimensions
            .iter()
            .map(|(name, dimension)| FieldView {
                name: name.clone(),
                description: dimension.description.clone(),
                synonyms: dimension.synonyms.clone(),
                aggregate: None,
            })
            .collect(),
        measures: model
            .measures
            .iter()
            .map(|(name, measure)| FieldView {
                name: name.clone(),
                description: measure.description.clone(),
                synonyms: measure.synonyms.clone(),
                aggregate: Some(measure.aggregate.key()),
            })
            .collect(),
    }
}

/// The models `user_id` may see, by name: their dataset is registered and
/// readable to them, in full or as aggregates only. Never run SQL on a
/// model from here: [`model_with_access`] carries the group minimum.
///
/// # Errors
///
/// A database error.
pub async fn visible_models(user_id: u64) -> laravel::Result<Vec<&'static Model>> {
    Ok(models_with_access(user_id)
        .await?
        .into_iter()
        .map(|(model, _)| model)
        .collect())
}

/// The models `user_id` may read, each with how (CLS-01.4: in full, or as
/// aggregates only).
async fn models_with_access(user_id: u64) -> laravel::Result<Vec<(&'static Model, super::Access)>> {
    let tree = load_tree().await?;
    let actor = crate::roles::actor(user_id).await?;
    let mut shown = Vec::new();
    for model in MODELS.iter() {
        if let Some(dataset) = BiDataset::first_where(BiDataset::key.eq(model.dataset.as_str())).await?
            && let Some(access) = super::access(&actor, &tree, &dataset.sources.0).await?
        {
            shown.push((model, access));
        }
    }
    Ok(shown)
}

/// The model `name` for `user_id`; `404` when it is missing or hidden.
/// Like [`visible_models`], never run SQL on the answer.
///
/// # Errors
///
/// `404`; a database error.
pub async fn model(user_id: u64, name: &str) -> laravel::Result<&'static Model> {
    Ok(model_with_access(user_id, name).await?.0)
}

/// The model `name` for `user_id` and how they may read it; `404` when it
/// is missing or hidden.
///
/// # Errors
///
/// `404`; a database error.
pub async fn model_with_access(user_id: u64, name: &str) -> laravel::Result<(&'static Model, super::Access)> {
    models_with_access(user_id)
        .await?
        .into_iter()
        .find(|(model, _)| model.name == name)
        .ok_or_else(|| laravel::abort(404))
}

/// The views of the models `user_id` may see.
///
/// # Errors
///
/// A database error.
pub async fn index(user_id: u64) -> laravel::Result<Vec<ModelView>> {
    Ok(visible_models(user_id).await?.into_iter().map(view).collect())
}

/// The view of model `name`; `404` when missing or hidden.
///
/// # Errors
///
/// `404`; a database error.
pub async fn show(user_id: u64, name: &str) -> laravel::Result<ModelView> {
    Ok(view(model(user_id, name).await?))
}
