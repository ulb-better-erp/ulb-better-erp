use std::collections::BTreeSet;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};
use ulb_bundle_gitlab_sync::api::Failure;

use super::*;
use crate::read_file;
use crate::transport_tests::{Recorded, block_on};

fn set(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().map(|path| (*path).to_owned()).collect()
}

fn json_of(page: &Page) -> Value {
    serde_json::to_value(&page.nodes).unwrap()
}

/// Every key, tag and address of the rendered tree is one the pages allow.
fn assert_allowed(value: &Value) {
    let tags: Vec<Value> = Tag::ALL.iter().map(|tag| serde_json::to_value(tag).unwrap()).collect();
    match value {
        Value::Array(items) => items.iter().for_each(assert_allowed),
        Value::Object(map) => {
            for (key, inner) in map {
                assert!(
                    [
                        "tag", "id", "target", "image", "alt", "children", "kind", "path", "anchor", "url"
                    ]
                    .contains(&key.as_str()),
                    "attribute {key} in {value}"
                );
                if key == "tag" {
                    assert!(tags.contains(inner), "element {inner}");
                }
                if key == "url" {
                    assert!(is_web_url(inner.as_str().unwrap()), "address {inner}");
                }
                assert_allowed(inner);
            }
        }
        _ => {}
    }
}

#[test]
fn every_known_attack_ends_as_text() {
    let attacks = [
        "<script>alert(1)</script>",
        "<img src=x onerror=alert(1)>",
        "<a href=\"javascript:alert(1)\">x</a>",
        "[x](javascript:alert(1))",
        "[x](JAVASCRIPT:alert(1))",
        "[x](data:text/html;base64,PHNjcmlwdD4=)",
        "![x](javascript:alert(1))",
        "![x](https://evil.example/track.png)",
        "<svg><script>alert(1)</script></svg>",
        "<svg onload=alert(1)>",
        "<iframe src=\"https://evil.example\"></iframe>",
        "<style>body{display:none}</style>",
        "<div style=\"background:url(javascript:alert(1))\">x</div>",
        "<object data=x></object><embed src=x>",
        "<form action=x><input></form>",
        "<math><mtext><img src=x onerror=alert(1)></mtext></math>",
        "<<script>script>alert(1)<</script>/script>",
        "[x](<javascript:alert(1)>)",
        "[x]( \tjavascript:alert(1))",
        "<base href=\"https://evil.example/\">",
        "<meta http-equiv=refresh content=0;url=https://evil.example>",
        "<link rel=stylesheet href=https://evil.example/x.css>",
    ];
    for attack in attacks {
        let page = render("index.md", attack, &set(&["index.md"]));
        let tree = json_of(&page);
        assert_allowed(&tree);
        let text = tree.to_string();
        assert!(
            !text.contains("\"target\":{\"kind\":\"web\",\"url\":\"javascript"),
            "{attack}: {text}"
        );
        assert!(
            !text.contains("\"image\""),
            "{attack}: no picture from outside the docs: {text}"
        );
    }
}

/// Every HTML element name: none is ever produced from raw HTML; the text
/// stays (as text) so nothing is lost silently.
#[test]
fn no_raw_html_element_is_ever_markup() {
    let elements = "a abbr address area article aside audio b base bdi bdo blockquote body br button canvas caption \
        cite code col colgroup data datalist dd del details dfn dialog div dl dt em embed fieldset figcaption figure \
        footer form h1 h2 h3 h4 h5 h6 head header hgroup hr html i iframe img input ins kbd label legend li link main \
        map mark math menu meta meter nav noscript object ol optgroup option output p param picture pre progress q \
        rp rt ruby s samp script search section select slot small source span strong style sub summary sup svg table \
        tbody td template textarea tfoot th thead time title tr track u ul var video wbr";
    for name in elements.split_whitespace() {
        let input =
            format!("<{name} id=x onclick=alert(1) style=color:red>inhalt</{name}>\n\ntext <{name}>inline</{name}>");
        let page = render("index.md", &input, &set(&["index.md"]));
        let tree = json_of(&page);
        assert_allowed(&tree);
        let text = plain(&page.nodes);
        assert!(
            text.contains(&format!("<{name}")),
            "{name}: raw HTML stays readable as text: {text}"
        );
        assert!(!tree.to_string().contains("onclick\":"), "{name}");
    }
}

