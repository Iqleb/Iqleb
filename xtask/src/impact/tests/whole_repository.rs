use super::support::{affected_by, affected_with};

#[test]
fn changes_that_cannot_be_followed_affect_everything() {
    for (path, old, new, reason) in [
        (
            "a.rs",
            "fn a() {}",
            "fn a() {}\n= ;",
            "a.rs: new line 2 not parsed",
        ),
        ("a.rs", "= ;", "", "a.rs: old line 1 not parsed"),
        (
            "a.rs",
            "//! b\nfn a() {}",
            "//! b\n#![no_std]\nfn a() {}",
            "a.rs: #![no_std]",
        ),
        ("a.rs", "mod b;", "#[cfg(test)] mod b;", "a.rs: mod b"),
        (
            "a.rs",
            "fn a() { impl Drop for B {} }",
            "fn a() { impl Drop for B { c } }",
            "a.rs: impl inside a",
        ),
    ] {
        let affected = affected_by(&[], path, old, new);
        assert_eq!(affected.everything, [reason], "{path} {new}");
    }
}

#[test]
fn harmless_attributes_and_module_visibility_affect_nothing() {
    for (old, new) in [
        ("", "#![allow(b)]"),
        ("#![deny(b)]", "#![deny(c)]"),
        ("mod b;", "pub(crate) mod b;"),
        ("pub(super) mod b;", "pub(in crate::c) mod b;"),
        ("mod b;", "mod b; mod c;"),
    ] {
        let affected = affected_by(&[], "a.rs", old, new);
        assert_eq!(affected.everything, [""; 0], "{new}");
        assert!(affected.functions.is_empty(), "{new}");
    }
}

#[test]
fn fuzz_targets_are_left_out() {
    let affected = affected_by(&[], "core/fuzz/a.rs", "", "= ;");
    assert_eq!(affected.everything, [""; 0]);
}

#[test]
fn malformed_items_never_panic_or_hang() {
    let cases = [
        "struct a(",
        "struct a( }",
        "struct a(b,",
        "struct a { b:",
        "enum a { b",
        "impl for",
        "impl a for {}",
        "use",
        "use a::{self",
        "use }}",
        "thread_local! { static }",
        "a! { fn }",
        "fn a() { const }",
        "use a as",
        "#[path =] mod a;",
        "#[path = \"../../../b\"] mod a;",
        "static mut",
        "pub use *;",
    ];
    for text in cases {
        for (old, new) in [
            ("", text),
            (text, ""),
            (text, "fn a() {}"),
            ("struct a(b);", text),
        ] {
            affected_by(&[("b.rs", text)], "a.rs", old, new);
        }
    }
}

#[test]
fn an_attribute_of_a_test_file_stays_with_the_programs_around_it() {
    let affected = affected_by(
        &[],
        "core/tests/t.rs",
        "fn a() {}",
        "#![cfg(unix)] fn a() {}",
    );
    assert_eq!(affected.everything, [""; 0]);
    assert_eq!(
        affected.whole_programs,
        ["core/tests/t.rs".to_string()].into()
    );
    let new = [("core/tests/t.rs", "#![cfg(unix)] fn a() {}")];
    let affected = affected_with(&[], &new, &["core/tests/t.rs"], &|_| true);
    assert_eq!(affected.everything, [""; 0]);
    assert!(affected.whole_programs.is_empty());
}
