//! `cargo xtask workflow-tokens [dir]`: GitHub App tokens in the workflows
//! are scoped and out of reach of build-time code (`crate::workflow_tokens`,
//! issue #593).

use std::path::Path;

use crate::workflow_tokens;

pub const USAGE: &str = "[.github/workflows]";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let dir = Path::new(args.first().map_or(".github/workflows", String::as_str));
    let problems = workflow_tokens::check_dir(dir);
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}