#[test]
fn markdown_becomes_the_allowed_elements() {
    let markdown = "# Einstieg\n\nText mit *Betonung*, **stark**, ~~alt~~ und `code`.  \nNeue Zeile.\n\n\
        > Zitat\n\n- eins\n- zwei\n\n1. erstens\n\n```rust\nfn main() {}\n```\n\n---\n\n\
        | A | B |\n|---|---|\n| 1 | 2 |\n\n## Zweiter Teil\n";
    let page = render("index.md", markdown, &set(&["index.md"]));
    assert_eq!(page.title, "Einstieg");
    let tree = json_of(&page);
    assert_allowed(&tree);
    let tags: Vec<&str> = tree
        .as_array()
        .unwrap()
        .iter()
        .map(|node| node["tag"].as_str().unwrap())
        .collect();
    assert_eq!(tags, ["h1", "p", "blockquote", "ul", "ol", "pre", "hr", "table", "h2"]);
    assert_eq!(tree[0]["id"], "einstieg");
    assert_eq!(tree[3]["children"][1]["tag"], "li");
    assert_eq!(tree[8]["id"], "zweiter-teil");
    assert_table(&tree[7]);
    assert_paragraph(&tree);
}

fn assert_table(table: &Value) {
    assert_eq!(table["children"].as_array().map(Vec::len), Some(2), "head and body");
    assert_eq!(table["children"][0]["tag"], "thead");
    assert_eq!(table["children"][0]["children"][0]["children"][0]["tag"], "th");
    assert_eq!(table["children"][1]["tag"], "tbody");
    assert_eq!(table["children"][1]["children"][0]["children"][1]["tag"], "td");
}

fn assert_paragraph(tree: &Value) {
    let paragraph: Vec<&str> = tree[1]["children"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|node| node["tag"].as_str())
        .collect();
    assert_eq!(paragraph, ["em", "strong", "del", "code", "br"]);
    assert_eq!(tree[5]["children"][0], "fn main() {}\n");
}

fn docs() -> BTreeSet<String> {
    set(&[
        "index.md",
        "guide/install.md",
        "guide/index.md",
        "img/schema.png",
        "img/logo.svg",
    ])
}

#[test]
fn links_resolve_inside_the_docs_folder_only() {
    let mut docs = docs();
    docs.insert("guide/img:schema.png".to_owned());
    let page = "guide/install.md";
    let target = |destination: &str| target_of(destination, page, &docs);
    let page_at = |path: &str, anchor: Option<&str>| {
        Some(Target::Page {
            path: path.to_owned(),
            anchor: anchor.map(str::to_owned),
        })
    };
    assert_eq!(target("../index.md"), page_at("index.md", None));
    assert_eq!(target("index.md#start"), page_at("guide/index.md", Some("start")));
    assert_eq!(target("../guide"), page_at("guide/index.md", None));
    assert_eq!(target("install"), page_at("guide/install.md", None));
    assert_eq!(target("#oben"), Some(Target::Anchor { id: "oben".to_owned() }));
    assert_eq!(
        target("https://gitlab.example.org/x"),
        Some(Target::Web {
            url: "https://gitlab.example.org/x".to_owned()
        })
    );
    for refused in [
        "../../secret.md",
        "/etc/passwd",
        "fehlt.md",
        "mailto:a@b.c",
        "javascript:x",
        "..\\x.md",
        "",
    ] {
        assert_eq!(target(refused), None, "{refused}");
    }
}

#[test]
fn pictures_come_from_the_docs_folder_only() {
    let docs = docs();
    let page = "guide/install.md";
    assert_eq!(
        image_of("../img/schema.png", page, &docs),
        Some("img/schema.png".to_owned())
    );
    for refused in [
        "../../img/schema.png",
        "../img/logo.svg",
        "https://x.example/a.png",
        "/img/schema.png",
        "img:schema.png",
        "x.png",
    ] {
        assert_eq!(image_of(refused, page, &docs), None, "{refused}");
    }
    let rendered = render(page, "![Schema](../img/schema.png) [Start](../index.md)", &docs);
    let tree = json_of(&rendered);
    assert_eq!(
        tree[0]["children"][0],
        json!({ "tag": "img", "image": "img/schema.png", "alt": "Schema", "children": [] })
    );
    assert_eq!(
        tree[0]["children"][2]["target"],
        json!({ "kind": "page", "path": "index.md", "anchor": null })
    );
}

