use super::*;

fn file(path: &str, text: &str) -> (String, String) {
    (path.to_owned(), text.to_owned())
}

const ROOT: &str = "---\nokf_version: \"0.3\"\ntitle: Bundle\ndescription: All of it.\nlicense: MIT\n---\n\n# Overview\n\n* [Web](https://example.org/) - x\n";

fn page(front: &str, body: &str) -> String {
    format!("---\ntype: Policy\ntitle: Page\ndescription: d\n{front}---\n\n{body}")
}

/// Problems of `okf/a/page.md` with `front` and `body`, next to a valid
/// root and the files `okf/a/other.md` and `okf/b/c.md`.
fn problems(front: &str, body: &str) -> Vec<String> {
    let files = vec![
        file("okf/index.md", ROOT),
        file("okf/a/page.md", &page(front, body)),
        file("okf/a/other.md", &page("", "")),
        file("okf/b/c.md", &page("", "")),
    ];
    check(&files)
}

fn one(front: &str, body: &str, expected: &str) {
    let found = problems(front, body);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with(&format!("okf/a/page.md: {expected}")), "{found:?}");
}

#[test]
fn a_full_valid_concept_passes() {
    let front = "tags: [a, b]\nstatus: deprecated\nsuperseded_by: other.md\nresource: /b/c.md\n\
        generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:00:00Z }\n\
        verified:\n  - { by: \"human:peter\", at: \"2026-12-09T08:00:00+01:00\" }\n  - { by: \"process:ci\", at: 2026-12-09 }\n\
        stale_after: \"2027-01-01\"\n\
        usage_window: { from: 2026-12-01, to: 2026-12-31T23:59:59.5Z }\n\
        sources:\n  - id: s\n    resource: ../b/c.md\n    author: \"team:se\"\n    usage_count: 3\n    last_modified: 2026-12-01\n  \
        - resource: owner message in the project thread\n  - resource: https://example.org/x\n\
        date: 2026-12-15T02:30\nx-ulb-own: 1\n";
    let body = "See [other](other.md), [c](../b/c.md#part), [root](/b/c.md), [dir](../b/), [web](https://x.y).[^s]\n\n\
        `[code](missing.md)` and\n```\n[fenced](missing.md) [^nope]\n```\n~~~\n[tilde](missing.md)\n~~~\n\n[^s]: Source\n";
    assert_eq!(problems(front, body), Vec::<String>::new());
}

#[test]
fn front_matter_must_be_a_yaml_mapping() {
    one("description: a: b\n", "", "front matter is no YAML");
    one("title: Again\n", "", "front matter is no YAML");
    let files = vec![
        file("okf/index.md", ROOT),
        file("okf/x.md", "no front matter"),
        file("okf/y.md", "---\n- a list\n---\n"),
        file("okf/z.md", "---\ntype: T\n"),
        file("okf/w.md", "---\ntype: T\ntitle: t\ndescription: d\n---"),
    ];
    let found = check(&files);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[0].starts_with("okf/x.md: must start with a front matter block"));
    assert!(found[1].starts_with("okf/y.md: front matter is no YAML mapping"));
    assert!(found[2].starts_with("okf/z.md: front matter is not closed"));
}

#[test]
fn the_root_declares_the_pinned_version_title_and_description() {
    let check_root = |text: &str| check(&[file("okf/index.md", text)]);
    assert_eq!(check_root(ROOT), Vec::<String>::new());
    let old = check_root("---\nokf_version: \"0.2\"\n---\n");
    assert_eq!(old.len(), 3, "{old:?}");
    assert!(old[0].contains("okf_version is \"0.2\""));
    assert!(old[1].contains("no title"));
    assert!(old[2].contains("no description"));
    let unquoted = check_root("---\nokf_version: 0.3\ntitle: t\ndescription: d\nowner: me\n---\n");
    assert_eq!(unquoted.len(), 2, "{unquoted:?}");
    assert!(unquoted[0].contains("key owner is not in OKF"));
    assert!(unquoted[1].contains("needs okf_version: \"0.3\", quoted"));
    assert_eq!(check_root("# no front matter\n").len(), 1);
}

