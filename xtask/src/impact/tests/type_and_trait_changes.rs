use super::support::{affected_by, assert_functions};

#[test]
fn a_changed_type_affects_mentions_methods_and_types_that_build_it_unseen() {
    let shared = [(
        "src/b.rs",
        "use crate::a::Row; #[derive(Deserialize)] struct Page { row: Row } struct Plain { row: Row } \
         fn build() { Row { size: 1 } } fn load() -> Page {} fn show(a: Plain) {}",
    )];
    let source =
        |size| format!("pub struct Row {{ size: {size} }} impl Row {{ fn area(&self) {{}} }}");
    assert_functions(
        &affected_by(&shared, "src/a.rs", &source("u8"), &source("u16")),
        &["src/a.rs  impl Row/area", "src/b.rs build", "src/b.rs load"],
    );
}

#[test]
fn an_added_or_removed_trait_implementation_affects_users_of_the_type() {
    let shared = [(
        "src/b.rs",
        "use crate::a::Row; fn show(row: Row) { row } fn other() {}",
    )];
    let (bare, implemented) = (
        "pub struct Row;",
        "pub struct Row; impl Drop for Row { fn drop(&mut self) {} }",
    );
    let expected = ["src/a.rs  impl Drop for Row/drop", "src/b.rs show"];
    for (old, new) in [(bare, implemented), (implemented, bare)] {
        assert_functions(&affected_by(&shared, "src/a.rs", old, new), &expected);
    }
}

#[test]
fn an_implementation_for_a_wrapped_function_type_belongs_to_the_wrapper() {
    let shared = [("src/b.rs", "fn call(a: Boxed) {} fn other(a: Output) {}")];
    let old = "struct Boxed; struct Output;";
    let new = format!("{old} impl Drop for Boxed<dyn Fn() -> Output> {{}}");
    assert_functions(
        &affected_by(&shared, "src/a.rs", old, &new),
        &["src/b.rs call"],
    );
}

#[test]
fn an_added_override_affects_the_default_method() {
    let source = |body| {
        format!(
            "trait Named {{ fn name(&self) {{ 1 }} }} struct Row; impl Named for Row {{ {body} }}"
        )
    };
    assert_functions(
        &affected_by(
            &[],
            "src/a.rs",
            &source(""),
            &source("fn name(&self) { 2 }"),
        ),
        &[
            "src/a.rs  impl Named for Row/name",
            "src/a.rs type Named/name",
        ],
    );
}

#[test]
fn a_changed_implementation_attribute_affects_its_members() {
    let source = |attribute| format!("struct Row; {attribute} impl Row {{ pub fn make() {{}} }}");
    let shared = [("src/b.rs", "fn call() { Row::make() } fn other() {}")];
    assert_functions(
        &affected_by(&shared, "src/a.rs", &source(""), &source("#[cfg(unix)]")),
        &["src/a.rs  impl Row/make", "src/b.rs call"],
    );
}

#[test]
fn a_changed_trait_affects_its_mentions() {
    let shared = [("src/b.rs", "fn call(a: impl Named) {} fn other() {}")];
    let (old, new) = ("pub trait Named {}", "pub trait Named: Copy {}");
    assert_functions(
        &affected_by(&shared, "src/a.rs", old, new),
        &["src/b.rs call"],
    );
}

#[test]
fn a_type_inside_a_type_is_followed_to_the_users_of_the_outer_type() {
    let shared = "struct Outer { inner: Inner } \
                  fn new() -> Outer { Outer { inner: Default::default() } } \
                  fn list(outer: &Outer) { outer.inner.iter() }";
    for (old, new) in [
        (
            "use std::collections::HashSet as Inner;",
            "use std::collections::BTreeSet as Inner;",
        ),
        (
            "#[derive(Default)] enum Inner { #[default] #[allow(b)] A, #[allow(b)] B }",
            "#[derive(Default)] enum Inner { #[allow(b)] A, #[default] #[allow(b)] B }",
        ),
        (
            "#[derive(Default, Debug)] struct Inner { a: u8, b: u8 }",
            "#[derive(Default, Debug)] struct Inner { b: u8, a: u8 }",
        ),
        (
            "#[derive(Debug, Default)] struct Inner { a: u8 }",
            "#[derive(Debug)] struct Inner { a: u8 }",
        ),
    ] {
        let with = |inner: &str| format!("{inner} {shared}");
        assert_functions(
            &affected_by(&[], "src/a.rs", &with(old), &with(new)),
            &["src/a.rs list", "src/a.rs new"],
        );
    }
}

#[test]
fn an_added_method_that_hides_a_trait_method_affects_every_caller() {
    let source = |body| {
        format!(
            "trait Named {{ fn name(&self) {{ 1 }} }} struct Row; impl Named for Row {{}} \
             impl Row {{ {body} }} struct Table {{ row: Row }} \
             fn show(table: &Table) {{ table.row.name() }}"
        )
    };
    let affected = affected_by(
        &[],
        "src/a.rs",
        &source(""),
        &source("fn name(&self) { 2 }"),
    );
    assert!(super::support::labels(&affected.functions).contains(&"src/a.rs show".to_string()));
}
