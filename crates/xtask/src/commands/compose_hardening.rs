//! `cargo xtask compose-hardening`: every service of every Compose file, in
//! all profiles, is hardened; no privileges, no host namespaces or devices,
//! only allowed read-only binds (okf/ops/docker.md, #597).

use crate::{compose, read_file};

pub const USAGE: &str = "<project-dir> <config.json> [config.json ...]";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let [project_dir, configs @ ..] = args else {
        return Err(vec![format!("usage: cargo xtask compose-hardening {USAGE}")]);
    };
    if configs.is_empty() {
        return Err(vec![format!("usage: cargo xtask compose-hardening {USAGE}")]);
    }
    let mut problems = Vec::new();
    for path in configs {
        let config: serde_json::Value =
            serde_json::from_str(&read_file(path)?).map_err(|error| vec![format!("{path}: {error}")])?;
        problems.extend(
            compose::hardening::check(&config, project_dir)
                .into_iter()
                .map(|finding| format!("{path}: {finding}")),
        );
    }
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(name: &str, content: &str) -> String {
        let path = std::env::temp_dir().join(format!("xtask-hardening-{name}-{}", std::process::id()));
        std::fs::write(&path, content).unwrap();
        path.to_string_lossy().into_owned()
    }

    const FINE: &str = r#"{"services": {"app": {"cap_drop": ["ALL"], "security_opt": ["no-new-privileges:true"],
        "volumes": [{"type": "bind", "source": "/repo/deploy/legal", "target": "/run/ulb-legal", "read_only": true}]}}}"#;

    #[test]
    fn usage_needs_a_project_dir_and_a_config() {
        let usage = Err(vec![format!("usage: cargo xtask compose-hardening {USAGE}")]);
        assert_eq!(run(&[]), usage);
        assert_eq!(run(&["/repo".to_owned()]), usage);
    }

    #[test]
    fn a_fine_config_passes() {
        let fine = write("fine", FINE);
        assert_eq!(run(&["/repo".to_owned(), fine.clone()]), Ok(()));
        assert_eq!(run(&["/repo/".to_owned(), fine.clone(), fine]), Ok(()));
    }

    #[test]
    fn findings_name_their_config() {
        let fine = write("fine-2", FINE);
        let privileged = write(
            "privileged",
            r#"{"services": {"db": {"privileged": true, "cap_drop": ["ALL"], "security_opt": ["no-new-privileges:true"]}}}"#,
        );
        assert_eq!(
            run(&["/repo".to_owned(), fine, privileged.clone()]),
            Err(vec![format!("{privileged}: service `db` is privileged")])
        );
        let empty = write("empty", "{}");
        assert_eq!(
            run(&["/repo".to_owned(), empty.clone()]),
            Err(vec![format!("{empty}: config has no `services`")])
        );
    }

    #[test]
    fn unreadable_or_broken_json_fails() {
        let broken = write("broken", "not json");
        let problems = run(&["/repo".to_owned(), broken.clone()]).unwrap_err();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with(&format!("{broken}: ")), "{problems:?}");
        let missing = format!("{broken}-missing");
        let problems = run(&["/repo".to_owned(), missing.clone()]).unwrap_err();
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with(&format!("{missing}: ")), "{problems:?}");
    }
}
