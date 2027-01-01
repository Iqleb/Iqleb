use super::support::{affected_by, labels};

const USER: &str = "fn all() { Reason::ALL } fn first() { other(First) } fn kinds() { Kind::ALL } \
                    fn listed() { NAMES } fn method() { Kind::of(1) } fn ids() { cfg }";

fn affected(path: &str, items: &str, call: &str) -> Vec<String> {
    let definition = format!(
        "macro_rules! ids {{ ($name:ident $($rest:tt)*) => {{ {items} }}; }} \
                 macro_rules! others {{ () => {{ ids!() }}; }}"
    );
    let shared = [("src/b.rs", USER), ("src/m.rs", definition.as_str())];
    let source = |id| call.replace("ID", id);
    let affected = affected_by(&shared, path, &source("1"), &source("2"));
    assert_eq!(affected.everything, [""; 0]);
    let functions = labels(&affected.functions).into_iter();
    functions.filter(|key| !key.ends_with("Call")).collect()
}

#[test]
fn a_changed_call_reaches_the_functions_that_its_macro_generates() {
    let items = "impl Kind { fn id(&self) { $($rest)* } }";
    for path in ["src/a.rs", "core/tests/a.rs"] {
        assert_eq!(
            affected(path, items, "ids!(Reason ID);"),
            ["src/m.rs |macro ids"]
        );
    }
}

#[test]
fn a_changed_call_reaches_the_users_of_what_its_macro_declares() {
    for (items, user) in [
        ("enum $name { First }", "all"),
        ("const $name: u8 = 1;", "all"),
        ("impl Gone { const $name: u8 = 1; }", "all"),
        ("const NAMES: u8 = 1;", "listed"),
        ("impl Kind { const ALL: u8 = 1; }", "kinds"),
        ("impl Kind { fn id() {} const ALL: u8 = 1; }", "kinds"),
        ("impl Gone { fn id() {} } const NAMES: u8 = 1;", "listed"),
        ("impl Named for Kind { const ALL: u8 = 1; }", "kinds"),
        ("impl Kind { const fn of(n: u8) {} }", "method"),
    ] {
        let user = format!("src/b.rs {user}");
        let expected = [user.as_str(), "src/m.rs |macro ids"];
        for call in [
            "ids!(Reason { First = ID });",
            "#[cfg(First)] ids! { Reason, [First: ID] }",
        ] {
            assert_eq!(affected("src/a.rs", items, call), expected, "{items}");
        }
    }
    let both = affected("src/a.rs", "enum Kind { First }", "ids!(Reason ID);");
    assert_eq!(
        both,
        ["src/b.rs kinds", "src/b.rs method", "src/m.rs |macro ids"]
    );
}

#[test]
fn a_changed_call_pairs_the_method_calls_of_a_generated_constant_function() {
    let shared = [
        ("src/b.rs", "fn call(kind: Kind) { kind.next() }"),
        (
            "src/m.rs",
            "macro_rules! ids { ($n:expr) => { impl Kind { const fn next(self) { $n } } }; }",
        ),
    ];
    let affected = affected_by(&shared, "src/a.rs", "ids!(1);", "ids!(2);");
    let pair = &affected.pairs[&("Kind".to_string(), "next".to_string())];
    assert_eq!(labels(&pair.mentioning_method), ["src/b.rs call"]);
}
