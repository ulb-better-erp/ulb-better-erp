//! A pipeline source bound to the command its path names (#604, P15).
//!
//! A source's `api` must fit exactly one `GET` command of the registry, and
//! that command must declare [`SourceOf`]. What the declaration says the
//! answer carries decides the source's class with the declared services:
//!
//! * [`Carries::Service`]: the catalog entry of the one service the path
//!   names (the command's `ServiceAnswer`, group `Data`); that service must
//!   be among the node's services, so its data class is counted, and the
//!   entry's class is the source's floor.
//! * [`Carries::Class`]: rows of a fixed class, the source's floor.
//!
//! The source and everything downstream is never below its floor, whatever
//! its services say ([`Floors`]).
//!
//! The pipeline crate stays pure: these checks run in the app, when a file
//! is checked or saved and when a stored version is read again.

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use ulb_bundle_bi_platform::pipeline::{Kind, Node, Spec};
use ulb_bundle_software_catalog::meta::Governs;
use ulb_core::InformationClass;
use ulb_core::org::OrgTree;
use ulb_core::org::roles::Actor;
use ulb_core::zone::data_access as access;

use crate::bundles::software_catalog::data_class::{self, class_of_group};
use crate::outbox::connections::answers::service_answers;
use crate::registry::{Carries, Command, Method, SourceOf};
use crate::zones::ZONE;

/// The path parameters of `path` when it fits `template` segment by
/// segment (`{name}` takes one non-empty segment), else `None`.
fn fits(template: &str, path: &str) -> Option<Map<String, Value>> {
    let wanted: Vec<&str> = template.split('/').collect();
    let given: Vec<&str> = path.split('/').collect();
    if wanted.len() != given.len() {
        return None;
    }
    let mut params = Map::new();
    for (want, give) in wanted.into_iter().zip(given) {
        match want.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) {
            Some(name) if !give.is_empty() => {
                params.insert(name.to_owned(), Value::String(give.to_owned()));
            }
            Some(_) => return None,
            None if want == give => {}
            None => return None,
        }
    }
    Some(params)
}

