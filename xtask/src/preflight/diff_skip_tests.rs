use super::diff_skip::{diff_skip_reason, doc_reader_tests, narrows_node_suites, DOC_READERS};
use super::tests::argument_parsing::defaults;
use super::tests::git_fixture::git_in;
use super::*;
use std::io::Write;
use std::path::PathBuf;

const DOCS: &str = "docs";
const STEPS: [&str; 10] = [
    "fmt",
    "clippy",
    "clippy-features",
    "test-workspace",
    "ipc-contract",
    "fuzzing-build",
    "typecheck",
    "frontend",
    "gui-smoke",
    "other-platform",
];
const UNTOUCHED: [&str; 7] = [
    "test",
    "node-script-tests",
    "docs-lint",
    "mockdata",
    "deny",
    "msrv",
    "unknown-step",
];
const FRONTEND_STEPS: [&str; 3] = ["typecheck", "frontend", "gui-smoke"];

fn changed(paths: &[&str]) -> Result<Vec<String>, String> {
    Ok(paths.iter().map(|path| path.to_string()).collect())
}

fn skipped(paths: &[&str]) -> Vec<&'static str> {
    let diff = changed(paths);
    STEPS
        .into_iter()
        .filter(|step| diff_skip_reason(step, &diff).is_some())
        .collect()
}

fn all_but(excluded: &[&str]) -> Vec<&'static str> {
    STEPS
        .into_iter()
        .filter(|step| !excluded.contains(step))
        .collect()
}

#[test]
fn each_path_class_skips_exactly_the_steps_it_cannot_affect() {
    let cases: Vec<(&str, Vec<&str>)> = vec![
        ("docs/ci.md", STEPS.to_vec()),
        ("README.md", STEPS.to_vec()),
        ("THIRD-PARTY-NOTICES.md", vec!["other-platform"]),
        ("docs/reference/cli.md", STEPS.to_vec()),
        ("docs/reference/formats/tabular.md", STEPS.to_vec()),
        ("docs/reference/notes.md", STEPS.to_vec()),
        ("docs/architecture/notes.md", STEPS.to_vec()),
        (
            "docs/design/accessibility-table.md",
            all_but(&["frontend", "gui-smoke"]),
        ),
        ("scripts/ci/classify-changes.mjs", STEPS.to_vec()),
        (".agents/policy/changed-files.mjs", STEPS.to_vec()),
        (".claude/skills/x/SKILL.md", STEPS.to_vec()),
        (".codex/hooks/smoke.test.mjs", STEPS.to_vec()),
        (".githooks/pre-commit", STEPS.to_vec()),
        ("tools/mockdata/x.py", STEPS.to_vec()),
        (
            "xtask/src/preflight.rs",
            all_but(&["fmt", "clippy", "ipc-contract", "other-platform"]),
        ),
        (
            ".github/workflows/ci.yml",
            all_but(&["typecheck", "frontend", "gui-smoke"]),
        ),
        (
            "scripts/gui-smoke.mjs",
            all_but(&["typecheck", "frontend", "gui-smoke"]),
        ),
        (
            "scripts/png-diff.mjs",
            all_but(&["typecheck", "frontend", "gui-smoke"]),
        ),
        (
            "scripts/e2e/checks.mjs",
            all_but(&["typecheck", "frontend", "gui-smoke"]),
        ),
        ("scripts/e2e/run.mjs", STEPS.to_vec()),
        ("core/src/lib.rs", FRONTEND_STEPS.to_vec()),
        ("cli/src/main.rs", FRONTEND_STEPS.to_vec()),
        ("iqleb-image/src/lib.rs", FRONTEND_STEPS.to_vec()),
        ("bench/src/main.rs", FRONTEND_STEPS.to_vec()),
        ("core-formats/src/lib.rs", vec!["frontend", "gui-smoke"]),
        ("src/App.tsx", vec!["other-platform"]),
        ("src/formats.generated.ts", vec!["other-platform"]),
        ("src/ipc.generated.ts", vec!["other-platform"]),
        ("package.json", vec!["other-platform"]),
        ("pnpm-lock.yaml", vec!["other-platform"]),
        ("index.html", vec!["other-platform"]),
        ("vite.config.ts", vec!["other-platform"]),
        ("tsconfig.json", vec!["other-platform"]),
        ("public/logo.svg", vec!["other-platform"]),
        ("src-tauri/src/ipc_contract.rs", vec![]),
        ("src-tauri/tauri.conf.json", vec!["other-platform"]),
        ("Cargo.toml", vec![]),
        ("Cargo.lock", vec![]),
        ("rust-toolchain.toml", vec![]),
        ("core/fuzz/Cargo.toml", FRONTEND_STEPS.to_vec()),
        ("data/test_datasets/a.csv", vec!["other-platform"]),
        ("man/iqleb.1", vec!["other-platform"]),
        ("something/unknown.bin", vec!["other-platform"]),
    ];
    for (path, expected) in cases {
        assert_eq!(skipped(&[path]), expected, "{path}");
    }
}

