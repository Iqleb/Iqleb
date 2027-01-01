use std::collections::BTreeSet;
use std::path::Path;

use super::select::{expand_crates, widen_helper_folders};
use super::*;

pub(super) fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| arg.to_string()).collect()
}

pub(super) fn keep_going(args: &[&str]) -> Vec<String> {
    let mut args = owned(args);
    args.insert(1, "--keep-going".to_string());
    args
}

pub(super) fn step(name: &'static str, args: Vec<String>) -> Step {
    Step {
        name,
        args,
        retry: false,
    }
}

pub(super) fn steps() -> Vec<Step> {
    let mut ipc = keep_going(GENERATOR_ARGS);
    ipc.push("--check".to_string());
    vec![
        step(
            ALLOC_LINT_STEP,
            owned(&[
                "xtask",
                "alloc-lint",
                "--rewrite-moves",
                "--fail-if-rewritten",
            ]),
        ),
        step(FMT_STEP, Vec::new()),
        step("clippy", keep_going(FULL_CLIPPY_ARGS)),
        step("clippy-features", keep_going(FEATURE_CLIPPY_ARGS)),
        step("ipc-contract", ipc),
        step("frontend-formats", owned(FRONTEND_FORMATS_CHECK_ARGS)),
        step("site-data", owned(SITE_DATA_CHECK_ARGS)),
        step("agent-skills", owned(AGENT_SKILLS_CHECK_ARGS)),
    ]
}

pub(super) const FULL_SKIPPED: &str = "fuzz_smoke_real (needs cargo-fuzz and ASan)";

pub(super) fn full_steps() -> Vec<Step> {
    let per_crate = |package: &str| owned(&["test", "-p", package, "--locked", "--no-fail-fast"]);
    let mut core = per_crate("iqleb-core");
    core.insert(3, "--tests".to_string());
    vec![
        step("tests-core", core),
        step("tests-image", per_crate("iqleb-image")),
        step("tests-cli", per_crate("iqleb-cli")),
        step("tests-xtask", owned(XTASK_TEST_ARGS)),
    ]
}

pub(super) fn test_hygiene_step(base: &str) -> Step {
    let mut args = owned(TEST_HYGIENE_FULL_ARGS);
    args.push(format!("origin/{base}"));
    step(TEST_HYGIENE_STEP, args)
}

pub(super) fn batch_steps(full: bool, base: &str) -> Vec<Step> {
    let mut all = steps();
    all.push(test_hygiene_step(base));
    if full {
        all.extend(full_steps());
    }
    all
}

pub(super) fn applicable_steps(
    dir: &Path,
    base_sha: &str,
    steps: &[Step],
) -> Result<Vec<Step>, String> {
    let changed = git(dir, &["diff", "--name-only", base_sha])?;
    let scanned = changed.lines().any(|path| {
        crate::alloc_lint::ROOTS
            .iter()
            .any(|root| path.strip_prefix(root).is_some_and(|r| r.starts_with('/')))
    });
    Ok(steps
        .iter()
        .filter(|step| scanned || step.name != ALLOC_LINT_STEP)
        .cloned()
        .collect())
}

pub(super) fn test_steps(selection: &Selection) -> Vec<Step> {
    let mut steps = Vec::new();
    if selection.dependencies {
        steps.push(Step {
            name: "tests-deps",
            args: owned(FULL_TEST_ARGS),
            retry: true,
        });
        return steps;
    }
    if !selection.modules.is_empty() || !selection.units.is_empty() {
        let mut args = owned(FULL_TEST_ARGS);
        for target in INTEGRATION_TARGETS.iter().chain(&[XTASK_TARGET]) {
            args.extend(["--test".to_string(), target.to_string()]);
        }
        if !selection.units.is_empty() {
            args.extend(owned(&["--lib", "--bins"]));
        }
        args.push("--".to_string());
        args.extend(selection.modules.iter().chain(&selection.units).cloned());
        steps.push(Step {
            name: "tests",
            args,
            retry: true,
        });
    }
    if !selection.targets.is_empty() {
        let mut args = owned(FULL_TEST_ARGS);
        for target in &selection.targets {
            args.extend(["--test".to_string(), target.clone()]);
        }
        steps.push(Step {
            name: "tests-targets",
            args,
            retry: true,
        });
    }
    steps
}

