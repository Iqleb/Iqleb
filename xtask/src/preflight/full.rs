use std::path::Path;
use std::process::Command;

use super::*;
use crate::merge_check::plan::has_test_build;

pub(super) fn run_full_profile(
    repo_root: &Path,
    options: &Options,
    test_threads: Option<usize>,
    free: Option<&disk::Free>,
    base: &Result<String, String>,
    results: &mut Vec<StepResult>,
) -> Result<(), String> {
    let (diff, changed) = changed_lists(repo_root, base);
    let carried = carried_test(repo_root, options, test_threads, &diff, base);
    let affected = affected_plan(repo_root, options, &diff, base);
    let inert = inert_prose::reason(repo_root, options, base, &diff);
    let mut plan = disk::plan(options, &diff);
    if inert.is_some() {
        plan.test_skipped = true;
        plan.workspace_test = false;
    }
    let recheck = free.is_some();
    disk::decide(
        plan.need(),
        free,
        std::env::var(disk::MIN_FREE_ENV).ok().as_deref(),
    )?;
    if affected.is_some() {
        std::env::set_var(disk::INCREMENTAL_ENV, "1");
    } else if std::env::var_os(disk::INCREMENTAL_ENV).is_none() {
        std::env::set_var(disk::INCREMENTAL_ENV, "0");
    }
    println!(
        "incremental builds: {}={} (set it to choose)",
        disk::INCREMENTAL_ENV,
        std::env::var(disk::INCREMENTAL_ENV).unwrap_or_default()
    );
    let memory_gib = build_jobs::memory_gib();
    let check_jobs = build_jobs::check_jobs(
        std::env::var_os(build_jobs::JOBS_ENV).is_some(),
        memory_gib,
        build_jobs::cpus(),
    );
    let target_dir = disk::target_dir_from(repo_root, std::env::var_os("CARGO_TARGET_DIR"));
    let cargo_steps = Cargo {
        repo_root,
        target_dir: &target_dir,
        check_jobs,
    };
    if let Some(jobs) = build_jobs::test_build_jobs(
        affected.is_some() && has_test_build(&target_dir),
        std::env::var_os(build_jobs::JOBS_ENV).is_some(),
        memory_gib,
    ) {
        println!(
            "build jobs: {jobs} (set {} to choose)",
            build_jobs::JOBS_ENV
        );
        std::env::set_var(build_jobs::JOBS_ENV, jobs.to_string());
    }
    if let Some(jobs) = check_jobs {
        println!("check jobs: {jobs} (one per 3 GiB; for steps that only check code)");
    }
    let platform = other_platform::plan(cfg!(windows));
    let gate = other_platform_gate(repo_root, options, &changed, &platform);
    if !early_checks_pass(repo_root, options, &diff, &gate, results) {
        return Ok(());
    }
    if !static_checks_pass(repo_root, options, &diff, &changed, base, results) {
        return Ok(());
    }
    run_lanes(
        build_jobs::overlap_lanes(memory_gib),
        || run_node_lane(repo_root, options, &diff),
        |results| {
            run_cargo_lane(
                cargo_steps,
                options,
                &diff,
                &plan,
                recheck,
                TestRun {
                    threads: test_threads,
                    carried,
                    affected,
                    inert: inert.clone(),
                },
                results,
            )
        },
        results,
    );
    if gate_failed(results) {
        return Ok(());
    }

    let gui_smoke_skip = step_skip(options, &diff, GUI_SMOKE_SCRIPT)
        .or_else(|| step_skip(options, &diff, "frontend"))
        .or_else(|| {
            gui_smoke_browser_skip(
                run_command(repo_root, "node", GUI_SMOKE_BROWSER_ARGS).is_ok(),
                std::env::var("CI").is_ok_and(|ci| !ci.is_empty()),
            )
        });
    let mut uv_probe = Ok(());
    let mockdata_skip = explicit_skip(options, "mockdata").or_else(|| {
        let touched = changed
            .as_ref()
            .map(|paths| touches_mockdata(paths.iter().map(String::as_str)))
            .unwrap_or(true);
        if !touched && !options.all_steps {
            return Some(
                "no tools/mockdata/** or data/test_datasets/** change vs origin/main".to_string(),
            );
        }
        match mockdata_uv_skip(uv_available(repo_root, "uv")) {
            Ok(skip) => skip,
            Err(error) => {
                uv_probe = Err(error);
                None
            }
        }
    });
    let overlap = node_pair::admits_overlap(
        std::env::var(node_pair::OVERLAP_ENV).ok().as_deref(),
        options,
        mockdata_skip.as_deref(),
        &uv_probe,
        build_jobs::cpus(),
        memory_gib,
        test_lanes::free_mib,
    );
    let mut overlapped = Vec::new();
    node_pair::run(
        results,
        |results| {
            let mockdata = overlap.then_some(|output: &mut String| {
                run_captured(output, repo_root, "uv", MOCKDATA_TEST_ARGS)
            });
            if mockdata.is_some() {
                println!("run   mockdata  (beside node-script-tests)");
            }
            let node_script_tests = || {
                run_step(
                    results,
                    "node-script-tests",
                    explicit_skip(options, "node-script-tests"),
                    || {
                        if let Ok(base) = base {
                            if !options.all_steps && narrows_node_suites(&diff) {
                                let run = node_suites_run(inert.as_ref());
                                let args = [NODE_SUITES_SCRIPT, "--base", base, "--run", run];
                                return run_command(repo_root, "node", &args);
                            }
                            let _ = run_command(
                                repo_root,
                                "node",
                                &[NODE_SUITES_SCRIPT, "--base", base],
                            );
                        }
                        run_command(repo_root, "node", &node_script_test_args())
                    },
                )
            };
            if let Some(held) = node_pair::beside(node_script_tests, mockdata) {
                node_pair::record(&mut overlapped, "mockdata", held);
            }
        },
        (GUI_SMOKE_SCRIPT, gui_smoke_skip),
        |output| {
            pnpm_dependencies(repo_root)?;
            run_captured(output, repo_root, pnpm_program(), &[GUI_SMOKE_SCRIPT])
        },
    );

    let independent_readers_skip =
        step_skip(options, &diff, INDEPENDENT_READERS_STEP).or_else(|| {
            crate::independent_readers::missing_reason(
                &std::env::var_os("PATH").unwrap_or_default(),
            )
        });
    run_step(
        results,
        INDEPENDENT_READERS_STEP,
        independent_readers_skip,
        || shared_graph::independent_readers(cargo_steps),
    );

    if overlap {
        results.extend(overlapped);
    } else {
        run_step(results, "mockdata", mockdata_skip, || {
            uv_probe?;
            run_command(repo_root, "uv", MOCKDATA_TEST_ARGS)
        });
    }

    let pe_imports_skip = explicit_skip(options, pe_imports_step::STEP)
        .or_else(|| pe_imports_step::host_skip(cfg!(windows)));
    run_step(results, pe_imports_step::STEP, pe_imports_skip, || {
        pe_imports_step::run(repo_root, std::env::var_os("CARGO_TARGET_DIR"))
    });

    let skip = match gate {
        other_platform::Gate::Skip(reason) => Some(reason),
        _ => None,
    };
    run_step(results, other_platform::STEP, skip, || {
        cargo_steps.run_check(&other_platform::clippy_args(&platform), platform.env)
    });
    Ok(())
}

