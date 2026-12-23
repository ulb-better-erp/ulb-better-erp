//! A pipeline source bound to the command its path names (#604, P15).
//!
//! A source's `api` must fit exactly one `GET` command of the registry, and
//! that command must declare [`SourceOf`]. What the declaration says the
//! answer carries decides the source's class with the declared services:
//!
//! * [`Carries::Service`]: the data of the one catalog service the path
//!   names (the command's `ServiceAnswer`, group `Data`); that service must
//!   be among the node's services, so its class is counted.
//! * [`Carries::Class`]: rows of a fixed class; the source and everything
//!   downstream is never below it, whatever its services say ([`floor`]).
//!
//! The pipeline crate stays pure: these checks run in the app, when a file
//! is checked or saved and when a stored version is read again.

use serde_json::{Map, Value};
use ulb_bundle_bi_platform::pipeline::{Kind, Node, Spec};
use ulb_bundle_software_catalog::meta::Governs;
use ulb_core::InformationClass;

use crate::outbox::connections::answers::service_answers;
use crate::registry::{Carries, Command, Method, SourceOf};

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

/// The class a source node's own data is never below: the class its
/// path's command declares with [`Carries::Class`]. `None` for any other
/// node, also one whose path is not bound (refused by [`path_problems`]).
#[must_use]
pub fn floor(node: &Node) -> Option<InformationClass> {
    let Kind::Source { api, .. } = &node.kind else {
        return None;
    };
    match declared(api) {
        Ok((
            SourceOf {
                carries: Carries::Class(floor),
                ..
            },
            _,
        )) => Some(*floor),
        _ => None,
    }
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