/// The declared source command `api` names, with its path parameters; the
/// problem when no `GET` command, several, or an undeclared one fits.
fn declared(api: &str) -> Result<(&'static SourceOf, Map<String, Value>), String> {
    let fitting: Vec<(&'static Command, Map<String, Value>)> = crate::registry::commands()
        .into_iter()
        .filter(|command| command.method == Method::Get)
        .filter_map(|command| fits(command.path, api).map(|params| (command, params)))
        .collect();
    let [(command, params)] = <[_; 1]>::try_from(fitting)
        .map_err(|_| format!("api `{api}` names no source of the platform: one GET command declared as a source"))?;
    inventory::iter::<SourceOf>
        .into_iter()
        .find(|source| source.command == command.name)
        .map(|source| (source, params))
        .ok_or_else(|| format!("api `{api}` names no source of the platform: one GET command declared as a source"))
}

/// The service a [`Carries::Service`] command's answer belongs to, by its
/// `ServiceAnswer` of group `Data`.
fn bound_service(command: &str, params: &Map<String, Value>) -> Option<String> {
    service_answers()
        .into_iter()
        .find(|answer| answer.command == command && answer.group == Governs::Data)
        .and_then(|answer| (answer.service)(params))
}

/// The problems of the source paths of `spec` that need no database: a
/// path that names no declared source, or one whose service the node does
/// not declare.
#[must_use]
pub fn path_problems(spec: &Spec) -> Vec<String> {
    let mut problems = Vec::new();
    for node in &spec.nodes {
        let Kind::Source { api, services } = &node.kind else {
            continue;
        };
        match declared(api) {
            Err(problem) => problems.push(format!("source `{}`: {problem}", node.name)),
            Ok((source, params)) => {
                if source.carries == Carries::Service {
                    match bound_service(source.command, &params) {
                        Some(service) if services.contains(&service) => {}
                        Some(service) => problems.push(format!(
                            "source `{}`: api `{api}` loads the data of `{service}`, which the node does not name in services",
                            node.name
                        )),
                        None => problems.push(format!(
                            "source `{}`: api `{api}` names no catalog service",
                            node.name
                        )),
                    }
                }
            }
        }
    }
    problems
}

/// The class each source path's answer is never below, by `api`: the
/// class a [`Carries::Class`] command declares, or the class of the
/// catalog entry a [`Carries::Service`] command answers with (its fields,
/// owner and relations). A class this zone does not admit counts as V4,
/// which no pipeline processes. A path bound to nothing has none; it is
/// refused by [`path_problems`].
#[derive(Debug, Default)]
pub struct Floors(BTreeMap<String, InformationClass>);

impl Floors {
    /// The floors of every source path of `specs`.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn of(specs: &[Spec]) -> laravel::Result<Self> {
        let mut floors = BTreeMap::new();
        for node in specs.iter().flat_map(|spec| &spec.nodes) {
            let Kind::Source { api, .. } = &node.kind else {
                continue;
            };
            if floors.contains_key(api) {
                continue;
            }
            let Ok((source, params)) = declared(api) else {
                continue;
            };
            let class = match source.carries {
                Carries::Class(class) => class,
                Carries::Service => match bound_service(source.command, &params) {
                    Some(service) => class_of_group(&service, Governs::Entry).await?,
                    None => continue,
                },
            };
            let class = Some(class)
                .filter(|class| ZONE.admits(*class))
                .unwrap_or(InformationClass::V4);
            floors.insert(api.clone(), class);
        }
        Ok(Self(floors))
    }

    /// The floor of `node`; `None` for a node that is no bound source.
    #[must_use]
    pub fn of_node(&self, node: &Node) -> Option<InformationClass> {
        match &node.kind {
            Kind::Source { api, .. } => self.0.get(api).copied(),
            _ => None,
        }
    }

    /// The highest floor of a node of `spec`.
    #[must_use]
    pub fn highest(&self, spec: &Spec) -> Option<InformationClass> {
        spec.nodes.iter().filter_map(|node| self.of_node(node)).max()
    }
}

/// Whether `actor` may see what the source nodes of `spec` load: each of
/// their services at least at the node's floor, on the unit owning it.
/// The services at their own class are [`super::visible`]'s part.
///
/// # Errors
///
/// A database error; `500` without an organisation.
pub async fn cleared(actor: &Actor, tree: &OrgTree, spec: &Spec, floors: &Floors) -> laravel::Result<bool> {
    let mut raised = Vec::new();
    for node in &spec.nodes {
        let (Kind::Source { services, .. }, Some(floor)) = (&node.kind, floors.of_node(node)) else {
            continue;
        };
        for service in services {
            let mut source = data_class::source(service, tree).await?;
            source.class = source.class.max(floor);
            raised.push(source);
        }
    }
    Ok(raised.is_empty() || access::may_view(actor, tree, ZONE, &raised))
}

#[cfg(test)]
mod tests {
    use super::fits;

    #[test]
    fn a_path_fits_a_template_segment_by_segment() {
        let params = fits(
            "/api/catalog/{kind}/{namespace}/{name}",
            "/api/catalog/component/default/opac",
        )
        .unwrap();
        assert_eq!(params["kind"], "component");
        assert_eq!(params["name"], "opac");
        assert!(
            fits(
                "/api/catalog/{kind}/{namespace}/{name}",
                "/api/catalog/component/default"
            )
            .is_none()
        );
        assert!(fits("/api/catalog/{kind}/{namespace}/{name}", "/api/catalog/component//opac").is_none());
        assert!(fits("/api/tickets", "/api/tickets/x").is_none());
        assert!(fits("/api/tickets", "/api/ticket").is_none());
        assert!(fits("/api/tickets", "/api/tickets").is_some_and(|params| params.is_empty()));
    }
}