pub(super) fn run_lanes(
    overlap: bool,
    node_lane: impl FnOnce() -> (Vec<StepResult>, String) + Send,
    cargo_lane: impl FnOnce(&mut Vec<StepResult>),
    results: &mut Vec<StepResult>,
) {
    let (lane_results, lane_output) = if overlap {
        std::thread::scope(|scope| {
            let node = scope.spawn(node_lane);
            cargo_lane(results);
            node.join().expect("node lane panicked")
        })
    } else {
        println!(
            "node lane: after the cargo lane ({} GiB of memory or less)",
            build_jobs::LOW_MEMORY_GIB
        );
        cargo_lane(results);
        node_lane()
    };
    println!("\n=== node lane output ===\n{lane_output}");
    results.extend(lane_results);
}

pub(super) fn early_checks_pass(
    repo_root: &Path,
    options: &Options,
    diff: &Result<Vec<String>, String>,
    gate: &other_platform::Gate,
    results: &mut Vec<StepResult>,
) -> bool {
    let first = results.len();
    if let other_platform::Gate::Fail(reason) = gate {
        eprintln!("{} failed: {reason}", other_platform::STEP);
        results.push(StepResult::untimed(
            other_platform::STEP,
            Outcome::Blocked(reason.clone()),
        ));
    }
    if ["typecheck", "frontend", GUI_SMOKE_SCRIPT]
        .iter()
        .any(|step| step_skip(options, diff, step).is_none())
    {
        run_step(results, NODE_MODULES_STEP, None, || {
            pnpm_dependencies(repo_root)
        });
    }
    run_step(
        results,
        "third-party-notices",
        explicit_skip(options, "third-party-notices"),
        || crate::third_party_notices::run(&["--check".to_string()]),
    );
    !results[first..]
        .iter()
        .any(|r| matches!(r.outcome, Outcome::Fail | Outcome::Blocked(_)))
}

