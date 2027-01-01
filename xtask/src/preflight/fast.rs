use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

use super::*;

pub(super) fn try_comment_only(repo_root: &Path, options: &Options, base: &str) -> bool {
    if options.msrv || options.test_threads.is_some() || !options.skip.is_empty() {
        return false;
    }
    let args: &[&str] = match options.profile {
        Profile::Fast => &["--staged"],
        Profile::Full if options.merged => &["--base", base, "--merged"],
        Profile::Full => return false,
    };
    let Ok(output) = Command::new("node")
        .current_dir(repo_root)
        .envs(staged_index_env())
        .arg("scripts/ci/comment-only.mjs")
        .args(args)
        .output()
    else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    print!("{}", String::from_utf8_lossy(&output.stdout));
    true
}

pub(super) fn run_fast_profile(
    repo_root: &Path,
    options: &Options,
    test_threads: Option<usize>,
    results: &mut Vec<StepResult>,
) {
    let announced = announced_heads(std::env::vars_os().map(|(name, _)| name));
    let GatePaths {
        paths: staged,
        present,
        linted,
        merging,
    } = gate_paths(repo_root, &announced);
    let docs_only = classify_docs_only(repo_root, &staged);
    let path_skip = |step: &str| path_skip_reason(step, &staged, merging);

    run_step(
        results,
        "fmt",
        explicit_skip(options, "fmt")
            .or_else(|| docs_only.then(|| "docs-only change — see docs-lint".to_string())),
        || fmt_check(repo_root),
    );
    run_step(
        results,
        "frontend-formats",
        explicit_skip(options, "frontend-formats")
            .or_else(|| docs_only.then(|| "docs-only change — see docs-lint".to_string()))
            .or_else(|| path_skip("frontend-formats")),
        || crate::frontend_formats::run(&xtask_tail(FRONTEND_FORMATS_CHECK_ARGS)),
    );
    run_step(
        results,
        "site-data",
        explicit_skip(options, "site-data")
            .or_else(|| docs_only.then(|| "docs-only change — see docs-lint".to_string()))
            .or_else(|| path_skip("site-data")),
        || crate::site_data::run(&xtask_tail(SITE_DATA_CHECK_ARGS)),
    );
    run_step(
        results,
        "agent-skills",
        explicit_skip(options, "agent-skills")
            .or_else(|| docs_only.then(|| "docs-only change — see docs-lint".to_string())),
        || crate::agent_skills::run(&xtask_tail(AGENT_SKILLS_CHECK_ARGS)),
    );
    run_step(
        results,
        "agent-parity",
        explicit_skip(options, "agent-parity")
            .or_else(|| docs_only.then(|| "docs-only change — see docs-lint".to_string())),
        || crate::agent_parity::run(&[]),
    );

    run_step(
        results,
        "docs-lint",
        explicit_skip(options, "docs-lint")
            .or_else(|| (!docs_only).then(|| "not a docs-only change".to_string())),
        || run_docs_lint_present(repo_root, &present),
    );

    run_step(
        results,
        "conflict-markers",
        explicit_skip(options, "conflict-markers"),
        || run_command(repo_root, "node", CONFLICT_MARKERS_FAST_ARGS),
    );

    run_step(
        results,
        "test-hygiene",
        explicit_skip(options, "test-hygiene"),
        || run_command(repo_root, "node", TEST_HYGIENE_FAST_ARGS),
    );

    run_step(
        results,
        "alloc-lint",
        explicit_skip(options, "alloc-lint").or_else(|| alloc_lint_skip(&staged, merging)),
        || crate::alloc_lint::run(&[]),
    );

    run_step(
        results,
        crate::module_graph::STEP,
        explicit_skip(options, crate::module_graph::STEP),
        || crate::module_graph::check(repo_root),
    );

    run_step(
        results,
        "registration",
        explicit_skip(options, "registration").or_else(|| registration_skip(&staged, merging)),
        || {
            run_command(repo_root, "node", REGISTRATION_ARGS)?;
            crate::test_registry::check()
        },
    );

    let mut pnpm_probe = Ok(());
    let typecheck_skip = explicit_skip(options, "typecheck")
        .or_else(|| docs_only.then(|| "docs-only change — see docs-lint".to_string()))
        .or_else(|| path_skip("typecheck"))
        .or_else(
            || match typecheck_pnpm_skip(pnpm_available(repo_root, pnpm_program())) {
                Ok(skip) => skip,
                Err(error) => {
                    pnpm_probe = Err(error);
                    None
                }
            },
        );
    run_step(results, "typecheck", typecheck_skip, || {
        pnpm_probe?;
        pnpm_script(repo_root, "typecheck")
    });

    let earlier_failure = results
        .iter()
        .any(|result| matches!(result.outcome, Outcome::Fail))
        .then(|| "an earlier check failed — fix it first, then this step runs".to_string());

    run_step(
        results,
        "clippy",
        explicit_skip(options, "clippy")
            .or_else(|| docs_only.then(|| "docs-only change — see docs-lint".to_string()))
            .or_else(|| earlier_failure.clone()),
        || {
            cargo(repo_root, clippy_args(Profile::Fast))?;
            super::fast_test_clippy::run(&linted, |args| cargo(repo_root, args))
        },
    );
    run_step(
        results,
        "ipc-contract",
        explicit_skip(options, "ipc-contract")
            .or_else(|| docs_only.then(|| "docs-only change — see docs-lint".to_string()))
            .or_else(|| path_skip("ipc-contract"))
            .or_else(|| earlier_failure.clone()),
        || crate::ipc_contract::run(&["--check".to_string()]),
    );
    run_timed_step(
        results,
        "ipc-contract-tests",
        explicit_skip(options, "ipc-contract-tests")
            .or_else(|| docs_only.then(|| "docs-only change — see docs-lint".to_string()))
            .or_else(|| path_skip("ipc-contract-tests"))
            .or_else(|| earlier_failure.clone()),
        || {
            run_cargo_test(
                repo_root,
                IPC_CONTRACT_TEST_ARGS,
                test_threads,
                |args| cargo(repo_root, args),
                |_| {},
            )
        },
    );
}