fn has_integration_binary(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        let stem = name.strip_suffix(".exe").unwrap_or(&name);
        stem.strip_prefix("integration_documents-")
            .is_some_and(|hash| !hash.is_empty() && hash.chars().all(|c| c.is_ascii_hexdigit()))
    })
}

pub(crate) fn has_test_build(target: &Path) -> bool {
    let debug = target.join("debug");
    if has_integration_binary(&debug.join("deps")) {
        return true;
    }
    let Ok(packages) = std::fs::read_dir(debug.join("build")) else {
        return false;
    };
    packages.flatten().any(|package| {
        let Ok(builds) = std::fs::read_dir(package.path()) else {
            return false;
        };
        builds
            .flatten()
            .any(|build| has_integration_binary(&build.path().join("out")))
    })
}

pub(super) fn changed_paths(
    dir: &Path,
    base_sha: &str,
    head_sha: &str,
) -> Result<BTreeSet<String>, String> {
    let merge_base = git(dir, &["merge-base", base_sha, head_sha])?;
    let mut paths = BTreeSet::new();
    for tip in [head_sha, base_sha] {
        let changed = git(
            dir,
            &[
                "diff",
                "-M",
                "--diff-filter=AM",
                "--name-only",
                &merge_base,
                tip,
            ],
        )?;
        paths.extend(changed.lines().map(str::to_string));
    }
    Ok(paths)
}

pub(super) fn test_plan(
    dir: &Path,
    target: &Path,
    base_sha: &str,
    head_sha: &str,
) -> Result<TestPlan, String> {
    plan_for_paths(dir, target, changed_paths(dir, base_sha, head_sha)?)
}

pub(super) fn batch_test_plan(
    dir: &Path,
    target: &Path,
    base_sha: &str,
    heads: &[String],
) -> Result<TestPlan, String> {
    let mut paths = BTreeSet::new();
    for head in heads {
        paths.extend(changed_paths(dir, base_sha, head)?);
    }
    plan_for_paths(dir, target, paths)
}

pub(super) fn plan_for_paths(
    dir: &Path,
    target: &Path,
    paths: BTreeSet<String>,
) -> Result<TestPlan, String> {
    let manifest = std::fs::read_to_string(dir.join("core/Cargo.toml")).unwrap_or_default();
    let image = dir.join("iqleb-image");
    let image_targets: Vec<String> =
        test_targets(&std::fs::read_to_string(image.join("Cargo.toml")).unwrap_or_default())
            .into_iter()
            .filter(|name| name != "integration")
            .collect();
    let image_modules: Vec<String> = std::fs::read_to_string(image.join("tests/integration.rs"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.strip_prefix("mod ")?.strip_suffix(';'))
        .map(|name| format!("{name}::"))
        .collect();
    let paths: Vec<String> = paths.into_iter().collect();
    let mut selection = select(
        &paths,
        &test_targets(&manifest),
        &image_targets,
        &image_modules,
    );
    widen_helper_folders(&mut selection, &paths, dir);
    expand_crates(&mut selection, dir);
    let count = selection.len();
    let not_built = || {
        let target = target.display();
        (
            format!("tests: not run (no workspace test build in {target})"),
            false,
        )
    };
    let (note, complete) = if selection.dependencies {
        if has_test_build(target) {
            (
                "tests: whole workspace (dependency change)".to_string(),
                true,
            )
        } else {
            not_built()
        }
    } else if count == 0 {
        (empty_note(&paths).to_string(), true)
    } else if count > MAX_MODULES {
        (
            format!("tests: not run ({count} modules; run the full preflight)"),
            false,
        )
    } else if !has_test_build(target) {
        not_built()
    } else {
        (format!("tests: {count} modules selected"), true)
    };
    let steps = if complete {
        test_steps(&selection)
    } else {
        Vec::new()
    };
    Ok(TestPlan {
        steps,
        note,
        complete,
    })
}

pub(super) fn passed_and_failed(output: &str) -> usize {
    output
        .lines()
        .filter(|line| line.starts_with("test result:"))
        .map(|line| {
            line.split(|c: char| !c.is_ascii_digit())
                .filter_map(|word| word.parse::<usize>().ok())
                .take(2)
                .sum::<usize>()
        })
        .sum()
}
