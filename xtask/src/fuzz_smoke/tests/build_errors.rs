use crate::fuzz_smoke::tools::build_errors;

#[test]
fn a_linker_error_is_shown_without_the_command_line() {
    let output = "   Compiling planted-fuzz v0.0.0\n\
                  error: linking with `rust-lld.exe` failed: exit code: 1\n\
                  \x20 = note: \"rust-lld.exe\" \"/NOLOGO\" \"a.o\"\n\
                  \x20 = note: rust-lld: error: could not open 'rt.asan.a'\n\
                  error: could not compile `planted-fuzz`\n";
    assert_eq!(
        build_errors(output),
        "\n  error: linking with `rust-lld.exe` failed: exit code: 1\
         \n  = note: rust-lld: error: could not open 'rt.asan.a'\
         \n  error: could not compile `planted-fuzz`"
    );
}

#[test]
fn an_msvc_linker_error_is_shown_in_any_display_language() {
    for line in [
        "LINK : fatal error LNK1104: cannot open file 'a.exe'",
        "LINK : schwerwiegender Fehler LNK1104: Datei kann nicht ge\u{f6}ffnet werden",
    ] {
        assert_eq!(build_errors(line), format!("\n  {line}"));
    }
}

#[test]
fn a_long_list_of_errors_is_cut_at_ten_lines() {
    let output = "error[E0308]: mismatched types\n".repeat(25);
    assert_eq!(build_errors(&output).lines().count(), 11);
}

#[test]
fn output_without_an_error_adds_nothing() {
    assert_eq!(build_errors("   Compiling a v0.0.0\nwarning: unused\n"), "");
}

#[test]
fn an_error_of_the_c_compiler_or_of_cargo_fuzz_is_shown() {
    for line in [
        "FuzzerMain.cpp(1): fatal error C1083: Cannot open include file: 'a.h'",
        "Error: failed to build fuzz script",
    ] {
        assert_eq!(build_errors(line), format!("\n  {line}"));
    }
}
