use crate::fuzz_smoke::run;

#[test]
fn both_help_flags_print_usage_instead_of_parsing() {
    for flag in ["--help", "-h"] {
        assert_eq!(run(&[flag.to_string()]), Ok(()), "{flag}");
    }
    assert!(run(&["--minutes".to_string()]).is_err());
}