#[test]
fn reserved_files_below_the_root_have_no_front_matter() {
    let files = vec![
        file("okf/index.md", ROOT),
        file("okf/a/index.md", "---\ntype: T\n---\n"),
        file("okf/a/log.md", "---\n---\n"),
        file("okf/b/index.md", "# B\n\n[broken](nothing.md)\n"),
        file("okf/b/log.md", "# Log\n"),
        file("okf/.hidden/x.md", "nothing"),
        file("okf/a/image.png", "binary"),
        file("README.md", "outside"),
    ];
    let found = check(&files);
    assert_eq!(
        found,
        [
            "okf/a/index.md: index.md below the bundle root has no front matter (OKF 0.3 §8, §9)",
            "okf/a/log.md: log.md below the bundle root has no front matter (OKF 0.3 §8, §9)",
        ]
    );
}

#[test]
fn a_concept_needs_a_type_and_only_known_keys() {
    let files = vec![
        file("okf/index.md", ROOT),
        file("okf/t.md", "---\ntitle: t\nowner: me\n---\n"),
        file("okf/u.md", "---\ntype: \" \"\n---\n"),
    ];
    let found = check(&files);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[0].starts_with("okf/t.md: key owner is not in OKF 0.3; name it x-ulb-owner"));
    assert!(found[1].starts_with("okf/t.md: front matter has no type"));
    assert!(found[2].starts_with("okf/u.md: front matter has no type"));
    for (key, _) in EXTENSIONS {
        assert_eq!(problems(&format!("{key}: v\n"), ""), Vec::<String>::new(), "{key}");
    }
}

#[test]
fn tags_are_a_list_of_strings() {
    one("tags: a, b\n", "", "tags is a YAML list");
    one("tags: [a, [b]]\n", "", "tags is a YAML list");
    assert_eq!(problems("tags:\n", ""), Vec::<String>::new());
}

#[test]
fn status_has_three_values_and_superseded_by_needs_deprecated() {
    one("status: verbatim\n", "", "status is draft, stable or deprecated");
    one("status: 1\n", "", "status is draft, stable or deprecated");
    one(
        "status: stable\nsuperseded_by: other.md\n",
        "",
        "superseded_by needs status: deprecated",
    );
    assert_eq!(problems("status: draft\n", ""), Vec::<String>::new());
}

#[test]
fn generated_and_verified_name_an_actor_and_a_time() {
    one("generated: claude\n", "", "generated is a mapping");
    one("generated: { at: 2026-12-08 }\n", "", "generated.by is an actor");
    one("generated: { by: claude code/x }\n", "", "generated.by is an actor");
    one("generated: { by: claude }\n", "", "generated.by is an actor");
    one("generated: { by: /x }\n", "", "generated.by is an actor");
    one("generated: { by: \"Human:x\" }\n", "", "generated.by is an actor");
    one("generated: { by: \"human:\" }\n", "", "generated.by is an actor");
    one("generated: { by: \":x\" }\n", "", "generated.by is an actor");
    one(
        "generated: { by: a/b, at: 2026-12-08T17:00 }\n",
        "",
        "generated.at is an RFC 3339",
    );
    one(
        "verified: { by: \"human:p\" }\n",
        "",
        "each verified event needs by and at",
    );
    one("verified: [x]\n", "", "each verified event needs by and at");
    one("verified: { at: 2026-12-08 }\n", "", "verified.by is an actor");
    one(
        "verified: { by: \"human:p\", at: yesterday }\n",
        "",
        "verified.at is an RFC 3339",
    );
    assert_eq!(
        problems(
            "generated: { by: \"human:p\" }\nverified: { by: a/b, at: 2026-12-08 }\n",
            ""
        ),
        Vec::<String>::new()
    );
}

#[test]
fn timestamps_follow_rfc_3339() {
    for good in [
        "2026-06-30",
        "2026-06-30T14:00:00Z",
        "2026-06-30t14:00:00z",
        "2026-06-30T14:00:00.123+02:00",
        "2026-06-30T14:00:00-05:30",
    ] {
        assert!(is_timestamp(good), "{good}");
    }
    for bad in [
        "",
        "2026-6-30",
        "2026-06-30 ",
        "2026-06-30T14:00",
        "2026-06-30T14:00:00",
        "2026-06-30T14:00:00+0200",
        "2026-06-30X14:00:00Z",
        "2026-06-30T14-00-00Z",
        "2026-06-30T14:00:00.Y",
        "20260-6-30",
        "2026-06-30T14:00:0äZ",
    ] {
        assert!(!is_timestamp(bad), "{bad}");
    }
    one("stale_after: 2026\n", "", "stale_after is an RFC 3339");
    one("usage_window: 2026\n", "", "usage_window is a mapping");
    one(
        "usage_window: { from: 2026-12-01 }\n",
        "",
        "usage_window.to is an RFC 3339",
    );
}