pub(super) fn static_checks_pass(
    repo_root: &Path,
    options: &Options,
    diff: &Result<Vec<String>, String>,
    changed: &Result<Vec<String>, String>,
    base: &Result<String, String>,
    results: &mut Vec<StepResult>,
) -> bool {
    let first = results.len();
    run_step(results, "fmt", step_skip(options, diff, "fmt"), || {
        fmt_check(repo_root)
    });
    let docs_lint_skip = explicit_skip(options, "docs-lint").or_else(|| match changed {
        Ok(paths) if paths.is_empty() => Some("no changes vs origin/main".to_string()),
        Ok(_) => None,
        Err(reason) => Some(format!(
            "couldn't diff against origin/main ({reason}) — run              `node scripts/ci/docs-lint.mjs <changed docs>` by hand"
        )),
    });
    run_step(results, "docs-lint", docs_lint_skip, || {
        run_docs_lint(repo_root, changed.as_deref().unwrap_or_default())
    });
    run_base_steps(repo_root, options, base, results);
    run_step(
        results,
        "alloc-lint",
        step_skip(options, diff, "alloc-lint"),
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
        "test-registry",
        explicit_skip(options, "test-registry"),
        crate::test_registry::check,
    );
    let deny_skip = match explicit_skip(options, "deny") {
        Some(reason) => Some(reason),
        None if options.all_steps => None,
        None => match changed
            .as_ref()
            .map(|p| touches_manifest(p.iter().map(String::as_str)))
        {
            Ok(true) => None,
            Ok(false) => {
                Some("no Cargo.toml/Cargo.lock/deny.toml change vs origin/main".to_string())
            }
            Err(reason) => Some(format!(
                "couldn't diff against origin/main ({reason}) — run `cargo xtask deny` \
                 by hand if you touched a manifest"
            )),
        },
    };
    run_step(results, "deny", deny_skip, || crate::deny::run(&[]));
    run_step(
        results,
        "lock-packages",
        explicit_skip(options, "lock-packages"),
        || crate::lock_packages::run(&[]),
    );
    run_step(
        results,
        "network-crates",
        explicit_skip(options, "network-crates"),
        || crate::network_crates::run(&[]),
    );
    !results[first..]
        .iter()
        .any(|r| matches!(r.outcome, Outcome::Fail | Outcome::Blocked(_)))
}

