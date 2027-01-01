use super::support::{affected_by, affected_with, assert_functions};

#[test]
fn a_changed_constant_affects_its_users_and_those_of_constants_built_from_it() {
    let shared = [(
        "src/b.rs",
        "use crate::a::{BASE, LIMIT}; fn direct() { BASE } fn indirect() { LIMIT } fn other() {}",
    )];
    let source = |base| format!("pub const BASE: u8 = {base}; pub const LIMIT: u8 = BASE * 2;");
    assert_functions(
        &affected_by(&shared, "src/a.rs", &source(1), &source(2)),
        &["src/b.rs direct", "src/b.rs indirect"],
    );
}

#[test]
fn every_way_to_use_an_indirect_constant_counts() {
    for usage in [
        "0..LIMIT",
        "&all[..LIMIT]",
        "0..=LIMIT",
        "f(LIMIT)",
        "match a { a::LIMIT => 1 }",
        "format!(\"{LIMIT}\")",
        "format!(\"{a:>LIMIT$}\")",
        "format!(\"{a:1$.LIMIT$}\")",
    ] {
        let source = |base| {
            format!("const BASE: u8 = {base}; const LIMIT: u8 = BASE; fn call() {{ {usage} }}")
        };
        let affected = affected_by(&[], "src/a.rs", &source(1), &source(2));
        assert_functions(&affected, &["src/a.rs call"]);
    }
}

#[test]
fn a_private_constant_reaches_child_modules_only() {
    let shared = [
        ("src/a/tests.rs", "use super::*; fn check() { LIMIT }"),
        ("src/a_tests.rs", "use super::*; fn check() { LIMIT }"),
        ("src/b.rs", "const LIMIT: u8 = 9; fn other() { LIMIT }"),
    ];
    let source =
        |limit| format!("const LIMIT: u8 = {limit}; mod tests; #[path = \"a_tests.rs\"] mod more;");
    assert_functions(
        &affected_by(&shared, "src/a.rs", &source(1), &source(2)),
        &["src/a/tests.rs check", "src/a_tests.rs check"],
    );
}

#[test]
fn a_trait_constant_reaches_other_files() {
    let shared = [(
        "src/b.rs",
        "use crate::a::Shape; fn call<T: Shape>() { T::SIDES }",
    )];
    let source = |n| format!("const N: u8 = {n}; pub trait Shape {{ const SIDES: u8 = N; }}");
    assert_functions(
        &affected_by(&shared, "src/a.rs", &source(1), &source(2)),
        &["src/b.rs call"],
    );
}

#[test]
fn an_associated_constant_affects_users_through_the_type_and_its_aliases() {
    let shared = [(
        "src/b.rs",
        "use crate::a::Item as Entry; type Other = Entry; \
         fn named() { a::Item::MAX } fn renamed() { Entry::MAX } fn aliased() { Other::MAX } \
         fn unrelated() { u8::MAX }",
    )];
    let source =
        |n| format!("const N: u8 = {n}; pub struct Item; impl Item {{ pub const MAX: u8 = N; }}");
    assert_functions(
        &affected_by(&shared, "src/a.rs", &source(1), &source(2)),
        &["src/b.rs aliased", "src/b.rs named", "src/b.rs renamed"],
    );
}

#[test]
fn a_changed_function_affects_all_users_of_a_static_it_can_mutate() {
    let shared = [(
        "src/b.rs",
        "use crate::a::COUNT; fn read() { COUNT.load() }",
    )];
    for (declaration, expected) in [
        ("pub static COUNT: AtomicU8 = AtomicU8::new(0);", 3),
        ("pub static mut COUNT: u8 = 0;", 3),
        (
            "thread_local! { pub(crate) static COUNT: Cell<u8> = const { Cell::new(0) }; }",
            3,
        ),
        ("pub static COUNT: u8 = 0;", 1),
    ] {
        let source =
            |step| format!("{declaration} fn add() {{ COUNT; {step} }} fn reset() {{ COUNT }}");
        let affected = affected_by(&shared, "src/a.rs", &source(1), &source(2));
        let all = ["src/a.rs add", "src/a.rs reset", "src/b.rs read"];
        assert_functions(&affected, &all[..expected]);
    }
}

#[test]
fn a_changed_macro_affects_its_users_in_every_file() {
    let shared = [(
        "src/b.rs",
        "use crate::a::twice; fn call() { twice!(1) } fn other() {}",
    )];
    let source =
        |n| format!("macro_rules! twice {{ ($a:expr) => {{ $a * {n} }}; }} pub(crate) use twice;");
    assert_functions(
        &affected_by(&shared, "src/a.rs", &source(2), &source(3)),
        &["src/b.rs call"],
    );
}

#[test]
fn a_changed_macro_call_affects_its_declarations_and_its_file() {
    let shared = [("src/b.rs", "fn call() { made() } fn other() {}")];
    let source = |n| format!("build! {{ fn made() {{ {n} }} }} fn beside() {{}}");
    assert_functions(
        &affected_by(&shared, "src/a.rs", &source(1), &source(2)),
        &["src/a.rs Call", "src/a.rs beside", "src/b.rs call"],
    );
}

#[test]
fn a_changed_included_file_affects_the_users_of_its_content() {
    let source = "const TEXT: &str = embed_str!(\"../data/list.txt\"); fn call() { TEXT } \
         fn direct() { embed_bytes!(\"list.txt\") } fn other() { \"list.txt\" }"
        .replace("embed", "include");
    let files = [("src/a.rs", source.as_str())];
    let affected = affected_with(&files, &files, &["data/list.txt"], &|_| true);
    assert_functions(&affected, &["src/a.rs call", "src/a.rs direct"]);
}

#[test]
fn an_embedded_source_file_is_followed_like_any_other_file() {
    let source = "fn call() { embed_str!(\"a.rs\") }".replace("embed", "include");
    let shared = [("src/b.rs", source.as_str())];
    let affected = affected_by(&shared, "src/a.rs", "fn a() {}", "fn a() { 1 }");
    assert_functions(&affected, &["src/a.rs a", "src/b.rs call"]);
}
