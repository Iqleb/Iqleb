use super::{all_sites, unbounded};
use crate::alloc_lint::sites::Family;

#[test]
fn every_family_is_flagged_for_a_non_literal_size() {
    let cases = [
        ("let v = Vec::<u8>::with_capacity(n);", Family::WithCapacity),
        ("let s = String::with_capacity(len);", Family::WithCapacity),
        (
            "let m = HashMap::with_capacity(count);",
            Family::WithCapacity,
        ),
        (
            "let v: Vec<u8> = Vec::with_capacity(h.n as usize);",
            Family::WithCapacity,
        ),
        ("let v = vec![0u8; n];", Family::VecRepeat),
        ("let v = vec![Vec::new(); rows];", Family::VecRepeat),
        ("v.reserve(n);", Family::Reserve),
        ("v.reserve_exact(n);", Family::Reserve),
        ("v.try_reserve(n)?;", Family::Reserve),
        ("v.resize(n, 0);", Family::Resize),
        ("v.resize_with(n, Vec::new);", Family::Resize),
        ("r.read_exact(&mut buf)?;", Family::ReadExact),
        ("r.read_exact(&mut self.buf)?;", Family::ReadExact),
        ("r.read_to_end(&mut out)?;", Family::ReadToEnd),
        ("r.read_to_string(&mut out)?;", Family::ReadToEnd),
        ("let p = \" \".repeat(n);", Family::Repeat),
        (
            "let p = std::iter::repeat(0u8).take(n).collect::<Vec<_>>();",
            Family::Repeat,
        ),
        ("let p = std::iter::repeat_n(0u8, n);", Family::Repeat),
    ];
    for (source, family) in cases {
        assert_eq!(unbounded(source), vec![family], "{source}");
    }
}

#[test]
fn bounded_sizes_are_found_but_not_flagged() {
    let cases = [
        "let v = Vec::with_capacity(16);",
        "let v = Vec::with_capacity(CAP);",
        "let v = Vec::with_capacity(n.min(CAP));",
        "let v = Vec::with_capacity(std::cmp::min(n, 4096));",
        "let v = vec![0u8; 4096];",
        "let v = vec![0u8; BLOCK * 2];",
        "v.reserve(8);",
        "v.resize(CAP, 0);",
        "let s = \"-\".repeat(20);",
        "let p = std::iter::repeat(0u8).take(PAD);",
        "let v = Vec::with_capacity(charged_repeat(budget, 1, n)?);",
    ];
    for source in cases {
        let found = all_sites(source);
        assert_eq!(found.len(), 1, "{source}");
        assert!(found[0].1, "{source}");
        assert!(unbounded(source).is_empty(), "{source}");
    }
}

#[test]
fn a_zero_argument_or_two_argument_reserve_is_not_an_allocation() {
    assert!(all_sites("let id = pdf.reserve();").is_empty());
    assert!(all_sites("self.reserve(&mut state, bytes);").is_empty());
    assert!(all_sites("fn reserve(&mut self, n: usize) {}").is_empty());
    assert!(all_sites("fn with_capacity(n: usize) -> Self {}").is_empty());
}

#[test]
fn read_exact_into_a_fixed_local_is_bounded() {
    let fixed = [
        "fn f(r: &mut impl Read) { let mut b = [0u8; 4]; r.read_exact(&mut b)?; }",
        "fn f(r: &mut impl Read) { let mut b: [u8; 8] = [0; 8]; r.read_exact(&mut b)?; }",
        "fn f(r: &mut impl Read) { let mut b = vec![0u8; 16]; r.read_exact(&mut b)?; }",
        "fn f(r: &mut impl Read) { r.read_exact(&mut [0u8; 2])?; }",
    ];
    for source in fixed {
        assert!(unbounded(source).is_empty(), "{source}");
    }
    let sized = [
        "fn f(r: &mut impl Read, n: usize) { let mut b = vec![0u8; n]; r.read_exact(&mut b)?; }",
        "fn f(r: &mut impl Read, b: &mut [u8]) { r.read_exact(&mut b)?; }",
        "fn f(r: &mut impl Read, n: usize) { let mut b = [0u8; 4]; g(); } fn h(r: &mut impl Read, mut b: Vec<u8>) { r.read_exact(&mut b)?; }",
    ];
    for source in sized {
        assert!(unbounded(source).contains(&Family::ReadExact), "{source}");
    }
}