pub(super) fn registration_skip(staged: &[String], merging: bool) -> Option<String> {
    let skippable =
        !merging && !staged.is_empty() && !staged.iter().any(|path| touches_registration(path));
    skippable.then(|| {
        "no core/Cargo.toml, core/tests/, cli/Cargo.toml, cli/tests/, iqleb-image/Cargo.toml, iqleb-image/tests/, xtask/Cargo.toml, xtask/tests/ or scripts/ci/classify-changes.mjs path staged — fast-profile staged-path rule".to_string()
    })
}

pub(super) fn alloc_lint_skip(staged: &[String], merging: bool) -> Option<String> {
    let skippable =
        !merging && !staged.is_empty() && !staged.iter().any(|path| touches_alloc_lint(path));
    skippable.then(|| {
        "no .rs under core/src or iqleb-image/src, allowlist or alloc-lint source staged — fast-profile staged-path rule".to_string()
    })
}

pub(super) fn run_docs_lint_present(repo_root: &Path, present: &[String]) -> Result<(), String> {
    if present.is_empty() {
        println!("docs-lint: 0 file(s) checked");
        return Ok(());
    }
    run_docs_lint(repo_root, present)
}

pub(super) fn merge_in_progress(repo_root: &Path) -> bool {
    Command::new("git")
        .current_dir(repo_root)
        .args(["rev-parse", "-q", "--verify", "MERGE_HEAD"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_or(true, |status| status.success())
}

pub(super) fn staged_index_env() -> Option<(&'static str, OsString)> {
    std::env::var_os("IQLEB_STAGED_INDEX")
        .filter(|index| !index.is_empty())
        .map(|index| ("GIT_INDEX_FILE", index))
}

pub(super) fn staged_files(repo_root: &Path) -> Vec<String> {
    staged_files_in(repo_root, staged_index_env())
}

pub(super) fn staged_files_in(
    repo_root: &Path,
    index_env: Option<(&'static str, OsString)>,
) -> Vec<String> {
    staged_paths(
        repo_root,
        index_env,
        &["diff", "--cached", "--name-only", "-z", "--no-renames"],
    )
}

pub(super) fn staged_present_files(repo_root: &Path) -> Vec<String> {
    staged_paths(
        repo_root,
        staged_index_env(),
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=d",
        ],
    )
}

pub(super) fn staged_paths(
    repo_root: &Path,
    index_env: Option<(&'static str, OsString)>,
    args: &[&str],
) -> Vec<String> {
    let Ok(output) = Command::new("git")
        .current_dir(repo_root)
        .envs(index_env)
        .args(args)
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    nul_separated(&output.stdout)
}

pub(super) fn nul_separated(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect()
}

pub(super) fn classify_docs_only(repo_root: &Path, staged: &[String]) -> bool {
    if staged.is_empty() || staged.iter().any(|path| path.contains('\n')) {
        return false;
    }
    let input = staged.join("\n");
    let Ok(output) = run_with_stdin(
        repo_root,
        "node",
        &["scripts/ci/classify-changes.mjs", "--field", "docs_only"],
        input.as_bytes(),
    ) else {
        return false;
    };
    output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "true"
}

pub(super) fn run_docs_lint(repo_root: &Path, staged: &[String]) -> Result<(), String> {
    if let Some(path) = staged.iter().find(|path| path.contains('\n')) {
        return Err(format!(
            "changed path {path:?} contains a newline, which docs-lint's line-based stdin cannot carry"
        ));
    }
    let input = staged.join("\n");
    let args = ["scripts/ci/docs-lint.mjs"];
    let output = run_with_stdin(repo_root, "node", &args, input.as_bytes())
        .map_err(|error| format!("failed to run `node scripts/ci/docs-lint.mjs`: {error}"))?;
    print!("{}", String::from_utf8_lossy(&output.stdout));
    eprint!("{}", String::from_utf8_lossy(&output.stderr));
    exit_result("node", &args, output.status)
}

pub(super) fn run_with_stdin(
    repo_root: &Path,
    program: &str,
    args: &[&str],
    input: &[u8],
) -> std::io::Result<std::process::Output> {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = Command::new(program)
        .current_dir(repo_root)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let mut stdin = child.stdin.take().expect("stdin was requested as piped");
    let input = input.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });

    let output = child.wait_with_output()?;
    let _ = writer.join();
    Ok(output)
}
