use super::support::{affected_by, affected_with, assert_functions};

const SHARED: &[(&str, &str)] = &[(
    "src/b.rs",
    "use crate::a::run; fn call() { run(); } fn other() { x.run(); }",
)];

#[test]
fn a_changed_body_affects_only_its_function() {
    let old = "pub fn run() { 1 } fn next() { run() }";
    let new = "pub fn run() { 2 } fn next() { run() }";
    assert_functions(
        &affected_by(SHARED, "src/a.rs", old, new),
        &["src/a.rs run"],
    );
}

#[test]
fn comments_and_layout_change_nothing() {
    let (old, new) = ("/// a\nfn run() { 1 }", "/// b\nfn run() {\n // c\n 1 }");
    assert_functions(&affected_by(SHARED, "src/a.rs", old, new), &[]);
}

#[test]
fn a_changed_signature_affects_the_callers() {
    let (old, new) = ("pub fn run(a: u8) {}", "pub fn run(a: u16) {}");
    assert_functions(
        &affected_by(SHARED, "src/a.rs", old, new),
        &["src/a.rs run", "src/b.rs call"],
    );
}

#[test]
fn changed_attributes_leave_the_callers_alone() {
    let (old, new) = ("pub fn run() {}", "#[inline(never)] pub fn run() {}");
    assert_functions(
        &affected_by(SHARED, "src/a.rs", old, new),
        &["src/a.rs run"],
    );
}

#[test]
fn added_and_removed_functions_affect_the_callers() {
    let expected = ["src/a.rs run", "src/b.rs call"];
    for (old, new) in [("", "pub fn run() {}"), ("pub fn run() {}", "")] {
        assert_functions(&affected_by(SHARED, "src/a.rs", old, new), &expected);
    }
}

#[test]
fn an_added_test_affects_only_itself() {
    let new = "#[test] fn run() {}";
    assert_functions(&affected_by(SHARED, "src/a.rs", "", new), &["src/a.rs run"]);
}

#[test]
fn a_changed_const_function_affects_the_callers_and_their_constants() {
    let shared = [(
        "src/b.rs",
        "use crate::a::size; const S: u8 = size(); fn call() { S } fn other() {}",
    )];
    let (old, new) = ("pub const fn size() { 1 }", "pub const fn size() { 2 }");
    assert_functions(
        &affected_by(&shared, "src/a.rs", old, new),
        &["src/a.rs size", "src/b.rs call"],
    );
}

#[test]
fn a_function_without_a_trace_affects_its_callers() {
    let old = [SHARED, &[("src/a.rs", "pub fn run() { 1 }")]].concat();
    let new = [SHARED, &[("src/a.rs", "pub fn run() { 2 }")]].concat();
    let affected = affected_with(&old, &new, &["src/a.rs"], &|key| key.1 != "|fn run");
    assert_functions(&affected, &["src/a.rs run", "src/b.rs call"]);
}
