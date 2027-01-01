use super::super::shared_graph::*;
use super::*;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[test]
fn the_fuzz_targets_build_with_the_profile_of_the_workspace() {
    let sample = "[a]\nx = 1\n[profile.dev]\ndebug = 0\n\n[profile.dev.package]\nsyn.opt-level = 0\n[profile.release]\nlto = true\n";
    assert_eq!(
        dev_profile(sample),
        "[profile.dev]\ndebug = 0\n\n[profile.dev.package]\nsyn.opt-level = 0\n"
    );

    let manifest = std::fs::read_to_string(root().join("Cargo.toml")).unwrap();
    let profile = dev_profile(&manifest);
    for line in [
        "debug = \"line-tables-only\"",
        "debug = 0",
        "opt-level = 2",
        "syn.opt-level = 0",
    ] {
        assert!(profile.lines().any(|given| given == line), "{line}");
    }
    assert!(!profile.contains("lto"));
    assert_eq!(FUZZ_TARGETS_ARGS.last(), Some(&"--config"));
}

#[test]
fn the_fuzzing_library_is_compiled_in_the_graph_of_the_test_step() {
    let mut args: Vec<&str> = FUZZ_LIB_ARGS.to_vec();
    args.retain(|arg| !["--test", "fuzz_conversions", "--no-run"].contains(arg));
    let mut test: Vec<&str> = FULL_TEST_ARGS.to_vec();
    test.retain(|arg| *arg != "--no-fail-fast");
    let features = args.pop().unwrap();

    assert_eq!(args, test[..test.len() - 1]);
    assert_eq!(features, "iqleb/ts-export,iqleb-core/fuzzing");
}

#[test]
fn the_generator_is_the_program_and_not_its_unit_tests() {
    let line = |name: &str, test: bool, exe: &str| {
        format!(
            r#"{{"reason":"compiler-artifact","target":{{"name":"{name}"}},"profile":{{"test":{test}}},"executable":"{exe}"}}"#
        )
    };
    let harness = line("gen-ipc-contract", true, "harness");
    let other = line("iqleb-app", false, "app");
    let wanted = line("gen-ipc-contract", false, "generator");

    assert_eq!(
        generator(
            &[&harness, &other, &wanted, "not json"]
                .map(String::from)
                .join("\n")
        ),
        Some("generator".to_string())
    );
    assert_eq!(generator(&[harness, other].join("\n")), None);
}

#[test]
fn the_reader_checks_keep_their_target_and_filters_in_the_graph_of_the_test_step() {
    let args = crate::independent_readers::cargo_args("independent_readers", &["soffice"]);

    let shared = reader_args(&args);

    assert_eq!(shared[..FULL_TEST_ARGS.len()], *FULL_TEST_ARGS);
    assert_eq!(
        shared[FULL_TEST_ARGS.len()..],
        [
            "--test",
            "independent_readers",
            "--",
            "--ignored",
            "soffice_"
        ]
    );
}