#[test]
fn read_to_end_is_bounded_only_through_a_bounded_take() {
    assert!(unbounded("let n = r.take(CAP).read_to_end(&mut out)?;").is_empty());
    assert!(unbounded("r.by_ref().take(1 << 20).read_to_end(&mut out)?;").is_empty());
    assert_eq!(
        unbounded("r.take(limit).read_to_end(&mut out)?;"),
        vec![Family::ReadToEnd]
    );
    assert_eq!(
        unbounded("a.take(CAP);\nb.read_to_end(&mut out)?;"),
        vec![Family::ReadToEnd]
    );
}

#[test]
fn a_take_without_repeat_is_not_a_site() {
    assert!(all_sites("let head: Vec<_> = it.take(n).collect();").is_empty());
    assert!(all_sites("let r = file.take(n);").is_empty());
}

#[test]
fn from_utf8_is_not_an_allocation_site() {
    assert!(all_sites("let s = String::from_utf8(bytes)?;").is_empty());
    assert!(all_sites("let s = std::str::from_utf8(&buf[..n])?;").is_empty());
}

#[test]
fn text_inside_strings_chars_and_comments_is_ignored() {
    let source = r##"
        // v.resize(n, 0);
        /* nested /* vec![0; n] */ Vec::with_capacity(n) */
        let a = "Vec::with_capacity(n) \" vec![0; n]";
        let b = r#"v.reserve(n) " vec![0; n]"#;
        let c = '\'';
        let d: &'static str = "x";
        let e = b"v.resize(n, 0)";
    "##;
    assert!(all_sites(source).is_empty());
}

#[test]
fn a_lifetime_does_not_start_a_char_literal() {
    let source = "fn f<'a>(x: &'a [u8]) -> Vec<u8> { Vec::with_capacity(x.len()) }";
    assert_eq!(unbounded(source), vec![Family::WithCapacity]);
}

#[test]
fn multi_line_calls_are_one_site_with_the_size_on_a_later_line() {
    let source = "let v = Vec::with_capacity(\n    header\n        .count as usize,\n);";
    assert_eq!(unbounded(source), vec![Family::WithCapacity]);
    let bounded = "let v = Vec::with_capacity(\n    n.min(\n        MAX_ROWS,\n    ),\n);";
    assert!(unbounded(bounded).is_empty());
    let vec_form = "let v = vec![\n    0u8;\n    n\n];";
    assert_eq!(unbounded(vec_form), vec![Family::VecRepeat]);
}

#[test]
fn macro_rules_bodies_are_scanned_as_written() {
    let source = "macro_rules! buf { ($n:expr) => { vec![0u8; $n] }; () => { vec![0u8; 8] }; }";
    assert_eq!(unbounded(source), vec![Family::VecRepeat]);
    assert_eq!(all_sites(source).len(), 2);
    let reserve = "macro_rules! grow { ($v:ident, $n:expr) => { $v.reserve($n) }; }";
    assert_eq!(unbounded(reserve), vec![Family::Reserve]);
}

#[test]
fn nested_allocations_are_each_a_site() {
    let source = "let v = vec![Vec::with_capacity(n); m];";
    assert_eq!(
        unbounded(source),
        vec![Family::VecRepeat, Family::WithCapacity]
    );
}

#[test]
fn a_vec_literal_without_a_repeat_is_not_a_site() {
    assert!(all_sites("let v = vec![1, 2, 3];").is_empty());
    assert!(all_sites("let v: Vec<u8> = vec![];").is_empty());
}

#[test]
fn repeat_with_and_repeat_take_are_both_repeat_sites() {
    assert_eq!(
        unbounded("let p: Vec<u8> = std::iter::repeat_with(|| 0u8).take(n).collect();"),
        vec![Family::Repeat]
    );
    assert!(
        unbounded("let p: Vec<u8> = std::iter::repeat_with(|| 0u8).take(PAD).collect();")
            .is_empty()
    );
}

#[test]
fn a_quote_char_literal_does_not_start_a_string() {
    let source =
        "let q = '\"'; let v = Vec::with_capacity(n); let r = '\\\\'; let w = vec![0u8; m];";
    assert_eq!(
        unbounded(source),
        vec![Family::WithCapacity, Family::VecRepeat]
    );
}
