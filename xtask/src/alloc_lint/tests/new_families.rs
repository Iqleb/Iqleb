use super::{all_sites, scanned, unbounded};
use crate::alloc_lint::sites::Family;

#[test]
fn a_collected_range_with_a_variable_end_is_flagged() {
    let cases = [
        "let v: Vec<_> = (0..count).map(|_| read(p)).collect();",
        "let v = (0..n).map(f).collect::<Vec<_>>();",
        "let v = (0..=n).collect::<Vec<u32>>();",
        "let v = (0..n).rev().collect::<Vec<_>>();",
        "let v = (a..b).collect::<Vec<_>>();",
        "let v = (0..n).map(f).collect::<Result<Vec<_>, _>>()?;",
        "let (a, b): (Vec<_>, Vec<_>) = (0..n).map(f).unzip();",
        "let v = (0..n)\n    .map(|i| {\n        i + 1\n    })\n    .collect::<Vec<_>>();",
        "let v = Vec::from_iter(0..n);",
        "let v = Vec::<u8>::from_iter(0..n);",
        "out.extend(0..n);",
        "out.extend((0..n).map(f));",
        "let v = Vec::from_iter((0..n).map(f));",
        "o.append(&mut (0..n).collect());",
        "o.append(&mut (0..n).map(f).collect::<Vec<_>>());",
    ];
    for source in cases {
        assert_eq!(unbounded(source), vec![Family::Collect], "{source}");
    }
}

#[test]
fn a_collected_range_with_a_bounded_end_is_not_flagged() {
    let cases = [
        "let v = (0..16).collect::<Vec<_>>();",
        "let v = (0..CAP).map(f).collect::<Vec<_>>();",
        "let v = (0..n.min(CAP)).collect::<Vec<_>>();",
        "let v = Vec::from_iter(0..4);",
        "out.extend(0..LIMIT);",
        "let s = ('a'..='z').collect::<String>();",
        "let s = ('\\u{0}'..'\\u{10}').collect::<String>();",
    ];
    for source in cases {
        assert!(unbounded(source).is_empty(), "{source}");
        assert_eq!(all_sites(source).len(), 1, "{source}");
    }
}

#[test]
fn a_range_that_is_not_collected_is_not_a_site() {
    let cases = [
        "for i in (0..n) { total += i; }",
        "for i in 0..n { total += i; }",
        "let t: u64 = (0..n).map(f).sum();",
        "(0..n).for_each(f);",
        "let w = foo(0..n);",
        "let w = v.splice(0..0, items);",
        "let (a, ..) = tuple;",
        "let s = &bytes[0..n];",
        "let r = Some(0..n);",
        "let p = (x, 0..n).1.collect::<Vec<_>>();",
        "let v = (..n).collect::<Vec<_>>();",
    ];
    for source in cases {
        assert!(all_sites(source).is_empty(), "{source}");
    }
}

#[test]
fn zeroed_and_uninit_constructors_are_flagged_for_a_variable_size() {
    let cases = [
        "let b = BytesMut::zeroed(n);",
        "let b = Box::<[u8]>::new_uninit_slice(n);",
        "let b = Box::<[u8]>::new_zeroed_slice(count);",
        "let b = bytes::BytesMut::zeroed(len + 1);",
    ];
    for source in cases {
        assert_eq!(unbounded(source), vec![Family::Zeroed], "{source}");
    }
}

#[test]
fn zeroed_and_uninit_constructors_with_a_bounded_size_pass() {
    for source in [
        "let b = BytesMut::zeroed(16);",
        "let b = Box::<[u8]>::new_uninit_slice(CAP);",
        "let b = Box::new_zeroed_slice(n.min(CAP));",
    ] {
        assert!(unbounded(source).is_empty(), "{source}");
        assert_eq!(all_sites(source).len(), 1, "{source}");
    }
}

#[test]
fn a_function_or_method_named_zeroed_is_not_a_constructor_site() {
    for source in [
        "let c = zeroed(column);",
        "let c = value.zeroed(n);",
        "let s = unsafe { std::mem::zeroed() };",
        "fn zeroed(n: usize) {}",
    ] {
        assert!(all_sites(source).is_empty(), "{source}");
    }
}

