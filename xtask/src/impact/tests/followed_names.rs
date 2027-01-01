use super::super::Index;
use super::support::{affected_by, affected_with, assert_functions, labels};

#[test]
fn a_constant_in_an_alias_reaches_the_callers_of_functions_that_return_the_alias() {
    let aliased = "type Row = [u8; WIDTH]; fn make() -> Row {} fn user() { make() } fn other() {}";
    let plain = "fn make() -> [u8; WIDTH] {} fn user() { make() } fn other() {}";
    let constant = |value| format!("pub const WIDTH: usize = {value};");
    for (text, expected) in [
        (aliased, &["src/b.rs make", "src/b.rs user"][..]),
        (plain, &["src/b.rs make"][..]),
    ] {
        let affected = affected_by(
            &[("src/b.rs", text)],
            "src/a.rs",
            &constant(1),
            &constant(2),
        );
        assert_functions(&affected, expected);
    }
}

#[test]
fn an_alias_in_a_signature_reaches_the_method_calls_and_the_users_of_the_trait_method() {
    let text = "type Row = [u8; WIDTH]; impl Table { fn make(&self) -> Row {} } \
                impl Shape for Table { fn draw(&self) -> Row {} } \
                fn makes(t: T) { t.make() } fn draws(t: T) { t.draw() } fn holds(t: Table) {}";
    let constant = |value| format!("pub const WIDTH: usize = {value};");
    let affected = affected_by(
        &[("src/b.rs", text)],
        "src/a.rs",
        &constant(1),
        &constant(2),
    );
    assert_functions(
        &affected,
        &[
            "src/b.rs  impl Shape for Table/draw",
            "src/b.rs  impl Table/make",
        ],
    );
    for (method, caller) in [("make", "src/b.rs makes"), ("draw", "src/b.rs draws")] {
        let pair = &affected.pairs[&("Table".to_string(), method.to_string())];
        assert_eq!(labels(&pair.mentioning_method), [caller]);
    }
}

#[test]
fn a_constant_of_an_implemented_trait_reaches_the_users_of_the_type() {
    let text = "struct Table; impl Shape for Table { const SIDES: u8 = BASE; } \
                fn build() { Table } fn other() {}";
    let constant = |value| format!("pub const BASE: u8 = {value};");
    let affected = affected_by(
        &[("src/b.rs", text)],
        "src/a.rs",
        &constant(1),
        &constant(2),
    );
    assert_functions(&affected, &["src/b.rs build"]);
}

#[test]
fn a_constant_inside_a_macro_call_reaches_what_the_call_declares() {
    let text = "build! { fn made() { BASE } } fn call() { made() }";
    let shared = [
        ("src/b.rs", text),
        ("src/c.rs", "fn far() { made() } fn other() {}"),
    ];
    let constant = |value| format!("pub const BASE: u8 = {value};");
    assert_functions(
        &affected_by(&shared, "src/a.rs", &constant(1), &constant(2)),
        &["src/b.rs Call", "src/b.rs call", "src/c.rs far"],
    );
}

#[test]
fn only_the_new_name_of_an_import_is_followed() {
    let text = "use crate::a::{BASE, spare, BASE as RENAMED}; \
                fn call() { RENAMED } fn other() { spare() }";
    let constant = |value| format!("pub const BASE: u8 = {value}; pub fn spare() {{}}");
    let affected = affected_by(
        &[("src/b.rs", text)],
        "src/a.rs",
        &constant(1),
        &constant(2),
    );
    assert_functions(&affected, &["src/b.rs call"]);
}

#[test]
fn an_added_macro_reaches_files_that_do_not_import_it() {
    let shared = [("src/b.rs", "fn call() { twice!(1) } fn other() {}")];
    let added = "macro_rules! twice { ($a:expr) => { $a * 2 }; }";
    assert_functions(
        &affected_by(&shared, "src/a.rs", "", added),
        &["src/b.rs call"],
    );
}

#[test]
fn a_public_glob_import_reaches_the_users_of_its_module() {
    let shared = [("src/b.rs", "fn call() { prelude::run() } fn other() {}")];
    let path = "src/prelude.rs";
    let (old, new) = ("pub use crate::a::*;", "pub use crate::c::*;");
    assert_functions(&affected_by(&shared, path, old, new), &["src/b.rs call"]);
    let private = affected_by(&shared, path, "use crate::a::*;", "use crate::c::*;");
    assert_functions(&private, &[]);
}

#[test]
fn a_macro_call_reaches_the_constant_functions_of_its_file() {
    let source = |n| format!("build! {{ {n} }} const fn beside() {{}}");
    assert_functions(
        &affected_by(&[], "src/a.rs", &source(1), &source(2)),
        &["src/a.rs Call", "src/a.rs beside"],
    );
}

