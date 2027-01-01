use super::support::{affected_by, assert_functions};

const CALLERS: &[(&str, &str)] = &[
    ("core/src/lib.rs", "mod far; mod a;"),
    (
        "core/src/far.rs",
        "fn far(row: &Row) { Row::make(); b::near() }",
    ),
    (
        "core/src/a.rs",
        "mod b; fn above() { Row::make(); b::near() }",
    ),
    ("core/src/a/c.rs", "fn beside() { Row::make(); b::near() }"),
    ("core/src/a/b/d.rs", "fn below() { Row::make(); b::near() }"),
    ("core/tests/t.rs", "fn outside() { Row::make(); b::near() }"),
];
const BELOW: &str = "core/src/a/b/d.rs below";
const IN_A: [&str; 3] = [BELOW, "core/src/a.rs above", "core/src/a/c.rs beside"];

#[track_caller]
fn assert_callers(visibility: &str, callers: &[&str]) {
    let method = format!("struct Row; impl Row {{ {visibility} fn make() {{}} }}");
    let function = format!("{visibility} fn near() {{}}");
    for (old, own) in [
        (method, "core/src/a/b.rs  impl Row/make"),
        (function, "core/src/a/b.rs near"),
    ] {
        let new = old.replace("()", "() -> u8");
        let affected = affected_by(CALLERS, "core/src/a/b.rs", &old, &new);
        let mut expected = [&[own], callers].concat();
        expected.sort_unstable();
        assert_functions(&affected, &expected);
    }
}

#[test]
fn only_the_files_that_see_a_function_can_call_it() {
    assert_callers("", &[BELOW]);
    assert_callers("pub(self)", &[BELOW]);
    for visibility in ["pub(super)", "pub(in super)", "pub(in crate::a)"] {
        assert_callers(visibility, &IN_A);
    }
    for visibility in ["pub(crate)", "pub(in super::super)"] {
        assert_callers(visibility, &[&IN_A[..], &["core/src/far.rs far"]].concat());
    }
}

#[test]
fn a_function_seen_from_an_unknown_place_can_be_called_anywhere() {
    let everywhere = [
        &IN_A[..],
        &["core/src/far.rs far", "core/tests/t.rs outside"],
    ]
    .concat();
    for visibility in ["pub", "pub(in crate::missing)", "pub(in other::a)"] {
        assert_callers(visibility, &everywhere);
    }
}

#[test]
fn a_file_that_a_test_program_mounts_is_seen_from_there() {
    let mounted = "#[path = \"../src/kit.rs\"] mod kit; fn call() { kit::made() }";
    let shared = [
        ("core/src/lib.rs", "mod kit;"),
        ("core/tests/t.rs", mounted),
    ];
    for visibility in ["pub(crate)", "pub(super)"] {
        let old = format!("{visibility} fn made() {{}}");
        let new = old.replace("()", "() -> u8");
        assert_functions(
            &affected_by(&shared, "core/src/kit.rs", &old, &new),
            &["core/src/kit.rs made", "core/tests/t.rs call"],
        );
    }
}

#[test]
fn a_macro_of_another_file_reaches_a_private_method() {
    let shared = [(
        "src/lib.rs",
        "macro_rules! ask { ($r:expr) => { $r.secret() } } mod a;",
    )];
    let old = "struct Row; impl Row { fn secret(&self) {} } fn call() { ask!(Row) }";
    let affected = affected_by(
        &shared,
        "src/a.rs",
        old,
        &old.replace("&self)", "&self) -> u8"),
    );
    assert_functions(&affected, &["src/a.rs  impl Row/secret", "src/a.rs call"]);
}
