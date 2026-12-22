//! `cargo xtask image-check`: the container image against `okf/ops/docker.md`.

use crate::{image, read_file};

pub const USAGE: &str = "<inspect.json> [budgets.json]";

fn json(path: &str) -> Result<serde_json::Value, Vec<String>> {
    serde_json::from_str(&read_file(path)?).map_err(|error| vec![format!("{path}: {error}")])
}

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let inspect = args
        .first()
        .ok_or_else(|| vec![format!("usage: cargo xtask image-check {USAGE}")])?;
    let inspect = json(inspect)?;
    let budgets = args.get(1).map_or("budgets.json", String::as_str);
    let budget = image::budget(&json(budgets)?).map_err(|error| vec![error])?;
    if let Some(warning) = image::little_room(&inspect, budget) {
        crate::print(&format!("::warning::{warning}\n"))?;
    }
    let problems = image::check(&inspect, budget);
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(name: &str, content: &str) -> String {
        let path = std::env::temp_dir().join(format!("xtask-image-{name}-{}", std::process::id()));
        std::fs::write(&path, content).unwrap();
        path.to_string_lossy().into_owned()
    }

    const GOOD: &str = r#"[{"Size": 10, "Config": {"User": "65532:65532", "Entrypoint": ["/ulb"],
        "Cmd": ["serve"], "Healthcheck": {"Test": ["CMD", "/ulb", "healthcheck"]}}}]"#;

    #[test]
    fn a_good_image_within_the_budget_passes() {
        let args = [write("good", GOOD), write("budget-ok", r#"{"image_bytes": 10}"#)];
        assert_eq!(run(&args), Ok(()));
    }

    #[test]
    fn findings_and_bad_input_fail() {
        let small = write("budget-small", r#"{"image_bytes": 9}"#);
        let problems = run(&[write("over", GOOD), small]).unwrap_err();
        assert!(problems[0].starts_with("image is 10 bytes, budget 9"), "{problems:?}");
        let bad_budget = write("budget-bad", "{}");
        assert_eq!(run(&[write("good2", GOOD), bad_budget]).unwrap_err().len(), 1);
        let broken = write("broken", "not json");
        assert!(run(std::slice::from_ref(&broken)).unwrap_err()[0].starts_with(&broken));
        assert_eq!(run(&[]).unwrap_err(), vec![format!("usage: cargo xtask image-check {USAGE}")]);
    }
}
