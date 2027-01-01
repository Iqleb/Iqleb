use super::support::{affected_by, assert_functions, labels};

const SHARED: &[(&str, &str)] = &[(
    "src/b.rs",
    "fn use_row(row: Row) { row.size() } fn use_other(other: Other) { other.size() } \
     fn touch_only(row: Row) {} fn neither() {}",
)];

#[test]
fn a_changed_method_signature_pairs_its_callers_with_the_owner_type() {
    for visibility in ["pub", "pub(crate)", "#[allow(a)] pub"] {
        for generics in ["", "<F: Fn(u8)>"] {
            let source = |result| {
                format!("struct Row; impl Row {{ {visibility} fn size{generics}(&self) -> {result} {{}} }}")
            };
            let affected = affected_by(SHARED, "src/a.rs", &source("u8"), &source("u16"));
            assert_functions(&affected, &["src/a.rs  impl Row/size"]);
            let pair = &affected.pairs[&("Row".to_string(), "size".to_string())];
            assert_eq!(
                labels(&pair.mentioning_method),
                ["src/b.rs use_other", "src/b.rs use_row"]
            );
            assert_eq!(
                labels(pair.touching_owner.iter()),
                [
                    "src/a.rs  impl Row/size",
                    "src/b.rs touch_only",
                    "src/b.rs use_row"
                ]
            );
        }
    }
}

#[test]
fn a_changed_field_type_pairs_the_readers_of_the_field() {
    for (old, new, field) in [
        (
            "pub struct Row { a: u8, b: u8 }",
            "pub struct Row { a: u8, b: u16 }",
            "b",
        ),
        (
            "pub struct Row(u8, pub u8);",
            "pub struct Row(u8, pub u16);",
            "1",
        ),
        (
            "pub struct Row(fn() -> A, B<C, D>);",
            "pub struct Row(fn() -> A, B<C, E>);",
            "1",
        ),
    ] {
        let read = format!("fn read() {{ make().{field} }}");
        let affected = affected_by(&[("src/b.rs", &read)], "src/a.rs", old, new);
        let pairs: Vec<_> = affected.pairs.keys().collect();
        assert_eq!(pairs, [&("Row".to_string(), field.to_string())]);
        let pair = affected.pairs.values().next().unwrap();
        assert_eq!(labels(&pair.mentioning_method), ["src/b.rs read"]);
    }
}

#[test]
fn a_removed_method_is_no_trait_method_because_a_trait_method_calls_it() {
    let shared = [(
        "src/b.rs",
        "trait Shape { fn draw(&self) { self.size() } } fn call(row: T) { row.size() }",
    )];
    let affected = affected_by(&shared, "src/a.rs", "impl Row { fn size(&self) {} }", "");
    assert_functions(&affected, &["src/a.rs  impl Row/size"]);
}