fn gate_failed(results: &[StepResult]) -> bool {
    results.iter().any(|result| {
        ["clippy", "clippy-features", crate::api_surface::STEP].contains(&result.name.as_str())
            && matches!(result.outcome, Outcome::Fail)
    })
}

pub(super) fn run_node_lane(
    repo_root: &Path,
    options: &Options,
    diff: &Result<Vec<String>, String>,
) -> (Vec<StepResult>, String) {
    let mut output = String::new();
    let mut results = Vec::new();
    run_step(
        &mut results,
        "typecheck",
        step_skip(options, diff, "typecheck"),
        || run_captured(&mut output, repo_root, pnpm_program(), &["typecheck"]),
    );
    run_step(
        &mut results,
        "frontend",
        step_skip(options, diff, "frontend"),
        || {
            pnpm_dependencies(repo_root)?;
            FRONTEND_SCRIPTS.iter().try_for_each(|&script| {
                run_captured(&mut output, repo_root, pnpm_program(), &[script])
            })
        },
    );
    (results, output)
}

const AFFECTED_ONLY: &str = "--affected ran a selection; a merge needs the whole test step";

pub(super) struct TestRun {
    pub(super) threads: Option<usize>,
    pub(super) carried: Option<String>,
    pub(super) affected: Option<crate::impact::Plan>,
    pub(super) inert: Option<String>,
}

pub(super) fn node_suites_run(inert: Option<&String>) -> &'static str {
    match inert {
        Some(_) => "prose",
        None => "selected",
    }
}

fn run_tests(
    repo_root: &Path,
    options: &Options,
    diff: &Result<Vec<String>, String>,
    test: TestRun,
    results: &mut Vec<StepResult>,
) {
    if let Some(reason) = test.inert {
        let reason = explicit_skip(options, "test").unwrap_or(reason);
        run_step(results, "test", Some(reason), || Ok(()));
        let not_built = Some(closure_copies_step::NOT_BUILT.to_string());
        run_step(results, closure_copies_step::STEP, not_built, || Ok(()));
        return;
    }
    if let Some(plan) = test.affected {
        run_step(results, "test-affected", None, || {
            println!("{}", plan.run(repo_root, test.threads)?);
            Ok(())
        });
        run_step(results, "test", Some(AFFECTED_ONLY.to_string()), || Ok(()));
        let not_built = Some(closure_copies_step::NOT_BUILT.to_string());
        run_step(results, closure_copies_step::STEP, not_built, || Ok(()));
        return;
    }
    let test_name = test_step_name(test.threads);
    let test_args = if let Some(reason) = narrowed_test_reason(options, diff) {
        run_step(results, "test-workspace", Some(reason), || Ok(()));
        XTASK_TEST_ARGS
    } else if let Some(reason) = moved_only_reason(
        repo_root,
        options,
        diff,
        &other_platform_gate(
            repo_root,
            options,
            diff,
            &other_platform::plan(cfg!(windows)),
        ),
    ) {
        moved_only::run_compile(results, &reason, |args| cargo(repo_root, args));
        XTASK_TEST_ARGS
    } else {
        FULL_TEST_ARGS
    };
    let readers = doc_reader_tests(diff);
    if test_args == XTASK_TEST_ARGS && !readers.is_empty() && !options.all_steps {
        run_step(
            results,
            "test-doc-readers",
            explicit_skip(options, "test"),
            || readers.iter().try_for_each(|args| cargo(repo_root, args)),
        );
    }
    let copies_skip = explicit_skip(options, closure_copies_step::STEP)
        .or_else(|| closure_copies_step::host_skip(cfg!(windows)));
    if let Some(line) = test.carried {
        println!("carry {test_name}");
        results.push(StepResult::untimed(test_name, Outcome::Carried(line)));
        let copies_skip = copies_skip.or_else(|| {
            narrowed_test_reason(options, diff).map(|_| closure_copies_step::NOT_BUILT.to_string())
        });
        run_step(results, closure_copies_step::STEP, copies_skip, || {
            closure_copies_step::run(repo_root)
        });
    } else {
        closure_copies_step::around_test(
            results,
            copies_skip,
            |results, after_pass| {
                run_timed_step(results, test_name, explicit_skip(options, "test"), || {
                    run_cargo_test(
                        repo_root,
                        test_args,
                        test.threads,
                        |args| cargo(repo_root, args),
                        after_pass,
                    )
                })
            },
            || closure_copies_step::run(repo_root),
        );
    }
}

