use super::*;

fn quoted(line: &str) -> Option<String> {
    line.split('"').nth(1).map(str::to_string)
}

fn workspace_member_paths(manifest: &str) -> Vec<String> {
    manifest
        .lines()
        .skip_while(|line| !line.starts_with("members"))
        .skip(1)
        .take_while(|line| !line.starts_with(']'))
        .filter_map(quoted)
        .inspect(|member| {
            assert!(
                !member.contains(['*', '?', '[']),
                "workspace member \"{member}\" is a glob, which this listing reads as one literal path: resolve it to its package directories here before comparing with FMT_PACKAGES"
            )
        })
        .collect()
}

#[test]
#[should_panic(expected = "workspace member \"crates/*\" is a glob")]
fn a_glob_workspace_member_fails_the_member_listing_by_name() {
    workspace_member_paths("[workspace]\nmembers = [\n    \"core\",\n    \"crates/*\",\n]\n");
}

#[test]
fn the_fmt_step_names_every_workspace_member_and_no_other_package() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let mut members: Vec<String> = workspace_member_paths(&manifest)
        .into_iter()
        .map(|member| {
            let manifest = std::fs::read_to_string(root.join(member).join("Cargo.toml")).unwrap();
            manifest
                .lines()
                .find(|line| line.starts_with("name"))
                .and_then(quoted)
                .unwrap()
        })
        .collect();
    let mut named: Vec<String> = FMT_PACKAGES.iter().map(|name| name.to_string()).collect();
    members.sort();
    named.sort();

    assert_eq!(named, members);
    for package in FMT_PACKAGES {
        assert_eq!(
            fmt_check_args(package),
            ["fmt", "-p", package, "--", "--check"]
        );
    }
}

#[test]
fn profile_step_sets_and_clippy_depth_are_explicit() {
    assert_eq!(
        Profile::Fast.steps(),
        [
            "fmt",
            "frontend-formats",
            "site-data",
            "agent-skills",
            "agent-parity",
            "docs-lint",
            "conflict-markers",
            "test-hygiene",
            "alloc-lint",
            "module-graph",
            "registration",
            "typecheck",
            "clippy",
            "ipc-contract",
            "ipc-contract-tests",
        ]
    );
    assert_eq!(
        Profile::Full.steps(),
        [
            "fmt",
            "clippy",
            "clippy-features",
            "test",
            "closure-copies",
            "ipc-contract",
            "msrv",
            "fuzzing-build",
            "api-surface",
            "typecheck",
            "frontend",
            "node-script-tests",
            "gui-smoke",
            "docs-lint",
            "conflict-markers",
            "test-hygiene",
            "alloc-lint",
            "module-graph",
            "independent-readers",
            "mockdata",
            "test-registry",
            "deny",
            "lock-packages",
            "network-crates",
            "pe-imports",
            "third-party-notices",
            "other-platform"
        ]
    );
    assert!(!clippy_args(Profile::Fast).contains(&"--all-targets"));
    assert!(clippy_args(Profile::Full).contains(&"--all-targets"));
}

#[test]
fn full_test_step_runs_every_test_target() {
    assert!(FULL_TEST_ARGS.contains(&"--no-fail-fast"));
}

#[test]
fn full_test_step_runs_the_ipc_contract_suite_in_the_same_build() {
    assert!(FULL_TEST_ARGS
        .windows(2)
        .any(|pair| pair == ["--features", "iqleb/ts-export"]));
}

#[test]
fn node_lane_steps_report_skips_in_summary_order() {
    let repo = tempfile::tempdir().unwrap();
    let skip = ["--skip", "typecheck", "--skip", "frontend"].map(String::from);
    let ParseResult::Run(options) = parse_args(&skip).unwrap() else {
        panic!("expected a run");
    };
    let (results, output) = run_node_lane(repo.path(), &options, &Ok(Vec::new()));
    let names: Vec<&str> = results.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["typecheck", "frontend"]);
    assert!(results
        .iter()
        .all(|r| matches!(r.outcome, Outcome::Skip(_))));
    assert!(output.is_empty());
}

#[test]
fn captured_step_keeps_its_output_and_reports_a_failing_exit() {
    let repo = tempfile::tempdir().unwrap();
    let mut output = String::new();
    let error = run_captured(
        &mut output,
        repo.path(),
        "git",
        &["rev-parse", "--verify", "no-such-ref"],
    )
    .unwrap_err();
    assert!(error.contains("exited with code"), "{error}");
    assert!(
        output.starts_with("$ git rev-parse --verify no-such-ref\n"),
        "{output}"
    );
    assert!(
        output.len() > "$ git rev-parse --verify no-such-ref\n".len(),
        "{output}"
    );
}

#[test]
fn full_frontend_step_mirrors_the_ci_frontend_job() {
    let ci_yml = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows/ci.yml"),
    )
    .unwrap();
    let ci_scripts: Vec<&str> = ci_yml
        .lines()
        .skip_while(|line| *line != "  frontend:")
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with("   "))
        .filter_map(|line| line.trim().strip_prefix("run: pnpm "))
        .collect();
    assert_eq!(ci_scripts, [FRONTEND_SCRIPTS, &[GUI_SMOKE_SCRIPT]].concat());
}

