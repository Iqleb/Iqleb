use super::support::*;
use super::*;

pub(super) fn plan_for(repo: &Repo, target: &Path, files: &[&str]) -> TestPlan {
    repo.publish_main();
    repo.branch_from_main("pr");
    for file in files {
        commit_file(repo.path(), file, "x");
    }
    plan_of(repo, target)
}

pub(super) fn plan_of(repo: &Repo, target: &Path) -> TestPlan {
    let base = git_in(repo.path(), &["rev-parse", "main"]);
    let head = git_in(repo.path(), &["rev-parse", "HEAD"]);
    test_plan(repo.path(), target, &base, &head).unwrap()
}

#[test]
fn test_plan_selects_the_tests_that_either_side_changed() {
    let repo = diverged(("cli/tests/mine.rs", "x"), ("core/tests/theirs.rs", "x"));
    let plan = plan_of(&repo, warm_target().path());

    assert!(plan.complete);
    assert_eq!(plan.note, "tests: 2 modules selected");
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(
        plan.steps[0].args[plan.steps[0].args.len() - 2..],
        owned(&["mine::", "theirs::"])[..]
    );
}

#[test]
fn test_plan_reports_an_empty_selection() {
    let repo = Repo::new();
    let plan = plan_for(&repo, warm_target().path(), &["notes.md"]);

    assert!(plan.complete);
    assert!(plan.steps.is_empty());
    assert_eq!(plan.note, "tests: 0 selected");
}

#[test]
fn test_plan_selects_the_whole_workspace_for_a_dependency_change() {
    for file in [
        "Cargo.lock",
        "Cargo.toml",
        "core/Cargo.toml",
        "core/fuzz/Cargo.lock",
        "rust-toolchain.toml",
        ".cargo/config.toml",
    ] {
        let repo = Repo::new();
        let plan = plan_for(&repo, warm_target().path(), &[file]);

        assert!(plan.complete, "{file}");
        assert_eq!(plan.note, "tests: whole workspace (dependency change)");
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].name, "tests-deps");
        assert_eq!(plan.steps[0].args, owned(FULL_TEST_ARGS));
        assert!(plan.steps[0].retry);
    }
}

#[test]
fn test_plan_selects_the_whole_workspace_when_only_the_base_changed_a_dependency() {
    let repo = diverged(("cli/tests/mine.rs", "x"), ("Cargo.lock", "x"));
    let plan = plan_of(&repo, warm_target().path());

    assert_eq!(plan.note, "tests: whole workspace (dependency change)");
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].name, "tests-deps");
}

#[test]
fn test_plan_selects_the_whole_workspace_when_both_sides_changed_a_dependency() {
    let repo = diverged(("Cargo.lock", "mine"), ("rust-toolchain.toml", "theirs"));
    let plan = plan_of(&repo, warm_target().path());

    assert_eq!(plan.note, "tests: whole workspace (dependency change)");
    assert_eq!(plan.steps.len(), 1);
}

#[test]
fn test_plan_does_not_treat_a_source_change_as_a_dependency_change() {
    let repo = Repo::new();
    let plan = plan_for(
        &repo,
        warm_target().path(),
        &["core/src/x.rs", "cargo_notes.txt"],
    );

    assert_eq!(
        plan.note,
        "tests: 0 selected (source change under core/src/ without a mapped target)"
    );
    assert!(plan.steps.is_empty());
}

#[test]
fn test_plan_refuses_a_cold_target_directory_without_building() {
    for path in ["Cargo.lock", "cli/tests/a.rs"] {
        let repo = Repo::new();
        let target = tempfile::tempdir().unwrap();
        let plan = plan_for(&repo, target.path(), &[path]);

        assert!(!plan.complete, "{path}");
        assert!(plan.steps.is_empty(), "{path}");
        assert_eq!(
            plan.note,
            format!(
                "tests: not run (no workspace test build in {})",
                target.path().display()
            ),
            "{path}"
        );
    }
}

#[test]
fn a_dependency_change_wins_over_the_module_selection() {
    let picked = select(&paths(&["Cargo.lock", "cli/tests/a.rs"]), &[], &[], &[]);

    assert!(picked.dependencies);
    assert!(!select(&paths(&["cli/tests/a.rs"]), &[], &[], &[]).dependencies);
    assert_eq!(test_steps(&picked).len(), 1);
    assert_eq!(test_steps(&picked)[0].name, "tests-deps");
}

#[test]
fn test_plan_refuses_more_than_the_module_cap() {
    let repo = Repo::new();
    let many: Vec<String> = (0..=MAX_MODULES)
        .map(|n| format!("cli/tests/m{n}.rs"))
        .collect();
    let files: Vec<&str> = many.iter().map(String::as_str).collect();
    let plan = plan_for(&repo, warm_target().path(), &files);

    assert!(!plan.complete);
    assert!(plan.steps.is_empty());
    assert_eq!(
        plan.note,
        format!(
            "tests: not run ({} modules; run the full preflight)",
            MAX_MODULES + 1
        )
    );
    let at_cap: Vec<&str> = files[..MAX_MODULES].to_vec();
    let repo = Repo::new();
    let plan = plan_for(&repo, warm_target().path(), &at_cap);
    assert!(plan.complete);
    assert_eq!(plan.steps.len(), 1);
}

#[test]
fn an_image_helper_change_selects_the_standalone_targets_but_not_the_registry_target() {
    let repo = Repo::new();
    commit_file(
        repo.path(),
        "iqleb-image/Cargo.toml",
        "[[test]]\nname = \"integration\"\n\n[[test]]\nname = \"gif_a\"\n",
    );
    commit_file(
        repo.path(),
        "iqleb-image/tests/integration.rs",
        "#[path = \"png_a.rs\"]\nmod png_a;\n",
    );
    let plan = plan_for(
        &repo,
        warm_target().path(),
        &["iqleb-image/tests/support/sample.rs"],
    );

    let targets = plan
        .steps
        .iter()
        .find(|step| step.name == "tests-targets")
        .unwrap();
    assert_eq!(
        targets.args[FULL_TEST_ARGS.len()..],
        owned(&["--test", "gif_a"])[..]
    );
    let modules = plan.steps.iter().find(|step| step.name == "tests").unwrap();
    assert_eq!(modules.args.last().unwrap(), "png_a::");
}