pub(super) fn run_cargo_lane(
    cargo_steps: Cargo,
    options: &Options,
    diff: &Result<Vec<String>, String>,
    plan: &disk::Plan,
    recheck: bool,
    test: TestRun,
    results: &mut Vec<StepResult>,
) {
    let repo_root = cargo_steps.repo_root;
    run_step(
        results,
        "clippy",
        step_skip(options, diff, "clippy"),
        || cargo_steps.run_check(clippy_args(Profile::Full), &[]),
    );
    run_step(
        results,
        "clippy-features",
        step_skip(options, diff, "clippy-features"),
        || {
            cargo_steps.run_check(FEATURE_CLIPPY_ARGS, &[])?;
            cargo_steps.run_check(PREVIEW_CLIPPY_ARGS, &[])?;
            cargo_steps.run_check(PREVIEW_DOC_ARGS, PREVIEW_DOC_ENV)
        },
    );
    if gate_failed(results) {
        return;
    }
    api_surface_step(cargo_steps, options, diff, results);
    if gate_failed(results) {
        return;
    }
    if let Err(reason) = disk::check(repo_root, plan.test_need(), recheck) {
        run_step(results, "disk", None, || Err(reason));
        return;
    }
    run_tests(repo_root, options, diff, test, results);
    run_step(
        results,
        "ipc-contract",
        step_skip(options, diff, "ipc-contract"),
        || shared_graph::ipc_contract(cargo_steps),
    );

    let msrv_plan = if let Some(reason) = explicit_skip(options, MSRV_STEP) {
        MsrvPlan::Skip(reason)
    } else if options.msrv {
        local_msrv_check(repo_root)
    } else {
        MsrvPlan::Skip("opt-in; pass --msrv".to_string())
    };
    match msrv_plan {
        MsrvPlan::Run(command) => run_step(results, MSRV_STEP, None, || {
            run_msrv_command(repo_root, &command)
        }),
        MsrvPlan::Skip(reason) => run_step(results, MSRV_STEP, Some(reason), || Ok(())),
        MsrvPlan::Fail(error) => run_step(results, MSRV_STEP, None, || Err(error)),
    }

    run_step(
        results,
        "fuzzing-build",
        step_skip(options, diff, "fuzzing-build"),
        || shared_graph::fuzzing_build(cargo_steps),
    );
}

fn api_surface_step(
    cargo_steps: Cargo,
    options: &Options,
    diff: &Result<Vec<String>, String>,
    results: &mut Vec<StepResult>,
) {
    use crate::api_surface::STEP;
    api_surface_step_with(results, step_skip(options, diff, STEP), || {
        shared_rustdoc::run(cargo_steps)
    });
}

