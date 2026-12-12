//! `cargo xtask night-culprit`: the search for the pull request that broke
//! the nightly mutation run (`crate::culprit`, okf/ops/ci.md).

pub const USAGE: &str = "<plan <run-id> | bisect <plan.json> | issue <result.json>>";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    match crate::culprit::run(args)? {
        Some(line) => crate::print(&format!("{line}\n")),
        None => Ok(()),
    }
}
