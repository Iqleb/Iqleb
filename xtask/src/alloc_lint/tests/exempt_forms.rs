use super::scanned;

const RAW: &str = "pub fn f(n: usize) -> Vec<u8> { Vec::with_capacity(n) }\n";

#[test]
fn a_site_in_plain_code_is_reported_with_its_line_text() {
    let found = scanned(&[("core/src/a.rs", RAW)]);
    assert_eq!(
        found,
        vec![(
            "core/src/a.rs".to_string(),
            "pub fn f(n: usize) -> Vec<u8> { Vec::with_capacity(n)".to_string()
        )]
    );
}

#[test]
fn a_cfg_test_module_block_is_exempt() {
    let source = format!(
        "{RAW}#[cfg(test)]\nmod tests {{\n    fn t(n: usize) {{ let _ = vec![0u8; n]; }}\n}}\n"
    );
    assert_eq!(scanned(&[("core/src/a.rs", &source)]).len(), 1);
}

#[test]
fn a_cfg_test_function_and_a_test_attribute_are_exempt() {
    let source = "#[cfg(test)]\nfn helper(n: usize) { let _ = vec![0u8; n]; }\n#[test]\nfn t(n: usize) { let _ = vec![0u8; n]; }\n";
    assert!(scanned(&[("core/src/a.rs", source)]).is_empty());
}

#[test]
fn cfg_all_test_is_exempt_but_cfg_any_and_cfg_not_test_are_not() {
    let exempt = "#[cfg(all(test, unix))]\nfn t(n: usize) { let _ = vec![0u8; n]; }\n";
    assert!(scanned(&[("core/src/a.rs", exempt)]).is_empty());
    let any =
        "#[cfg(any(test, feature = \"fuzzing\"))]\nfn t(n: usize) { let _ = vec![0u8; n]; }\n";
    assert_eq!(scanned(&[("core/src/a.rs", any)]).len(), 1);
    let not = "#[cfg(not(test))]\nfn t(n: usize) { let _ = vec![0u8; n]; }\n";
    assert_eq!(scanned(&[("core/src/a.rs", not)]).len(), 1);
}

#[test]
fn an_inner_cfg_test_attribute_exempts_the_whole_file() {
    let source = format!("#![cfg(test)]\n{RAW}");
    assert!(scanned(&[("core/src/a.rs", &source)]).is_empty());
}

#[test]
fn a_cfg_test_module_declaration_exempts_its_file_and_directory() {
    let files = [
        (
            "core/src/a.rs",
            "#[cfg(test)]\nmod tests;\n#[cfg(test)]\nmod cap_tests;\n",
        ),
        ("core/src/a/tests.rs", RAW),
        ("core/src/a/cap_tests.rs", RAW),
        ("core/src/a/tests/deep.rs", RAW),
        ("core/src/a/other.rs", RAW),
    ];
    let found = scanned(&files);
    assert_eq!(
        found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        vec!["core/src/a/other.rs"]
    );
}

#[test]
fn a_module_declaration_without_cfg_test_does_not_exempt_the_file() {
    let files = [
        ("core/src/a.rs", "mod tests;\n"),
        ("core/src/a/tests.rs", RAW),
    ];
    assert_eq!(scanned(&files).len(), 1);
}

#[test]
fn mod_rs_and_lib_rs_resolve_their_modules_beside_themselves() {
    let files = [
        ("core/src/b/mod.rs", "#[cfg(test)]\nmod tests;\n"),
        ("core/src/b/tests.rs", RAW),
        ("core/src/lib.rs", "#[cfg(test)]\nmod fixtures;\n"),
        ("core/src/fixtures.rs", RAW),
        ("core/src/main.rs", "#[cfg(test)]\nmod cases;\n"),
        ("core/src/cases.rs", RAW),
    ];
    assert!(scanned(&files).is_empty());
}

#[test]
fn tests_and_benches_directories_are_exempt() {
    let files = [
        ("core/src/tests/a.rs", RAW),
        ("core/src/x/benches/a.rs", RAW),
        ("iqleb-image/src/tests/a.rs", RAW),
    ];
    assert!(scanned(&files).is_empty());
}

#[test]
fn the_helper_module_is_exempt() {
    let files = [(crate::alloc_lint::HELPER_MODULE, RAW)];
    assert!(scanned(&files).is_empty());
}

#[test]
fn only_the_two_scan_roots_are_read() {
    let files = [
        ("core/tests/a.rs", RAW),
        ("cli/src/a.rs", RAW),
        ("iqleb-image/src/a.rs", RAW),
        ("core-formats/src/a.rs", RAW),
    ];
    let found = scanned(&files);
    assert_eq!(
        found.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(),
        vec!["iqleb-image/src/a.rs"]
    );
}

#[test]
fn a_site_after_a_cfg_test_item_is_still_reported() {
    let source = "#[cfg(test)]\nmod tests { fn t(n: usize) { let _ = vec![0u8; n]; } }\npub fn f(n: usize) { let _ = vec![0u8; n]; }\n";
    let found = scanned(&[("core/src/a.rs", source)]);
    assert_eq!(found.len(), 1);
    assert!(found[0].1.starts_with("pub fn f"));
}