pub(super) fn api_surface_step_with(
    results: &mut Vec<StepResult>,
    skip: Option<String>,
    check: impl FnOnce() -> Result<crate::api_surface::Verdict, String>,
) {
    use crate::api_surface::{Verdict, STEP};
    if skip.is_some() {
        return run_step(results, STEP, skip, || Ok(()));
    }
    println!("run   {STEP}");
    let start = std::time::Instant::now();
    let verdict = check();
    let elapsed_secs = start.elapsed().as_secs_f64();
    let outcome = match verdict {
        Ok(Verdict::Pass) => {
            println!("pass  {STEP}  ({elapsed_secs:.1}s)");
            Outcome::Pass
        }
        Ok(Verdict::Skip(reason)) => {
            println!("skip  {STEP}  ({reason})");
            Outcome::Skip(reason)
        }
        Err(error) => {
            eprintln!("{STEP} failed: {error}");
            println!("FAIL  {STEP}  ({elapsed_secs:.1}s)");
            Outcome::Fail
        }
    };
    results.push(StepResult {
        elapsed_secs,
        ..StepResult::untimed(STEP, outcome)
    });
}

pub(super) fn other_platform_gate(
    repo_root: &Path,
    options: &Options,
    changed: &Result<Vec<String>, String>,
    platform: &other_platform::Plan,
) -> other_platform::Gate {
    let toolchain_skip =
        other_platform::target_installed(repo_root, "rustc", platform.target).map(|installed| {
            other_platform::skip_reason(
                platform,
                installed,
                other_platform::on_path(platform.compiler),
            )
        });
    other_platform_gate_for(options, changed, toolchain_skip)
}

pub(super) fn other_platform_gate_for(
    options: &Options,
    changed: &Result<Vec<String>, String>,
    toolchain_skip: Result<Option<String>, String>,
) -> other_platform::Gate {
    match (
        step_skip(options, changed, other_platform::STEP),
        toolchain_skip,
    ) {
        (Some(reason), _) => other_platform::Gate::Skip(reason),
        (None, Err(error)) => other_platform::Gate::Fail(error),
        (None, Ok(toolchain_skip)) => other_platform::gate(
            toolchain_skip,
            other_platform::touches_dependencies(changed),
            options.allow_skip.iter().any(|s| s == other_platform::STEP),
        ),
    }
}

pub(super) fn gui_smoke_browser_skip(browser_found: bool, ci: bool) -> Option<String> {
    (!browser_found && !ci)
        .then(|| "no Chromium found (set $CHROME to a browser binary to run it)".to_string())
}

pub(super) fn step_skip(
    options: &Options,
    changed: &Result<Vec<String>, String>,
    name: &str,
) -> Option<String> {
    explicit_skip(options, name).or_else(|| {
        (!options.all_steps)
            .then(|| diff_skip_reason(name, changed))
            .flatten()
    })
}

pub(super) fn narrowed_test_reason(
    options: &Options,
    diff: &Result<Vec<String>, String>,
) -> Option<String> {
    match explicit_skip(options, "test") {
        Some(_) => None,
        None => step_skip(options, diff, "test-workspace"),
    }
}

fn affected_plan(
    repo_root: &Path,
    options: &Options,
    diff: &Result<Vec<String>, String>,
    base: &Result<String, String>,
) -> Option<crate::impact::Plan> {
    if !options.affected
        || explicit_skip(options, "test").is_some()
        || narrowed_test_reason(options, diff).is_some()
    {
        return None;
    }
    base.clone()
        .and_then(|base| crate::impact::Plan::for_change(repo_root, &base, false))
        .map_err(|reason| eprintln!("--affected not used, running every test: {reason}"))
        .ok()
}

fn carried_test(
    repo_root: &Path,
    options: &Options,
    test_threads: Option<usize>,
    diff: &Result<Vec<String>, String>,
    base: &Result<String, String>,
) -> Option<String> {
    if !options.carry_test || explicit_skip(options, "test").is_some() {
        return None;
    }
    let carried = if options.moved_only.is_some() {
        Err("--moved-only replaces the test step".to_string())
    } else {
        base.clone().and_then(|base| {
            crate::pr_evidence::carry_test(
                repo_root,
                &base,
                &test_step_name(test_threads),
                narrowed_test_reason(options, diff).is_some(),
            )
        })
    };
    carried
        .map_err(|reason| eprintln!("--carry-test not used, running the test step: {reason}"))
        .ok()
}

