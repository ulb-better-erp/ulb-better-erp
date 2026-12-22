use std::fmt::Write as _;
use std::path::Path;

fn main() {
    println!("cargo::rerun-if-changed=database/migrations");
    println!("cargo::rerun-if-changed=database/schema");
    changelog();
    embed_dir("bi/semantic", ".yaml", "bi_semantic.rs", "SEMANTIC_MODELS");
    embed_dir("bi/dashboards", ".json", "bi_dashboards.rs", "DASHBOARD_FILES");
    embed_dir(
        "bi/demo-dashboards",
        ".json",
        "bi_demo_dashboards.rs",
        "DEMO_DASHBOARD_FILES",
    );
}

/// Embeds every `*<suffix>` file below `dir` (in subdirectories as
/// `sub/file`) as `pub const <name>: &[(file,
/// text)]` in `OUT_DIR/<out>`, sorted by file name: the scratch image has no
/// files to read, and a new file needs no hand-kept list (BI semantic
/// layer, #411).
fn embed_dir(dir: &str, suffix: &str, out: &str, name: &str) {
    println!("cargo::rerun-if-changed={dir}");
    let root = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let root = Path::new(&root);
    // Every file below `dir` at any depth, as `sub/file`: a file nested too
    // deep is embedded too, so the checks of its bundle refuse it instead of
    // the build leaving it out unseen.
    let mut files = Vec::new();
    list(&root.join(dir), "", &mut files);
    files.retain(|file| file.ends_with(suffix));
    files.sort();
    let mut text = format!("pub const {name}: &[(&str, &str)] = &[\n");
    for file in &files {
        let path = root.join(dir).join(file);
        let _ = writeln!(text, "    ({file:?}, include_str!({:?})),", path.display().to_string());
    }
    text.push_str("];\n");
    let target = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join(out);
    std::fs::write(target, text).expect("write embedded files");
}

/// Embeds `CHANGELOG.md`, `VERSION` and the fragments of `changes/` for the
/// view "Änderungen" (#175, okf/architecture/changelog.md): the scratch
/// image has no files to read, and the text always matches the code.
fn changelog() {
    for path in ["CHANGELOG.md", "VERSION", "changes"] {
        println!("cargo::rerun-if-changed={path}");
    }
    let root = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let root = Path::new(&root);
    let include = |path: &Path| format!("include_str!({:?})", path.display().to_string());
    let optional = |name: &str| {
        let path = root.join(name);
        if path.is_file() {
            format!("Some({})", include(&path))
        } else {
            "None".to_owned()
        }
    };
    let mut fragments: Vec<String> = std::fs::read_dir(root.join("changes"))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.ends_with(".md") && name != "README.md")
                .collect()
        })
        .unwrap_or_default();
    fragments.sort();
    let mut out = String::new();
    let _ = writeln!(out, "pub const CHANGELOG: Option<&str> = {};", optional("CHANGELOG.md"));
    let _ = writeln!(out, "pub const VERSION: Option<&str> = {};", optional("VERSION"));
    out.push_str("pub const FRAGMENTS: &[(&str, &str)] = &[\n");
    for name in &fragments {
        let _ = writeln!(out, "    ({name:?}, {}),", include(&root.join("changes").join(name)));
    }
    out.push_str("];\n");
    let target = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("changelog_sources.rs");
    std::fs::write(target, out).expect("write changelog_sources.rs");
}

/// Appends the files below `dir` to `found`, each as `prefix` + its path.
fn list(dir: &Path, prefix: &str, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok) {
        let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
        // A link is never followed, so a loop of links cannot recurse forever.
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            list(&entry.path(), &format!("{path}/"), found);
        } else {
            found.push(path);
        }
    }
}
