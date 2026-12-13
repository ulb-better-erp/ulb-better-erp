//! `cargo xtask bi-compose`: the BI platform's Compose services keep to
//! their rules (pinned images, secrets as files, away from the platform's
//! database, memory budget; okf/ops/docker.md, #375).

use crate::{compose, read_file};

pub const USAGE: &str = "<config.json> <budgets.json> [Dockerfile ...]";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let [config, budgets, dockerfiles @ ..] = args else {
        return Err(vec![format!("usage: cargo xtask bi-compose {USAGE}")]);
    };
    let parse = |path: &str| -> Result<serde_json::Value, Vec<String>> {
        serde_json::from_str(&read_file(path)?).map_err(|error| vec![format!("{path}: {error}")])
    };
    let budget = compose::bi::budget(&parse(budgets)?).map_err(|problem| vec![problem])?;
    let mut files = Vec::new();
    for path in dockerfiles {
        files.push((path.clone(), read_file(path)?));
    }
    let problems = compose::bi::check(&parse(config)?, budget, &files);
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(name: &str, content: &str) -> String {
        let path = std::env::temp_dir().join(format!("xtask-bi-{name}-{}", std::process::id()));
        std::fs::write(&path, content).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn findings_and_bad_input_fail() {
        let budgets = write("budgets", r#"{"compose_bi_memory_limit_bytes": 100}"#);
        let empty = write("empty", r#"{"services": {}}"#);
        assert_eq!(
            run(&[empty.clone(), budgets.clone()]),
            Err(vec!["no service has the label `ulb.stack: bi`; is compose.bi.yaml in the config?".to_owned()])
        );
        let fine = write(
            "fine",
            r#"{"services": {"bi-db": {"image": "p@sha256:a", "labels": {"ulb.stack": "bi"}, "cap_drop": ["ALL"],
                "security_opt": ["no-new-privileges:true"], "deploy": {"resources": {"limits": {"memory": 10}}}}}}"#,
        );
        assert_eq!(run(&[fine.clone(), budgets]), Ok(()));
        let no_budget = write("no-budget", "{}");
        assert_eq!(
            run(&[fine.clone(), no_budget]).unwrap_err(),
            vec!["budgets.json: `compose_bi_memory_limit_bytes` must be a positive whole number".to_owned()]
        );
        let broken = write("broken", "not json");
        assert!(run(&[broken.clone(), broken.clone()]).unwrap_err()[0].starts_with(&broken));
        assert_eq!(run(&[fine]).unwrap_err(), vec![format!("usage: cargo xtask bi-compose {USAGE}")]);
    }
}