pub(super) fn moved_only_reason(
    repo_root: &Path,
    options: &Options,
    diff: &Result<Vec<String>, String>,
    other_platform_gate: &other_platform::Gate,
) -> Option<String> {
    let file = options.moved_only.as_ref()?;
    if options.all_steps || explicit_skip(options, "test").is_some() {
        return None;
    }
    let unmet = match other_platform_gate {
        other_platform::Gate::Run => None,
        other_platform::Gate::Skip(reason) | other_platform::Gate::Fail(reason) => Some(reason),
    };
    if let Some(reason) = unmet {
        eprintln!(
            "--moved-only {file} not used, running the full test: other-platform skipped ({reason})"
        );
        return None;
    }
    moved_only_decision(repo_root, "git", file, diff)
        .map_err(|reason| {
            eprintln!("--moved-only {file} not used, running the full test: {reason}")
        })
        .ok()
}

pub(super) fn moved_only_decision(
    repo_root: &Path,
    git: &str,
    file: &str,
    diff: &Result<Vec<String>, String>,
) -> Result<String, String> {
    let git_line = |args: &[&str]| -> Result<Option<String>, String> {
        let output = Command::new(git)
            .current_dir(repo_root)
            .args(args)
            .output()
            .map_err(|e| format!("could not start {git}: {e}"))?;
        Ok(output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string()))
    };
    moved_only_decision_with(file, diff, git_line)
}

pub(super) fn moved_only_decision_with(
    file: &str,
    diff: &Result<Vec<String>, String>,
    git_line: impl Fn(&[&str]) -> Result<Option<String>, String>,
) -> Result<String, String> {
    let proof = std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    let paths = diff.as_ref().map_err(|e| e.clone())?;
    let merge_base = git_line(&["merge-base", "origin/main", "HEAD"])?.ok_or("no merge base")?;
    let head = git_line(&["rev-parse", "HEAD"])?.ok_or("no HEAD")?;
    let clean = git_line(&["status", "--porcelain"])?.is_some_and(|status| status.is_empty());
    moved_only::skip_reason(
        &proof,
        |reference| {
            git_line(&[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{reference}^{{commit}}"),
            ])
        },
        &merge_base,
        &head,
        clean,
        paths,
    )
}

pub(super) fn explicit_skip(options: &Options, name: &str) -> Option<String> {
    options
        .skip
        .iter()
        .any(|step| step == name)
        .then(|| format!("--skip {name}"))
}

pub(super) fn clippy_args(profile: Profile) -> &'static [&'static str] {
    match profile {
        Profile::Fast => FAST_CLIPPY_ARGS,
        Profile::Full => FULL_CLIPPY_ARGS,
    }
}

pub(super) fn changed_lists(
    repo_root: &Path,
    base: &Result<String, String>,
) -> (Result<Vec<String>, String>, Result<Vec<String>, String>) {
    let diff = base
        .clone()
        .and_then(|base| changed_with_deleted_and_untracked(repo_root, &base));
    let changed = base
        .clone()
        .and_then(|base| changed_since_main(repo_root, &base));
    (diff, changed)
}

pub(super) fn run_base_steps(
    repo_root: &Path,
    options: &Options,
    base: &Result<String, String>,
    results: &mut Vec<StepResult>,
) {
    run_step(
        results,
        "conflict-markers",
        explicit_skip(options, "conflict-markers"),
        || {
            run_command(
                repo_root,
                "node",
                &with_base(CONFLICT_MARKERS_FULL_ARGS, base.as_deref()?),
            )
        },
    );

    run_step(
        results,
        "test-hygiene",
        explicit_skip(options, "test-hygiene"),
        || {
            run_command(
                repo_root,
                "node",
                &with_base(TEST_HYGIENE_FULL_ARGS, base.as_deref()?),
            )
        },
    );
}