#[test]
fn a_path_leaving_its_folder_is_refused() {
    assert_eq!(normalise("docs", "a/./b/../c.md").unwrap(), "docs/a/c.md");
    assert_eq!(normalise("", "./docs/").unwrap(), "docs");
    assert_eq!(normalise("docs/a", "..").unwrap(), "docs");
    for refused in ["../x", "a/../../x", "/abs", "a\\b", "a\u{0}b"] {
        assert!(normalise("", refused).is_err(), "{refused}");
    }
    assert!(normalise("docs", "../../x").is_err());
}

fn entity(annotation: &str) -> Entity {
    let text = format!(
        "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: opac\n  annotations:\n    \
         backstage.io/techdocs-ref: \"{annotation}\"\nspec:\n  type: website\n  lifecycle: production\n  owner: web\n"
    );
    read_file(&text).unwrap().entities.remove(0)
}

#[test]
fn the_annotation_names_a_folder_or_a_site() {
    assert_eq!(
        docs_ref(&entity("dir:.")),
        Some(Ok(DocsRef::Dir { path: String::new() }))
    );
    assert_eq!(
        docs_ref(&entity("dir:./handbuch")),
        Some(Ok(DocsRef::Dir {
            path: "handbuch".to_owned()
        }))
    );
    assert_eq!(
        docs_ref(&entity("url:https://docs.example.org/opac")),
        Some(Ok(DocsRef::Url {
            url: "https://docs.example.org/opac".to_owned()
        }))
    );
    for refused in ["dir:../anderes", "url:javascript:alert(1)", "github:x", "dir:/etc"] {
        assert!(matches!(docs_ref(&entity(refused)), Some(Err(_))), "{refused}");
    }
    let plain_entity =
        read_file("apiVersion: backstage.io/v1alpha1\nkind: System\nmetadata:\n  name: s\nspec:\n  owner: web\n")
            .unwrap()
            .entities
            .remove(0);
    assert_eq!(docs_ref(&plain_entity), None);
}

const MKDOCS: &str = "site_name: OPAC-Handbuch\nnav:\n  - Start: index.md\n  - Anleitung:\n      - Installation: \
                      guide/install.md\n      - guide/betrieb.md\n  - GitLab: https://gitlab.example.org/opac\n";

#[test]
fn the_navigation_comes_from_mkdocs_or_from_the_pages() {
    let pages = set(&["index.md", "guide/install.md", "guide/betrieb.md", "zusatz.md"]);
    let built = site("", Some(MKDOCS), "OPAC", &pages);
    assert_eq!(built.name, "OPAC-Handbuch");
    assert_eq!(built.docs_dir, "docs");
    assert_eq!(built.problems, Vec::<String>::new());
    assert_eq!(
        serde_json::to_value(&built.nav).unwrap(),
        json!([
            { "kind": "page", "title": "Start", "path": "index.md" },
            { "kind": "section", "title": "Anleitung", "items": [
                { "kind": "page", "title": "Installation", "path": "guide/install.md" },
                { "kind": "page", "title": "Betrieb", "path": "guide/betrieb.md" },
            ] },
            { "kind": "link", "title": "GitLab", "url": "https://gitlab.example.org/opac" },
        ])
    );
    let fallback = site("handbuch", None, "OPAC", &pages);
    assert_eq!(
        (fallback.name.as_str(), fallback.docs_dir.as_str()),
        ("OPAC", "handbuch/docs")
    );
    let titles: Vec<String> = fallback
        .nav
        .iter()
        .map(|item| match item {
            NavItem::Page { title, .. } => title.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(titles, ["Betrieb", "Install", "Start", "Zusatz"]);
}

#[test]
fn a_broken_mkdocs_names_its_problems() {
    let pages = set(&["index.md"]);
    let broken = site("", Some("nav: [\n"), "OPAC", &pages);
    assert_eq!(broken.name, "OPAC");
    assert!(broken.problems[0].starts_with("mkdocs.yml:"), "{:?}", broken.problems);
    let odd = site(
        "",
        Some(
            "docs_dir: ../../raus\nnav:\n  - fehlt.md\n  - ../index.md\n  - 3\n  - A: 4\n  - {A: index.md, B: index.md}\n",
        ),
        "OPAC",
        &pages,
    );
    assert_eq!(odd.docs_dir, "docs", "a docs_dir leaving the repository falls back");
    assert_eq!(
        odd.problems,
        [
            "docs_dir: `../../raus` leaves the folder",
            "nav: `fehlt.md` is not in the docs folder",
            "nav: `../index.md` leaves the folder",
            "nav: an entry is neither a page nor `title: page`",
            "nav: an entry is neither a page nor `title: page`",
            "nav: an entry is neither a page nor `title: page`",
        ]
    );
    assert_eq!(odd.nav, []);
}

#[test]
fn titles_and_anchors_read_like_mkdocs() {
    assert_eq!(title_of_path("getting-started.md"), "Getting started");
    assert_eq!(title_of_path("guide/index.md"), "Guide");
    assert_eq!(title_of_path("index.md"), "Start");
    assert_eq!(title_of_path("a/b_c.md"), "B c");
    assert_eq!(slug("  Über uns & mehr -- Teil 2 "), "über-uns-mehr-teil-2");
    assert_eq!(slug("API_v2"), "api_v2");
    assert_eq!(slug("a-b"), "a-b");
    let two = render("index.md", "# Erster\n\n# Zweiter", &set(&["index.md"]));
    assert_eq!(two.title, "Erster", "the first heading names the page");
}

#[test]
fn pages_and_pictures_are_known_by_their_extension() {
    assert!(is_page("a/B.MD") && !is_page("a.mdx") && !is_page("md"));
    assert_eq!(image_type("x/Y.JPG"), Some("image/jpeg"));
    assert_eq!(image_type("x.svg"), None);
    let untitled = render("guide/setup.md", "Nur Text", &set(&["guide/setup.md"]));
    assert_eq!(untitled.title, "Setup");
}

#[test]
fn deep_nesting_stays_bounded() {
    let deep = format!("{}text", "> ".repeat(MAX_DEPTH * 3));
    let page = render("index.md", &deep, &set(&["index.md"]));
    assert!(depth(&page.nodes) <= MAX_DEPTH, "{}", depth(&page.nodes));
    assert!(plain(&page.nodes).contains("text"), "the content stays");
}

fn depth(nodes: &[Node]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            Node::Text(_) => 0,
            Node::Element(element) => 1 + depth(&element.children),
        })
        .max()
        .unwrap_or(0)
}

