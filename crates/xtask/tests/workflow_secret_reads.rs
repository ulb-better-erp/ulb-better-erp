//! #598: workflows read secret files inside containers only as a user that may.

use std::fs;
use std::path::Path;

/// #598: a workflow that reads a secret file inside a container does it as
/// a user that may read it. Root may not: the services drop every
/// capability (`cap_drop: [ALL]`, #597), so root lacks `DAC_OVERRIDE`. An
/// owner-only file (0400) is readable for its owner, the app user 65532,
/// alone; a group file for the reader service's own user and groups.
#[test]
fn workflows_read_secret_files_as_a_user_that_may() {
    use ulb_core::secrets::{Access, FILES, access};
    const DIR: &str = "/run/ulb-secrets/";
    let mut wrong = Vec::new();
    for entry in fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows")).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        for (number, line) in text.lines().enumerate() {
            if !line.contains(" exec ") {
                continue;
            }
            let read: Vec<Access> = line
                .match_indices(DIR)
                .filter_map(|(start, _)| {
                    let rest = &line[start + DIR.len()..];
                    FILES
                        .iter()
                        .find(|file| rest.starts_with(**file))
                        .and_then(|file| access(file))
                })
                .collect();
            let as_root = line.contains("--user 0 ") || line.contains("--user root ") || line.contains("-u 0 ");
            let owner_only = read.contains(&Access::Owner) && !line.contains("--user 65532 ");
            if !read.is_empty() && (as_root || owner_only) {
                wrong.push(format!(
                    "{}:{}",
                    path.file_name().unwrap().to_string_lossy(),
                    number + 1
                ));
            }
        }
    }
    assert_eq!(
        wrong,
        Vec::<String>::new(),
        "read an owner-only secret with `exec --user 65532`, never as root"
    );
}
