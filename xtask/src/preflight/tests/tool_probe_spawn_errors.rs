use super::*;

fn unstartable_program() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("package.json"), "{}").unwrap();
    dir
}

fn options(args: &[&str]) -> Options {
    let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    match parse_args(&args).unwrap() {
        ParseResult::Run(options) => options,
        ParseResult::Help => unreachable!(),
    }
}

#[test]
fn a_rustc_that_cannot_start_reports_its_os_error_not_a_missing_target() {
    let program = unstartable_program();
    let rustc = program.path().to_str().unwrap();
    let error = other_platform::target_installed(program.path(), rustc, "x86_64-pc-windows-gnu")
        .unwrap_err();
    assert!(error.contains("os error"), "{error}");
    assert!(error.contains(rustc), "{error}");
}

#[test]
fn a_pnpm_that_cannot_start_reports_its_os_error_not_a_skip() {
    let program = unstartable_program();
    let pnpm = program.path().to_str().unwrap();
    let error = pnpm_available(program.path(), pnpm).unwrap_err();
    assert!(error.contains("os error"), "{error}");
    assert!(error.contains(pnpm), "{error}");
}

#[test]
fn a_missing_rustc_or_pnpm_is_still_a_missing_tool() {
    let program = unstartable_program();
    let missing = program.path().join("missing");
    let missing = missing.to_str().unwrap();
    assert_eq!(
        other_platform::target_installed(program.path(), missing, "x86_64-pc-windows-gnu"),
        Ok(false)
    );
    assert_eq!(pnpm_available(program.path(), missing), Ok(false));
}

#[test]
fn a_rustc_spawn_error_fails_the_other_platform_gate_unless_the_step_is_skipped() {
    let changed = Ok(vec!["a.rs".to_string()]);
    let error = || Err("could not start rustc: os error 13".to_string());
    assert!(matches!(
        other_platform_gate_for(&options(&[]), &changed, error()),
        other_platform::Gate::Fail(reason) if reason.contains("os error 13")
    ));
    assert!(matches!(
        other_platform_gate_for(&options(&["--skip", "other-platform"]), &changed, error()),
        other_platform::Gate::Skip(_)
    ));
}

#[test]
fn pnpm_is_probed_with_its_version_flag_only_where_a_package_json_is() {
    let program = unstartable_program();
    assert_eq!(pnpm_available(program.path(), "git"), Ok(true));
    let empty = tempfile::tempdir().unwrap();
    let unstartable = program.path().to_str().unwrap();
    assert_eq!(pnpm_available(empty.path(), unstartable), Ok(false));
}

#[test]
fn typecheck_skips_without_pnpm_runs_with_it_and_carries_a_spawn_error() {
    assert!(typecheck_pnpm_skip(Ok(false))
        .unwrap()
        .is_some_and(|reason| reason.contains("no pnpm")));
    assert_eq!(typecheck_pnpm_skip(Ok(true)), Ok(None));
    assert_eq!(
        typecheck_pnpm_skip(Err("could not start pnpm: os error 13".to_string())),
        Err("could not start pnpm: os error 13".to_string())
    );
}

#[test]
fn a_uv_that_cannot_start_reports_its_os_error_not_a_missing_uv() {
    let program = unstartable_program();
    let uv = program.path().to_str().unwrap();
    let error = uv_available(program.path(), uv).unwrap_err();
    assert!(error.contains("os error"), "{error}");
    assert!(error.contains(uv), "{error}");
}

#[test]
fn a_missing_or_failing_uv_is_a_missing_uv_and_a_working_one_is_found() {
    let program = unstartable_program();
    let missing = program.path().join("missing");
    assert_eq!(
        uv_available(program.path(), missing.to_str().unwrap()),
        Ok(false)
    );
    assert_eq!(uv_available(program.path(), "false"), Ok(false));
    assert_eq!(uv_available(program.path(), "git"), Ok(true));
}

