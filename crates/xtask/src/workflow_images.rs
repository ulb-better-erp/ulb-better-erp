//! Checks of container images and release files in the workflows (issue #594).

use std::path::Path;

/// Findings of one workflow file `name` with the YAML `text`.
#[must_use]
pub fn check(_name: &str, _text: &str) -> Vec<String> {
    vec![]
}

/// Findings of every `*.yml` and `*.yaml` file of `dir`, sorted by name.
#[must_use]
pub fn check_dir(_dir: &Path) -> Vec<String> {
    vec![]
}

#[cfg(test)]
#[path = "workflow_images_tests.rs"]
mod tests;