#[test]
fn a_mixed_diff_skips_only_what_every_path_cannot_affect() {
    assert_eq!(
        skipped(&["docs/ci.md", "core/src/lib.rs"]),
        FRONTEND_STEPS.to_vec()
    );
    assert_eq!(
        skipped(&["docs/ci.md", "src/App.tsx"]),
        vec!["other-platform"]
    );
    assert_eq!(
        skipped(&["docs/ci.md", "xtask/src/x.rs", "scripts/a.mjs"]),
        all_but(&["fmt", "clippy", "ipc-contract", "other-platform"])
    );
    assert_eq!(
        skipped(&["docs/ci.md", "docs/reference/cli.md"]),
        STEPS.to_vec()
    );
    assert_eq!(skipped(&["docs/ci.md", "Cargo.toml"]), Vec::<&str>::new());
}

#[test]
fn steps_outside_the_table_are_never_skipped() {
    for step in UNTOUCHED {
        for path in [
            "docs/ci.md",
            "scripts/a.mjs",
            "core/src/lib.rs",
            "xtask/src/x.rs",
        ] {
            assert!(
                diff_skip_reason(step, &changed(&[path])).is_none(),
                "{step} {path}"
            );
        }
    }
}

#[test]
fn an_empty_or_failed_diff_runs_everything() {
    for step in STEPS {
        assert!(diff_skip_reason(step, &Ok(Vec::new())).is_none(), "{step}");
        assert!(
            diff_skip_reason(step, &Err("no base".to_string())).is_none(),
            "{step}"
        );
    }
}

#[test]
fn the_reason_names_the_step_and_the_diff_safe_mark() {
    let reason = diff_skip_reason("gui-smoke", &changed(&["core/src/lib.rs"])).unwrap();
    assert!(reason.contains("gui-smoke"), "{reason}");
    assert!(reason.contains("vs origin/main"), "{reason}");
    assert!(reason.ends_with("[diff-safe]"), "{reason}");
}