#[test]
fn repeat_take_is_flagged_across_closure_braces_and_statements() {
    let cases = [
        "let v: Vec<u8> = std::iter::repeat_with(|| { 0u8 }).take(n).collect();",
        "let v: Vec<u8> = std::iter::repeat(0u8).map(|x| { x + 1 }).take(n).collect();",
        "let it = std::iter::repeat(0u8); let v: Vec<u8> = it.take(n).collect();",
        "fn f() { let mut it = std::iter::repeat_with(|| { 1 }); let v: Vec<u8> = it.take(n).collect(); }",
        "let v: Vec<u8> = std::iter::repeat(0u8)\n    .map(|x| {\n        x\n    })\n    .take(n)\n    .collect();",
    ];
    for source in cases {
        assert_eq!(unbounded(source), vec![Family::Repeat], "{source}");
    }
}

#[test]
fn repeat_take_with_a_bounded_count_passes_across_braces_and_statements() {
    let cases = [
        "let v: Vec<u8> = std::iter::repeat_with(|| { 0u8 }).take(PAD).collect();",
        "let it = std::iter::repeat(0u8); let v: Vec<u8> = it.take(16).collect();",
        "fn f() { let mut it = std::iter::repeat(0u8); let v: Vec<u8> = it.by_ref().take(PAD).collect(); }",
        "let v: Vec<u8> = std::iter::repeat(0u8).map(|x| { x }).take(n.min(CAP)).collect();",
    ];
    for source in cases {
        assert!(unbounded(source).is_empty(), "{source}");
        assert_eq!(all_sites(source).len(), 1, "{source}");
    }
}

#[test]
fn a_take_on_something_that_is_not_a_repeat_is_still_not_a_site() {
    for source in [
        "let it = values.iter(); let v: Vec<_> = it.take(n).collect();",
        "let v: Vec<_> = (0..CAP).map(|x| { x }).take(n).collect();",
    ] {
        assert!(
            all_sites(source)
                .iter()
                .all(|site| site.0 != Family::Repeat),
            "{source}"
        );
    }
}

#[test]
fn read_to_end_through_a_local_limited_reader_is_judged_by_its_limit() {
    let bounded = "fn f(r: R) { let limited = r.take(CAP); limited.read_to_end(&mut v)?; }";
    assert!(unbounded(bounded).is_empty());
    let sized = "fn f(r: R, n: u64) { let limited = r.take(n); limited.read_to_end(&mut v)?; }";
    assert_eq!(unbounded(sized), vec![Family::ReadToEnd]);
    let braces = "fn f(r: R) { r.by_ref().take(CAP).read_to_end(&mut v)?; }";
    let by_ref =
        "fn f(r: R, n: u64) { let mut lim = r.take(n); lim.by_ref().read_to_end(&mut v)?; }";
    assert_eq!(unbounded(by_ref), vec![Family::ReadToEnd]);
    let by_ref_bounded =
        "fn f(r: R) { let mut lim = r.take(CAP); lim.by_ref().read_to_end(&mut v)?; }";
    assert!(unbounded(by_ref_bounded).is_empty());
    assert!(unbounded(braces).is_empty());
    let loose =
        "fn f(r: R, n: u64) { r.by_ref().take(n); other.take(CAP); r.read_to_end(&mut v)?; }";
    assert_eq!(unbounded(loose), vec![Family::ReadToEnd]);
}

#[test]
fn every_new_family_is_exempt_in_test_code() {
    let body = "fn t(n: usize) { let _ = (0..n).collect::<Vec<_>>(); let _ = Vec::from_iter(0..n); let _ = BytesMut::zeroed(n); let _ = std::iter::repeat_with(|| { 0 }).take(n).count(); }";
    let in_cfg_test = format!("#[cfg(test)]\nmod tests {{\n    {body}\n}}\n");
    assert!(scanned(&[("core/src/a.rs", &in_cfg_test)]).is_empty());
    let declared = [
        ("core/src/b.rs", "#[cfg(test)]\nmod tests;\n"),
        ("core/src/b/tests.rs", body),
        ("iqleb-image/src/tests/c.rs", body),
    ];
    assert!(scanned(&declared).is_empty());
    let product = scanned(&[("core/src/d.rs", body)]);
    assert_eq!(product.len(), 4);
}