#[test]
fn sources_need_a_resource_unique_ids_and_valid_signals() {
    one("sources: x\n", "", "sources is a YAML list");
    one(
        "sources:\n  - id: a\n    title: no resource\n",
        "",
        "source a has no resource",
    );
    one(
        "sources:\n  - title: blank\n    resource: \" \"\n",
        "",
        "source ? has no resource",
    );
    one(
        "sources:\n  - { id: a, resource: other.md }\n  - { id: a, resource: other.md }\n",
        "",
        "source id a is not unique",
    );
    one(
        "sources:\n  - { resource: other.md, author: nobody }\n",
        "",
        "sources.author is an actor",
    );
    one(
        "sources:\n  - { resource: other.md, last_modified: soon }\n",
        "",
        "sources.last_modified is an RFC 3339",
    );
    one(
        "sources:\n  - { resource: other.md, usage_count: 3 }\n",
        "",
        "source ? has usage_count but no usage_window",
    );
    one(
        "sources:\n  - { resource: other.md, usage_window: x }\n",
        "",
        "sources.usage_window is a mapping",
    );
    assert_eq!(
        problems(
            "sources:\n  - { resource: other.md, usage_count: 3, usage_window: { from: 2026-12-01, to: 2026-12-02 } }\n",
            ""
        ),
        Vec::<String>::new()
    );
    assert_eq!(problems("sources:\n", ""), Vec::<String>::new());
}

#[test]
fn paths_resolve_from_the_files_directory_or_the_root() {
    one(
        "resource: b/c.md\n",
        "",
        "b/c.md resolves to okf/a/b/c.md, which does not exist",
    );
    one(
        "sources:\n  - resource: uploads/x.md\n",
        "",
        "uploads/x.md resolves to okf/a/uploads/x.md",
    );
    one(
        "resource: ../../outside.md\n",
        "",
        "../../outside.md points outside the bundle",
    );
    one(
        "status: deprecated\nsuperseded_by: /a/gone.md\n",
        "",
        "/a/gone.md resolves to okf/a/gone.md",
    );
    one("computation: q.sql\n", "", "q.sql resolves");
    one("executor: { resource: run.md }\n", "", "run.md resolves");
    one("attester: { resource: ./check.py }\n", "", "./check.py resolves");
    let fine = "resource: \"https://example.org/a b\"\nsources:\n  - resource: mailto:x@y.z\n  - resource: a scope descriptor\n  - resource: ./other.md\n";
    assert_eq!(problems(fine, ""), Vec::<String>::new());
}

#[test]
fn links_and_footnotes_in_the_body_resolve() {
    one("", "[gone](gone.md)\n", "link gone.md resolves to okf/a/gone.md");
    one("", "[up](../../x.md)\n", "link ../../x.md points outside the bundle");
    one("", "[root form](/c.md) text\n", "link /c.md resolves to okf/c.md");
    one("", "text[^nope]\n", "footnote [^nope] has no sources entry");
    assert_eq!(
        problems("", "[a](#local) [b](other.md \"title\") [unclosed](x\n"),
        Vec::<String>::new()
    );
    let fenced = "```rust\n[a](gone.md)\n~~~\n[b](gone.md)\n```\n[c](after.md)\n";
    one("", fenced, "link after.md resolves to okf/a/after.md");
    one("", "[empty scheme](:gone.md)\n", "link :gone.md resolves");
    one("", "[odd scheme](x_y:gone.md)\n", "link x_y:gone.md resolves");
}

#[test]
fn helpers() {
    assert_eq!(normalize("a/./b/../c"), Some("a/c".to_owned()));
    assert_eq!(normalize("a/../.."), None);
    assert_eq!(strip_code_spans("a `b` c"), "a   c");
    assert_eq!(link_targets("[a](b) [c](d e) [f](g"), ["b", "d"]);
    assert_eq!(footnote_labels("x[^a] [^b]: y [^c"), ["a", "b"]);
    assert!(shape("12-3", "dd-d"));
    assert!(!shape("12-3", "ddd"));
    assert!(!shape("1x-3", "dd-d"));
}
