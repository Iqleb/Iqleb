use super::items::{parse, Kind};

fn keys(text: &str) -> Vec<String> {
    let file = parse(text);
    assert_eq!(file.unparsed_line, None, "{text}");
    file.items.into_iter().map(|item| item.key).collect()
}

#[test]
fn each_item_form_has_its_kind_and_key() {
    let cases = [
        (
            "pub(crate) fn a<T: Fn(u8)>() -> [u8; 4] {}",
            Kind::Fn,
            "|fn a",
        ),
        ("pub async unsafe extern \"C\" fn a() {}", Kind::Fn, "|fn a"),
        ("const unsafe fn a() {}", Kind::ConstFn, "|fn a"),
        ("const A: [u8; 2] = { [1; 2] };", Kind::Value, "|value A"),
        ("static mut A: u8 = 1;", Kind::Static, "|value A"),
        ("type A<T> = Vec<T>;", Kind::Alias, "|type A"),
        ("struct r#A(u8);", Kind::Type, "|type A"),
        ("union A { a: u8 }", Kind::Type, "|type A"),
        ("unsafe trait A: B {}", Kind::Trait, "|type A"),
        (
            "impl<T> A for B<T> {}",
            Kind::Impl,
            "| impl < T > A for B < T >",
        ),
        ("mod a;", Kind::Mod, "|mod a"),
        ("use a::{b, c};", Kind::Use, "| Use"),
        ("extern crate a;", Kind::Extern, "| Extern"),
        ("unsafe extern \"C\" { fn a(); }", Kind::Extern, "| Extern"),
        ("macro_rules! a { () => {}; }", Kind::Macro, "|macro a"),
        ("a::b!(c);", Kind::MacroCall, "| Call"),
        ("#![no_std]", Kind::InnerAttribute, "| Inner"),
    ];
    for (text, kind, key) in cases {
        let file = parse(text);
        let found: Vec<_> = file
            .items
            .iter()
            .map(|i| (i.kind, i.key.as_str()))
            .collect();
        assert_eq!(found, [(kind, key)], "{text}");
        assert_eq!(file.unparsed_line, None, "{text}");
    }
}

#[test]
fn members_carry_the_keys_of_their_containers() {
    let text = "mod a { impl B { const C: u8 = 1; fn d(&self) {} } trait E { fn f(); } }";
    assert_eq!(
        keys(text),
        [
            "|mod a",
            "mod a/| impl B",
            "mod a/ impl B/|value C",
            "mod a/ impl B/|fn d",
            "mod a/|type E",
            "mod a/type E/|fn f",
        ]
    );
}

#[test]
fn repeated_keys_are_numbered() {
    assert_eq!(
        keys("#[cfg(a)] fn b() {} #[cfg(c)] fn b() {} impl D {} impl D { fn e() {} }"),
        [
            "|fn b",
            "|fn b#2",
            "| impl D",
            "| impl D#2",
            " impl D#2/|fn e"
        ]
    );
}

#[test]
fn attributes_and_documentation_belong_to_the_next_item() {
    let file = parse("/// a\n#[b(c, d = \"]\")]\n/// e\npub fn f() {\n}\n");
    let items: Vec<_> = file.items.iter().map(|i| (i.lines, i.public)).collect();
    assert_eq!(items, [((1, 5), true)]);
}

#[test]
fn inner_attributes_after_module_documentation_stand_alone() {
    assert_eq!(
        keys("//! a\n#![forbid(b)]\n#![no_std]\nfn c() {}"),
        ["| Inner", "| Inner#2", "|fn c"]
    );
}

#[test]
fn malformed_text_never_panics() {
    let cases = [
        "fn",
        "fn a",
        "fn a(",
        "impl",
        "impl {",
        "pub",
        "pub(",
        "#",
        "#[",
        "#!",
        "#![",
        "a!",
        "a!(",
        "macro_rules!",
        "macro_rules! a",
        "const",
        "static mut",
        "struct",
        "mod a {",
        "mod a { fn",
        "extern",
        "}",
        ")",
        "use a::{",
        "trait A { ;",
        "unsafe",
        "a::b",
        "mod a { b! }",
    ];
    for text in cases {
        parse(text);
    }
}

#[test]
fn an_unknown_form_reports_its_line() {
    assert_eq!(parse("fn a() {}\n= b;\n").unparsed_line, Some(2));
}