#[test]
fn a_path_the_frontend_classifier_counts_as_input_never_skips_a_frontend_step() {
    let paths = [
        "src/App.tsx",
        "src/formats.generated.ts",
        "public/a.svg",
        "package.json",
        "pnpm-lock.yaml",
        "pnpm-workspace.yaml",
        "vitest.config.ts",
        "scripts/gui-smoke.mjs",
        "scripts/gui-smoke-chrome.mjs",
        "scripts/gui-smoke-chrome.test.mjs",
        "scripts/gui-smoke-cleanup.mjs",
        "scripts/gui-smoke-cleanup.test.mjs",
        "scripts/png-diff.mjs",
        "scripts/png-diff.test.mjs",
        "index.html",
        "tsconfig.json",
        "tsconfig.node.json",
        "vite.config.ts",
        "THIRD-PARTY-NOTICES.md",
        ".github/workflows/ci.yml",
        "docs/ci.md",
        "core/src/lib.rs",
        "scripts/ci/classify-changes.mjs",
    ];
    for path in paths {
        let mut child = Command::new("node")
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
            .args(["scripts/ci/classify-changes.mjs", "--field", "frontend"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(path.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        let frontend = String::from_utf8_lossy(&output.stdout).trim() == "true";
        if frontend {
            for step in FRONTEND_STEPS {
                assert!(
                    diff_skip_reason(step, &changed(&[path])).is_none(),
                    "{path} {step}"
                );
            }
        }
    }
}

fn write(dir: &Path, name: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, name).unwrap();
}

#[test]
fn the_skip_diff_sees_deleted_and_untracked_files_but_docs_lint_input_does_not_see_deletions() {
    let repo = tempfile::tempdir().unwrap();
    git_in(repo.path(), &["init", "--quiet"]);
    write(repo.path(), "src/old.ts");
    write(repo.path(), "keep.txt");
    git_in(repo.path(), &["add", "."]);
    git_in(repo.path(), &["commit", "--quiet", "-m", "base"]);
    git_in(
        repo.path(),
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    std::fs::remove_file(repo.path().join("src/old.ts")).unwrap();
    write(repo.path(), "src/new.ts");
    write(repo.path(), "notes/new.md");
    git_in(repo.path(), &["add", "notes/new.md"]);

    let mut seen = changed_with_deleted_and_untracked(repo.path(), "origin/main").unwrap();
    seen.sort();
    assert_eq!(seen, ["notes/new.md", "src/new.ts", "src/old.ts"]);
    assert_eq!(
        changed_since_main(repo.path(), "origin/main").unwrap(),
        ["notes/new.md"]
    );
    assert!(diff_skip_reason("typecheck", &Ok(seen)).is_none());
}

fn full_options(all_steps: bool, skip: &[&str]) -> Options {
    Options {
        all_steps,
        skip: skip.iter().map(|step| step.to_string()).collect(),
        ..defaults()
    }
}

#[test]
fn all_steps_runs_every_step_even_when_the_diff_allows_a_skip() {
    let diff = changed(&["core/src/lib.rs"]);
    for step in FRONTEND_STEPS {
        assert!(
            step_skip(&full_options(false, &[]), &diff, step).is_some(),
            "{step}"
        );
        assert!(
            step_skip(&full_options(true, &[]), &diff, step).is_none(),
            "{step}"
        );
    }
}

#[test]
fn an_explicit_skip_keeps_its_own_reason_over_the_diff_reason() {
    let diff = changed(&["core/src/lib.rs"]);
    assert_eq!(
        step_skip(&full_options(false, &["gui-smoke"]), &diff, "gui-smoke").as_deref(),
        Some("--skip gui-smoke")
    );
}

#[test]
fn the_workspace_test_is_narrowed_only_for_docs_and_tooling_without_an_explicit_skip() {
    let docs = changed(&["docs/ci.md"]);
    assert!(narrowed_test_reason(&full_options(false, &[]), &docs).is_some());
    assert!(narrowed_test_reason(&full_options(true, &[]), &docs).is_none());
    assert!(narrowed_test_reason(&full_options(false, &["test"]), &docs).is_none());
    assert!(
        narrowed_test_reason(&full_options(false, &[]), &changed(&["core/src/lib.rs"])).is_none()
    );
}

fn unlisted_doc_reads(source: &str) -> Vec<String> {
    source
        .match_indices("docs/")
        .filter(|(at, _)| source[..*at].ends_with('"') || source[..*at].ends_with("../"))
        .map(|(at, _)| {
            source[at..]
                .chars()
                .take_while(|c| !c.is_whitespace() && !matches!(c, '"' | '\'' | ')' | ','))
                .collect::<String>()
        })
        .filter(|path| path.ends_with(".md"))
        .filter(|path| !DOC_READERS.iter().any(|(doc, _)| doc == path))
        .collect()
}

#[test]
fn the_doc_read_guard_flags_a_doc_the_list_lacks() {
    assert_eq!(
        unlisted_doc_reads(&format!(r#"join("../{DOCS}/new.md")"#)),
        [format!("{DOCS}/new.md")]
    );
    assert_eq!(
        unlisted_doc_reads(&format!(r#""{DOCS}/ci.md""#)),
        [format!("{DOCS}/ci.md")]
    );
    assert!(unlisted_doc_reads(&format!(r#"join("../{DOCS}/reference/cli.md")"#)).is_empty());
    assert!(unlisted_doc_reads(&format!(r#"url("https://example.com/{DOCS}/a.md")"#)).is_empty());
}

fn rust_sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "target") {
                rust_sources(&path, found);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn a_changed_doc_runs_only_the_tests_that_read_it() {
    assert!(doc_reader_tests(&changed(&[
        "docs/reference/formats/tabular/parquet-arrow.md"
    ]))
    .is_empty());
    let runs = doc_reader_tests(&changed(&[
        "docs/reference/formats/tabular.md",
        "docs/reference/formats/images.md",
    ]));
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].last(), Some(&"docx_to_markdown::dollar_text::"));
}

#[test]
fn a_known_diff_runs_only_the_node_suites_it_can_affect() {
    assert!(narrows_node_suites(&changed(&["docs/ci.md", "README.md"])));
    assert!(narrows_node_suites(&changed(&[
        "core/src/lib.rs",
        "scripts/mutation-sweep.mjs"
    ])));
    assert!(!narrows_node_suites(&changed(&[])));
    assert!(!narrows_node_suites(&Err("no diff".to_string())));
}

#[test]
fn no_workspace_test_reads_a_doc_that_the_narrowing_list_lacks() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut sources = Vec::new();
    for crate_dir in [
        "core",
        "cli",
        "core-formats",
        "iqleb-image",
        "src-tauri",
        "bench",
    ] {
        rust_sources(&root.join(crate_dir), &mut sources);
    }
    assert!(!sources.is_empty());
    for source in sources {
        let text = std::fs::read_to_string(&source).unwrap();
        let unlisted = unlisted_doc_reads(&text);
        assert!(
            unlisted.is_empty(),
            "{} reads {unlisted:?}; add it to DOC_READERS in xtask/src/preflight/diff_skip.rs",
            source.display()
        );
    }
}

#[test]
fn api_surface_is_skipped_unless_a_surface_input_changed() {
    let step = crate::api_surface::STEP;
    let reason = diff_skip_reason(
        step,
        &Ok(vec![
            "cli/src/lib.rs".to_string(),
            "core/tests/convert_with.rs".to_string(),
        ]),
    )
    .expect("a diff outside the surface inputs skips the step");
    assert!(reason.ends_with("[diff-safe]"), "{reason}");
    for touched in [
        "core/src/lib.rs",
        "core-formats/src/lib.rs",
        "iqleb-image/src/lib.rs",
        "docs/architecture/library-api-surface.tsv",
    ] {
        assert_eq!(
            diff_skip_reason(
                step,
                &Ok(vec!["cli/src/lib.rs".to_string(), touched.to_string()])
            ),
            None,
            "{touched}"
        );
    }
    assert_eq!(diff_skip_reason(step, &Ok(Vec::new())), None);
}

#[test]
fn a_change_to_the_code_that_runs_a_shared_step_runs_that_step() {
    for (step, module) in [
        ("fuzzing-build", "shared_graph"),
        ("independent-readers", "shared_graph"),
        ("api-surface", "shared_rustdoc"),
    ] {
        for name in [module, "cargo_step", "steps"] {
            let path = format!("xtask/src/preflight/{name}.rs");
            assert_eq!(
                diff_skip_reason(step, &Ok(vec![path])),
                None,
                "{step} {name}"
            );
        }
        let other = "xtask/src/preflight/usage.rs".to_string();
        assert!(diff_skip_reason(step, &Ok(vec![other])).is_some(), "{step}");
    }
}
