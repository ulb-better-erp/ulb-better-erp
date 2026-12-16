//! `cargo xtask bi-pipeline-samples`: writes random valid pipelines in
//! canonical form, so CI can check that `ruff format` leaves every one
//! unchanged (#420, PIPE-07: the node editor and an IDE's formatter agree).

use std::fs;
use std::path::Path;

use ulb_pipeline::{self as pipeline, sample};

pub const USAGE: &str = "<count> <out-dir>";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let usage = || vec![format!("usage: cargo xtask bi-pipeline-samples {USAGE}")];
    let [count, out] = args else { return Err(usage()) };
    let count: u64 = count.parse().map_err(|_| usage())?;
    fs::create_dir_all(out).map_err(|error| vec![format!("{out}: {error}")])?;
    for seed in 0..count {
        let spec = sample::sample(seed);
        let path = Path::new(out).join(format!("{}_{seed}.py", spec.key));
        fs::write(&path, pipeline::write(&spec)).map_err(|error| vec![format!("{}: {error}", path.display())])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_one_file_per_seed_and_refuses_bad_arguments() {
        let out = std::env::temp_dir().join(format!("xtask-bi-samples-{}", std::process::id()));
        let _ = fs::remove_dir_all(&out);
        assert_eq!(run(&["3".to_owned(), out.display().to_string()]), Ok(()));
        assert_eq!(fs::read_dir(&out).unwrap().count(), 3);
        let usage = Err(vec![format!("usage: cargo xtask bi-pipeline-samples {USAGE}")]);
        assert_eq!(run(&["x".to_owned(), out.display().to_string()]), usage);
        assert_eq!(run(&[]), usage);
    }
}
