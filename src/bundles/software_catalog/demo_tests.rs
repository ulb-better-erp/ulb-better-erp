use super::{DEMO, ORPHAN, entities_of};

#[test]
fn the_demo_catalog_reads_without_problems() {
    assert_eq!(entities_of(DEMO).unwrap().len(), 14);
    assert_eq!(entities_of(ORPHAN).unwrap().len(), 1);
}

#[test]
fn a_broken_file_or_a_broken_document_stores_nothing() {
    let syntax = entities_of("a: b: c").unwrap_err();
    assert!(syntax.starts_with("demo catalog: "), "{syntax}");
    let rules = entities_of("apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata: {}\n").unwrap_err();
    assert!(rules.starts_with("demo catalog, document 1: "), "{rules}");
}