#[test]
fn pnpm_scripts_name_the_install_command_when_node_modules_is_missing() {
    let repo = tempfile::tempdir().unwrap();
    let error = pnpm_dependencies(repo.path()).unwrap_err();
    assert!(error.contains("pnpm install --frozen-lockfile"), "{error}");
    std::fs::create_dir(repo.path().join("node_modules")).unwrap();
    assert!(pnpm_dependencies(repo.path()).is_ok());
}

#[test]
fn full_node_script_tests_step_mirrors_the_ci_job() {
    let ci_yml = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows/ci.yml"),
    )
    .unwrap();
    let ci_suites: Vec<&str> = ci_yml
        .lines()
        .skip_while(|line| *line != "  node-script-tests:")
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with("   "))
        .skip_while(|line| !line.trim().starts_with("node --test"))
        .flat_map(str::split_whitespace)
        .filter(|word| word.ends_with(".test.mjs"))
        .collect();
    assert_eq!(ci_suites, NODE_SCRIPT_TESTS);
    let gates =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/ci/gates.md"))
            .unwrap();
    let documented: Vec<&str> = gates
        .lines()
        .skip_while(|line| !line.starts_with("## `node-script-tests`"))
        .skip(1)
        .take_while(|line| *line != "---")
        .filter_map(|line| line.trim().strip_prefix("- `")?.strip_suffix('`'))
        .filter(|path| path.ends_with(".test.mjs"))
        .collect();
    assert_eq!(documented, NODE_SCRIPT_TESTS);
}

#[test]
fn node_script_tests_step_is_skippable() {
    let skip = ["--skip", "node-script-tests"].map(String::from);
    let ParseResult::Run(options) = parse_args(&skip).unwrap() else {
        panic!("expected a run");
    };
    assert_eq!(
        explicit_skip(&options, "node-script-tests").as_deref(),
        Some("--skip node-script-tests")
    );
}

#[test]
fn comment_only_merged_mode_runs_the_full_clippy_step() {
    let classifier = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../scripts/ci/comment-only.mjs"),
    )
    .unwrap();
    let clippy_args: Vec<&str> = classifier
        .lines()
        .find_map(|line| line.strip_prefix("export const CLIPPY_ARGS = ["))
        .and_then(|rest| rest.strip_suffix("];"))
        .expect("CLIPPY_ARGS in scripts/ci/comment-only.mjs")
        .split(", ")
        .map(|arg| arg.trim_matches('"'))
        .collect();
    assert_eq!(clippy_args, FULL_CLIPPY_ARGS);
}

#[test]
fn fast_summary_cannot_be_mistaken_for_pr_evidence() {
    assert_eq!(
        summary_heading(Profile::Fast),
        "=== fast development-check summary — not PR evidence ==="
    );
    assert_eq!(
        summary_heading(Profile::Full),
        "=== preflight summary — paste this into the PR body ==="
    );
}

#[test]
fn heavy_test_passes_build_core_test_targets_with_the_full_test_arguments() {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/Cargo.toml"))
            .unwrap();
    for targets in HEAVY_TEST_PASSES {
        let args = heavy_test_pass_args(targets);

        assert_eq!(args[..FULL_TEST_ARGS.len()], *FULL_TEST_ARGS);
        assert_eq!(args[FULL_TEST_ARGS.len()], "--no-run");
        for (pair, target) in args[FULL_TEST_ARGS.len() + 1..].chunks(2).zip(*targets) {
            assert_eq!(pair, ["--test", target]);
            assert!(
                manifest.contains(&format!("name = \"{target}\"")),
                "core/Cargo.toml has no test target {target}"
            );
        }
    }
}

#[test]
fn heavy_test_passes_never_build_two_of_the_three_largest_binaries_together() {
    let largest = [
        "integration_spreadsheets",
        "integration_media",
        "integration_text",
    ];
    for targets in HEAVY_TEST_PASSES {
        let together = targets.iter().filter(|t| largest.contains(t)).count();

        assert!(together <= 1, "{targets:?}");
    }
}

#[test]
fn heavy_test_passes_prebuild_every_core_registry_binary_but_media_once() {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/Cargo.toml"))
            .unwrap();
    let mut registries: Vec<&str> = manifest
        .lines()
        .filter_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"'))
        .filter(|name| name.starts_with("integration") && *name != "integration_media")
        .collect();
    let mut prebuilt = HEAVY_TEST_PASSES.concat();
    registries.sort_unstable();
    prebuilt.sort_unstable();

    assert_eq!(prebuilt, registries);
}

#[test]
fn only_the_full_test_command_gets_the_heavy_passes() {
    assert_eq!(heavy_test_passes(FULL_TEST_ARGS), HEAVY_TEST_PASSES);
    assert!(heavy_test_passes(IPC_CONTRACT_TEST_ARGS).is_empty());
}