#[test]
fn an_unknown_test_does_not_reach_functions_that_mention_its_name() {
    let source = |n| format!("#[test] fn run() {{ {n} }} fn other() {{ run }}");
    let (old, new) = (source(1), source(2));
    let (old, new) = ([("src/a.rs", old.as_str())], [("src/a.rs", new.as_str())]);
    let affected = affected_with(&old, &new, &["src/a.rs"], &|_| false);
    assert_functions(&affected, &["src/a.rs run"]);
}

#[test]
fn a_type_with_a_default_reaches_only_the_types_that_hold_it() {
    let shared = [(
        "src/b.rs",
        "use crate::a::Row; #[derive(Default)] struct Page { row: Row } const NONE: Row = 0; \
         fn load() { Page::default() } fn none() { NONE } fn other() {} \
         fn make() { Row::new() } fn user() { make() }",
    )];
    let source = |n| format!("#[derive(Default)] pub struct Row {{ a: [u8; {n}] }}");
    let affected = affected_by(&shared, "src/a.rs", &source(1), &source(2));
    assert_functions(
        &affected,
        &["src/b.rs load", "src/b.rs make", "src/b.rs none"],
    );
}

#[test]
fn only_an_implementation_of_drop_inside_a_function_affects_everything() {
    for (body, expected) in [
        ("impl Drop for Guard { fn drop(&mut self) { N } }", 1),
        ("impl Show for Guard { fn show(&self) { N } }", 0),
        ("let kept: Drop = N;", 0),
    ] {
        let source = |n| format!("fn run() {{ {} }}", body.replace('N', n));
        let affected = affected_by(&[], "src/a.rs", &source("1"), &source("2"));
        assert_eq!(affected.everything.len(), expected, "{body}");
    }
}

#[test]
fn functions_and_constants_that_name_a_file_are_found_by_kind() {
    let text = "const LIST: &str = \"data/list.txt\"; const fn size() { \"list.txt\" } \
                fn read() { LIST } fn other() { \"other.txt\" } build! { \"list.txt\" }";
    let files = [("src/a.rs".to_string(), text.to_string())].into_iter();
    let files = files.collect();
    let index = Index::new(&files);
    let naming = index.naming(&["list.txt"].into());
    assert_eq!(naming.constants, ["LIST"].into());
    assert_eq!(naming.functions, ["read", "size"].into());
    let key = |key: &str| ("src/a.rs".to_string(), key.to_string());
    assert!(index.is_macro_call(&key("| Call")));
    assert!(!index.is_macro_call(&key("|fn read")));
}

#[test]
fn a_moved_default_marker_reaches_the_callers_of_functions_that_return_the_type() {
    let shared = [("src/b.rs", "fn make() -> Mode {} fn user() { make() }")];
    let source = |variants: &str| format!("#[derive(Default)] pub enum Mode {{ {variants} }}");
    let old = source("#[default] A(u8), B");
    for (variants, expected) in [
        (
            "A(u8), #[default] B",
            &["src/b.rs make", "src/b.rs user"][..],
        ),
        ("#[default] A(u8), B(u8)", &["src/b.rs make"][..]),
    ] {
        let affected = affected_by(&shared, "src/a.rs", &old, &source(variants));
        assert_functions(&affected, expected);
    }
}

#[test]
fn a_private_static_is_shared_only_with_functions_that_can_see_it() {
    let shared = [(
        "src/b.rs",
        "static COUNT: AtomicU8 = 0; fn read() { COUNT }",
    )];
    let source = |step| format!("fn add() {{ COUNT; {step} }}");
    let affected = affected_by(&shared, "src/a.rs", &source(1), &source(2));
    assert_functions(&affected, &["src/a.rs add"]);
}

#[test]
fn an_added_default_method_of_a_trait_reaches_its_method_calls() {
    let shared = [("src/b.rs", "fn call(t: T) { t.draw() } fn other() {}")];
    let trait_with = |body| format!("trait Shape {{ fn sides(&self); {body} }}");
    let (old, new) = (trait_with(""), trait_with("fn draw(&self) {}"));
    assert_functions(
        &affected_by(&shared, "src/a.rs", &old, &new),
        &["src/a.rs type Shape/draw", "src/b.rs call"],
    );
}

#[test]
fn a_private_constant_of_a_mod_file_reaches_the_files_beside_it() {
    let shared = [
        ("src/m/child.rs", "use super::*; fn call() { LIMIT }"),
        ("src/n.rs", "fn other() { LIMIT }"),
    ];
    let constant = |value| format!("const LIMIT: u8 = {value};");
    let affected = affected_by(&shared, "src/m/mod.rs", &constant(1), &constant(2));
    assert_functions(&affected, &["src/m/child.rs call"]);
}