#[test]
fn a_huge_page_is_cut() {
    let huge = "ä".repeat(MAX_PAGE_BYTES);
    let page = render("index.md", &huge, &set(&["index.md"]));
    assert!(plain(&page.nodes).len() <= MAX_PAGE_BYTES);
    // Cut at the last whole character before the limit: half a character is never read.
    assert_eq!(MAX_PAGE_BYTES, 524_288);
    let straddling = format!("{}ää", "a".repeat(MAX_PAGE_BYTES - 1));
    let page = render("index.md", &straddling, &set(&["index.md"]));
    assert_eq!(plain(&page.nodes), "a".repeat(MAX_PAGE_BYTES - 1));
}

#[test]
fn a_deep_navigation_stays_bounded() {
    let nav = |levels: usize| {
        let nested = format!(
            "{}{{Start: index.md}}{}",
            "{Teil: [".repeat(levels),
            "]}".repeat(levels)
        );
        site(
            "",
            Some(&format!("site_name: Tief\nnav: [{nested}]\n")),
            "Tief",
            &set(&["index.md"]),
        )
    };
    let mut deepest = 0;
    let mut items = nav(10).nav;
    while let Some(NavItem::Section { items: inner, .. }) = items.first().cloned() {
        deepest += 1;
        items = inner;
    }
    assert_eq!(
        deepest, 10,
        "a nav as deep as the YAML limit allows comes through whole"
    );
    let too_deep = nav(MAX_DEPTH);
    assert_eq!(
        too_deep.nav,
        [NavItem::Page {
            title: "Start".to_owned(),
            path: "index.md".to_owned()
        }],
        "too deep: every page, as without a nav"
    );
    assert!(too_deep.problems[0].contains("nests deeper"), "{:?}", too_deep.problems);
}

#[test]
fn the_cache_keeps_blobs_as_base64() {
    assert_eq!(encode(b"PNG\x00"), "UE5HAA==");
    assert_eq!(decode("UE5HAA==").unwrap(), b"PNG\x00");
    assert_eq!(decode(&encode(&[0xff, 0, 7])).unwrap(), [0xff, 0, 7]);
    assert_eq!(decode("nicht base64!").unwrap_err(), "the cached blob is no base64");
}

const MKDOCS_BLOB: &str = "1111111111111111111111111111111111111111";
const INDEX_BLOB: &str = "2222222222222222222222222222222222222222";
const IMAGE_BLOB: &str = "3333333333333333333333333333333333333333";

fn blob(content: &[u8]) -> Value {
    json!({ "size": content.len(), "encoding": "base64", "content": STANDARD.encode(content) })
}

