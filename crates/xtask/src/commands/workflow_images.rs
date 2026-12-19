//! `cargo xtask workflow-images [dir]`: container images and release files
//! in the workflows are attested, and no build code shares a job with the
//! OIDC token (`crate::workflow_images`, issue #594).

use std::path::Path;

use crate::workflow_images;

pub const USAGE: &str = "[.github/workflows]";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let dir = Path::new(args.first().map_or(".github/workflows", String::as_str));
    let problems = workflow_images::check_dir(dir);
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}