#[test]
fn mockdata_skips_without_uv_runs_with_it_and_carries_a_spawn_error() {
    assert!(mockdata_uv_skip(Ok(false))
        .unwrap()
        .is_some_and(|reason| reason.contains("uv not on PATH")));
    assert_eq!(mockdata_uv_skip(Ok(true)), Ok(None));
    assert_eq!(
        mockdata_uv_skip(Err("could not start uv: os error 13".to_string())),
        Err("could not start uv: os error 13".to_string())
    );
}

#[test]
fn a_git_that_cannot_start_reports_its_os_error_not_a_missing_ref() {
    let program = unstartable_program();
    let git = program.path().to_str().unwrap();
    for error in [
        git_ref_exists(program.path(), git, "origin/main").unwrap_err(),
        pinned_base_with(program.path(), git).unwrap_err(),
    ] {
        assert!(error.contains("os error"), "{error}");
        assert!(error.contains(git), "{error}");
    }
}

#[test]
fn a_missing_ref_is_still_a_missing_ref() {
    let repo = tempfile::tempdir().unwrap();
    assert_eq!(git_ref_exists(repo.path(), "git", "origin/main"), Ok(false));
    assert_eq!(
        pinned_base_with(repo.path(), "git"),
        Err("neither origin/main nor main resolves locally".to_string())
    );
}

fn moved_proof(dir: &std::path::Path) -> String {
    let proof = dir.join("proof.md");
    std::fs::write(&proof, "MOVE PROOF: IDENTICAL (x)\n").unwrap();
    proof.to_str().unwrap().to_string()
}

#[test]
fn a_git_that_cannot_start_in_the_moved_only_decision_reports_its_os_error() {
    let program = unstartable_program();
    let git = program.path().to_str().unwrap();
    let proof = moved_proof(program.path());
    let error = moved_only_decision(program.path(), git, &proof, &Ok(Vec::new())).unwrap_err();
    assert!(error.contains("os error"), "{error}");
    assert!(error.contains(git), "{error}");
}

#[test]
fn a_repo_without_a_merge_base_is_still_reported_as_no_merge_base() {
    let repo = tempfile::tempdir().unwrap();
    let proof = moved_proof(repo.path());
    assert_eq!(
        moved_only_decision(repo.path(), "git", &proof, &Ok(Vec::new())),
        Err("no merge base".to_string())
    );
}

#[test]
fn a_git_that_stops_starting_at_any_call_of_the_moved_only_decision_reports_its_os_error() {
    const BASE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let calls = [
        ("merge-base origin/main HEAD", BASE),
        ("rev-parse HEAD", HEAD),
        ("status --porcelain", ""),
        ("rev-parse --verify --quiet origin/main^{commit}", BASE),
        ("rev-parse --verify --quiet HEAD^{commit}", HEAD),
    ];
    let dir = tempfile::tempdir().unwrap();
    let proof = dir.path().join("proof.md");
    std::fs::write(
        &proof,
        "- base `origin/main`, head `HEAD`\n\nTEST LISTS: LISTS-IDENTICAL (1 before, 1 after)\n\nMOVE PROOF: IDENTICAL (x)\n",
    )
    .unwrap();
    let proof = proof.to_str().unwrap();
    let decide = |failing: Option<&str>| {
        moved_only_decision_with(proof, &Ok(Vec::new()), |args: &[&str]| {
            let call = args.join(" ");
            if failing == Some(call.as_str()) {
                return Err("could not start git: os error 11".to_string());
            }
            let (_, answer) = calls.iter().find(|(known, _)| *known == call).unwrap();
            Ok(Some(answer.to_string()))
        })
    };
    assert_eq!(
        decide(None),
        Ok("moved-only [proof aaaaaaaaaaaa]".to_string())
    );
    for (call, _) in calls {
        assert_eq!(
            decide(Some(call)),
            Err("could not start git: os error 11".to_string()),
            "{call}"
        );
    }
}