fn repository() -> Recorded {
    Recorded::new(Vec::new())
        .answer(
            "GET /api/v4/projects/7/repository/tree?recursive=true&path=handbuch&per_page=100&page=1",
            200,
            json!([
                { "id": MKDOCS_BLOB, "path": "handbuch/mkdocs.yml", "type": "blob" },
                { "id": "4444444444444444444444444444444444444444", "path": "handbuch/docs", "type": "tree" },
                { "id": INDEX_BLOB, "path": "handbuch/docs/index.md", "type": "blob" },
                { "id": IMAGE_BLOB, "path": "handbuch/docs/img/schema.png", "type": "blob" },
                { "id": "5555555555555555555555555555555555555555", "path": "handbuch/docs/run.sh", "type": "blob" },
                { "id": "not-a-blob-id", "path": "handbuch/docs/evil.md", "type": "blob" },
            ]),
        )
        .answer(
            &format!("GET /api/v4/projects/7/repository/blobs/{MKDOCS_BLOB}"),
            200,
            blob(MKDOCS.as_bytes()),
        )
        .answer(
            &format!("GET /api/v4/projects/7/repository/blobs/{INDEX_BLOB}"),
            200,
            blob("# Start\n\n![Schema](img/schema.png)".as_bytes()),
        )
        .answer(
            &format!("GET /api/v4/projects/7/repository/blobs/{IMAGE_BLOB}"),
            200,
            blob(&[0x89, b'P', b'N', b'G']),
        )
}

#[test]
fn a_recorded_repository_gives_its_site() {
    let recorded = repository();
    let found = block_on(files(&recorded, 7, "handbuch")).unwrap();
    assert_eq!(found.mkdocs.as_deref(), Some(MKDOCS_BLOB));
    let in_docs = found.in_docs("handbuch/docs");
    assert_eq!(
        in_docs.keys().map(String::as_str).collect::<Vec<_>>(),
        ["img/schema.png", "index.md"],
        "only pages and pictures with a blob id"
    );
    let text = block_on(super::text(&recorded, 7, MKDOCS_BLOB)).unwrap();
    let pages: BTreeSet<String> = in_docs.keys().filter(|path| is_page(path)).cloned().collect();
    let built = site("handbuch", Some(&text), "OPAC", &pages);
    assert_eq!(built.docs_dir, "handbuch/docs");
    assert_eq!(
        built.nav[0],
        NavItem::Page {
            title: "Start".to_owned(),
            path: "index.md".to_owned()
        }
    );
}

#[test]
fn a_recorded_repository_gives_its_pages_and_pictures() {
    let recorded = repository();
    let in_docs = block_on(files(&recorded, 7, "handbuch"))
        .unwrap()
        .in_docs("handbuch/docs");
    let markdown = block_on(super::text(&recorded, 7, INDEX_BLOB)).unwrap();
    let names: BTreeSet<String> = in_docs.keys().cloned().collect();
    let page = render("index.md", &markdown, &names);
    assert_eq!(json_of(&page)[1]["children"][0]["image"], "img/schema.png");
    assert_eq!(
        block_on(bytes(&recorded, 7, IMAGE_BLOB, 10)).unwrap(),
        [0x89, b'P', b'N', b'G']
    );
    assert!(
        matches!(block_on(bytes(&recorded, 7, IMAGE_BLOB, 3)), Err(Failure::Invalid(_))),
        "over the limit"
    );
    assert!(
        matches!(block_on(bytes(&recorded, 7, "../x", 10)), Err(Failure::Invalid(_))),
        "no blob id, no request"
    );
    assert!(!recorded.seen().iter().any(|key| key.contains("../")));
}

#[test]
fn an_empty_repository_or_a_binary_page_gives_no_docs() {
    let empty = Recorded::new(Vec::new()).answer(
        "GET /api/v4/projects/8/repository/tree?recursive=true&per_page=100&page=1",
        404,
        json!({}),
    );
    assert_eq!(
        block_on(files(&empty, 8, "")).unwrap().blobs.len(),
        0,
        "an empty repository has no docs"
    );
    let binary = Recorded::new(Vec::new()).answer(
        &format!("GET /api/v4/projects/7/repository/blobs/{IMAGE_BLOB}"),
        200,
        blob(&[0xff, 0xfe]),
    );
    assert!(matches!(
        block_on(super::text(&binary, 7, IMAGE_BLOB)),
        Err(Failure::Invalid(_))
    ));
}
