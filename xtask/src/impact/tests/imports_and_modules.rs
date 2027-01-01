use super::support::{affected_by, assert_functions};

#[test]
fn a_changed_import_affects_the_functions_that_use_its_name() {
    for (old, new, usage) in [
        ("use a::pick;", "use b::pick;", "pick()"),
        (
            "use a::pick as choose;",
            "use b::pick as choose;",
            "choose()",
        ),
        (
            "use a::fmt::{self, x};",
            "use b::fmt::{self, x};",
            "fmt::write()",
        ),
        ("use {a::pick, c::d};", "use {b::pick, c::d};", "pick()"),
    ] {
        let source = |import| format!("{import} fn call() {{ {usage} }} fn other() {{}}");
        let affected = affected_by(&[], "src/m.rs", &source(old), &source(new));
        assert_functions(&affected, &["src/m.rs call"]);
    }
}

#[test]
fn a_changed_reexport_affects_users_in_other_files() {
    let shared = [("src/b.rs", "fn call() { m::pick() } fn other() {}")];
    let (old, new) = ("pub use a::pick;", "pub use b::pick;");
    assert_functions(
        &affected_by(&shared, "src/m.rs", old, new),
        &["src/b.rs call"],
    );
}

#[test]
fn a_changed_glob_or_trait_import_affects_every_function_that_shares_it() {
    let shared = [
        ("src/m/tests.rs", "use super::*; fn check() {}"),
        ("src/m/apart.rs", "fn apart() {}"),
        ("src/t.rs", "pub trait Named {}"),
    ];
    for (old, new) in [
        ("use a::*;", "use b::*;"),
        ("", "use t::Named;"),
        ("", "use t::Named as _;"),
        ("use std::io::Read;", ""),
    ] {
        let source = |import| format!("{import} fn call() {{}}");
        let affected = affected_by(&shared, "src/m.rs", &source(old), &source(new));
        assert_functions(&affected, &["src/m.rs call", "src/m/tests.rs check"]);
    }
}

#[test]
fn an_indirect_constant_reaches_users_through_reexports_and_globs() {
    for (link, usage) in [
        (
            "src/facade.rs",
            "use crate::facade::LIMIT; fn call() { LIMIT }",
        ),
        ("src/lib.rs", "use product::LIMIT; fn call() { LIMIT }"),
    ] {
        for import in [
            "pub use a::LIMIT;",
            "pub use a::{x, LIMIT};",
            "pub use a::*;",
            "pub use a::{x::y, *};",
            "pub use a::{*, x};",
        ] {
            let shared = [(link, import), ("tests/user.rs", usage)];
            let source = |n| format!("const N: u8 = {n}; pub const LIMIT: u8 = N;");
            let affected = affected_by(&shared, "src/a.rs", &source(1), &source(2));
            assert_functions(&affected, &["tests/user.rs call"]);
        }
    }
}

#[test]
fn an_indirect_constant_reaches_child_modules_through_a_private_import() {
    let shared = [
        ("src/m.rs", "use crate::a::LIMIT;"),
        ("src/m/tests.rs", "use super::*; fn check() { LIMIT }"),
        ("src/n.rs", "const LIMIT: u8 = 1; fn other() { LIMIT }"),
    ];
    let source = |n| format!("const N: u8 = {n}; pub const LIMIT: u8 = N;");
    assert_functions(
        &affected_by(&shared, "src/a.rs", &source(1), &source(2)),
        &["src/m/tests.rs check"],
    );
}

#[test]
fn an_indirect_constant_reaches_a_module_mounted_under_another_name() {
    let shared = [
        (
            "tests/user.rs",
            "#[path = \"../common/tool.rs\"] mod kit; mod part;",
        ),
        (
            "tests/user/part.rs",
            "use super::kit::LIMIT; fn call() { LIMIT }",
        ),
        (
            "tests/apart.rs",
            "use crate::kit::LIMIT; fn call() { LIMIT }",
        ),
    ];
    let source = |n| format!("const N: u8 = {n}; pub const LIMIT: u8 = N;");
    assert_functions(
        &affected_by(&shared, "common/tool.rs", &source(1), &source(2)),
        &["tests/apart.rs call", "tests/user/part.rs call"],
    );
}

#[test]
fn a_changed_module_attribute_affects_the_module_and_its_users() {
    let shared = [
        ("src/m/kit.rs", "pub fn made() {} mod inner; #[test] fn own() {}"),
        ("src/m/kit/inner.rs", "fn deep() {}"),
        ("src/other.rs", "pub use crate::far::away;"),
        ("src/far.rs", "pub fn away() {}"),
        (
            "src/b.rs",
            "use crate::m::kit::{made, away}; fn call() { made() } fn reach() { away() } fn apart() {}",
        ),
    ];
    let kit = [
        "src/b.rs call",
        "src/m/kit.rs made",
        "src/m/kit.rs own",
        "src/m/kit/inner.rs deep",
    ];
    let affected = |old, new| affected_by(&shared, "src/m.rs", old, new);
    assert_functions(&affected("mod kit;", "#[cfg(unix)] mod kit;"), &kit);
    let moved = "#[path = \"other.rs\"] mod kit;";
    let reached = ["src/b.rs call", "src/b.rs reach", "src/far.rs away"];
    let with_reexport = [&reached, &kit[1..]].concat();
    let sometimes = "#[cfg_attr(unix, path = \"other.rs\")] mod kit;";
    assert_functions(&affected("mod kit;", sometimes), &with_reexport);
    assert_functions(&affected("mod kit;", moved), &with_reexport);
    let inline =
        |attribute| format!("{attribute} mod tests {{ fn check() {{}} }} fn beside() {{}}");
    assert_functions(
        &affected(&inline(""), &inline("#[cfg(test)]")),
        &["src/m.rs mod tests/check"],
    );
}

#[test]
fn a_changed_attribute_of_a_module_that_mounts_unseen_files_affects_everything() {
    let shared = [("src/m/outer/inner.rs", "pub fn deep() {}")];
    let source = |attribute| format!("{attribute} mod outer {{ pub mod inner; fn near() {{}} }}");
    let affected = affected_by(&shared, "src/m.rs", &source(""), &source("#[cfg(unix)]"));
    assert_eq!(affected.everything, ["src/m.rs: mod outer"]);
}

#[test]
fn every_path_that_a_module_can_have_is_followed() {
    let shared =
        ["w", "u", "v"].map(|name| (format!("src/{name}.rs"), format!("fn {name}() {{}}")));
    let shared = shared
        .each_ref()
        .map(|(path, text)| (path.as_str(), text.as_str()));
    let source = |file| {
        format!(
            "#[cfg_attr(windows, path = \"w.rs\")] #[cfg_attr(unix, path = \"{file}.rs\")] mod os;"
        )
    };
    assert_functions(
        &affected_by(&shared, "src/lib.rs", &source("u"), &source("v")),
        &["src/u.rs u", "src/v.rs v", "src/w.rs w"],
    );
}
