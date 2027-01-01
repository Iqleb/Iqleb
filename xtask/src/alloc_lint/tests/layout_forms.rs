use super::{scanned, tree};
use crate::alloc_lint::scan;

#[test]
fn a_multi_line_site_snippet_is_one_collapsed_line_from_the_line_start() {
    let source = "fn f() {\n    let v = Vec::with_capacity(\n        header\n            .count as usize,\n    );\n}\n";
    let found = scanned(&[("core/src/a.rs", source)]);
    assert_eq!(
        found[0].1,
        "let v = Vec::with_capacity( header .count as usize, )"
    );
}

#[test]
fn the_snippet_ignores_comments_and_indentation() {
    let a = "fn f() {\n    let v = vec![0u8; n]; // zero\n}\n";
    let b = "fn f() {\n\t\tlet v   =  vec![0u8; n];\n}\n";
    assert_eq!(
        scanned(&[("core/src/a.rs", a)]),
        scanned(&[("core/src/a.rs", b)])
    );
}

#[test]
fn the_line_number_is_one_based() {
    let dir = tree(&[(
        "core/src/a.rs",
        "fn a() {}\n\nfn b(n: usize) { vec![0u8; n]; }\n",
    )]);
    assert_eq!(scan(dir.path()).unwrap()[0].line, 3);
}

#[test]
fn identical_snippets_in_one_file_are_separate_sites() {
    let source = "fn a(n: usize) { vec![0u8; n]; }\nfn a(n: usize) { vec![0u8; n]; }\n";
    assert_eq!(scanned(&[("core/src/a.rs", source)]).len(), 2);
}

#[test]
fn a_site_moved_to_another_file_changes_its_key() {
    let source = "fn a(n: usize) { vec![0u8; n]; }\n";
    let before = scanned(&[("core/src/a.rs", source)]);
    let after = scanned(&[("core/src/b.rs", source)]);
    assert_eq!(before[0].1, after[0].1);
    assert_ne!(before[0].0, after[0].0);
}

#[test]
fn a_missing_scan_root_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("core/src")).unwrap();
    assert!(scan(dir.path()).is_err());
}

#[test]
fn non_utf8_bytes_do_not_stop_the_scan() {
    let dir = tree(&[]);
    std::fs::write(
        dir.path().join("core/src/a.rs"),
        b"fn a(n: usize) { vec![0u8; n]; } // \xff\xfe\n",
    )
    .unwrap();
    assert_eq!(scan(dir.path()).unwrap().len(), 1);
}

#[test]
fn the_summary_counts_sites_per_crate_and_family() {
    let dir = tree(&[
        (
            "core/src/a.rs",
            "fn a(n: usize) { vec![0u8; n]; vec![0u8; n]; Vec::with_capacity(n); }\n",
        ),
        ("iqleb-image/src/b.rs", "fn b(n: usize) { v.reserve(n); }\n"),
    ]);
    let found = scan(dir.path()).unwrap();
    assert_eq!(
        crate::alloc_lint::summarize(&found),
        vec![
            "core vec![x; n] 2",
            "core with_capacity 1",
            "iqleb-image reserve 1",
            "total 4",
        ]
    );
}
