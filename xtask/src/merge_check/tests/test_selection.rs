use super::support::*;
use super::test_plan::plan_of;
use super::*;
use crate::merge_check::select::expand_crates;

#[test]
fn select_maps_each_kind_of_test_file_to_a_filter_or_a_target() {
    let core = paths(&["claim_sweep", "roundtrip_props", "integration"]);
    let image = paths(&["gif_a", "gif_b"]);
    let picked = select(
        &paths(&[
            "core/tests/decimalss.rs",
            "core/tests/arrow_ipc/damaged_files.rs",
            "core/tests/arrow_ipc/common/x.rs",
            "core/tests/claim_sweep.rs",
            "core/tests/roundtrip_props/cases.rs",
            "cli/tests/image_to_pdf/mod.rs",
            "core-formats/tests/csp_guard.rs",
            "iqleb-image/tests/gif_a.rs",
            "xtask/tests/pr_evidence.rs",
            "cli/src/batch/tests.rs",
            "xtask/src/release_notes/tests/dates.rs",
            "core/src/detail/tests/mod.rs",
        ]),
        &core,
        &image,
        &[],
    );

    assert_eq!(
        picked.modules,
        set(&[
            "decimalss::",
            "arrow_ipc::",
            "image_to_pdf::",
            "csp_guard::",
            "pr_evidence::"
        ])
    );
    assert_eq!(
        picked.targets,
        set(&["claim_sweep", "roundtrip_props", "gif_a"])
    );
    assert_eq!(
        picked.units,
        set(&[
            "batch::tests::",
            "release_notes::tests::dates::",
            "detail::tests::"
        ])
    );
    assert_eq!(picked.len(), 11);
}

#[test]
fn select_skips_registries_sources_and_non_rust_files() {
    let picked = select(
        &paths(&[
            "core/tests/integration.rs",
            "cli/tests/integration.rs",
            "core-formats/tests/integration.rs",
            "xtask/tests/integration.rs",
            "core/src/detail.rs",
            "cli/src/batch.rs",
            "docs/ci/gates.md",
            "scripts/tests.mjs",
        ]),
        &paths(&["integration"]),
        &[],
        &[],
    );

    assert_eq!(picked, Selection::default());
}

#[test]
fn a_shared_helper_or_a_fixture_under_a_tests_folder_selects_its_whole_crate() {
    let picked = select(
        &paths(&[
            "core/tests/common/mod.rs",
            "cli/tests/common/run.rs",
            "core/tests/fixtures/people.csv",
            "core-formats/tests/snapshots/formats.json",
            "cli/src/batch/tests/rows.json",
            "xtask/tests/fixtures/a.txt",
        ]),
        &paths(&["claim_sweep", "integration"]),
        &[],
        &[],
    );

    assert_eq!(
        picked.crates,
        set(&["core", "cli", "core-formats", "xtask"])
    );
    assert!(picked.modules.is_empty() && picked.targets.is_empty());
    assert_eq!(picked.len(), 4);
}

#[test]
fn a_test_file_of_the_app_crates_runs_as_its_own_target() {
    let picked = select(
        &paths(&[
            "src-tauri/tests/capabilities.rs",
            "src-tauri/shell-ext/tests/menu.rs",
            "src-taurifoo/tests/other.rs",
        ]),
        &[],
        &[],
        &[],
    );

    assert_eq!(picked.targets, set(&["capabilities", "menu"]));
    assert!(picked.crates.is_empty() && picked.modules.is_empty());
}

#[test]
fn a_shared_helper_of_the_app_crates_selects_every_test_file_of_that_crate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut picked = select(
        &paths(&[
            "src-tauri/tests/common/mod.rs",
            "src-tauri/shell-ext/tests/fixtures/menu.txt",
        ]),
        &[],
        &[],
        &[],
    );

    assert_eq!(picked.crates, set(&["src-tauri", "src-tauri/shell-ext"]));
    expand_crates(&mut picked, root);

    let stems = |dir: &str| -> Vec<String> {
        std::fs::read_dir(root.join(dir))
            .unwrap()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".rs").map(str::to_string)
            })
            .collect()
    };
    let expected: std::collections::BTreeSet<String> = stems("src-tauri/tests")
        .into_iter()
        .chain(stems("src-tauri/shell-ext/tests"))
        .collect();
    assert!(expected.contains("capabilities") && expected.contains("menu"));
    assert!(!picked.targets.contains("common") && !picked.targets.contains("mod"));
    assert_eq!(picked.targets, expected);
    assert!(picked.crates.is_empty() && picked.modules.is_empty());
}

#[test]
fn a_whole_crate_expands_to_its_targets_and_registered_modules() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for krate in ["core-formats", "xtask"] {
        let helper = format!("{krate}/tests/common/mod.rs");
        let mut picked = select(&[helper], &[], &[], &[]);

        expand_crates(&mut picked, root);

        let registry =
            std::fs::read_to_string(root.join(krate).join("tests/integration.rs")).unwrap();
        let modules: std::collections::BTreeSet<String> = registry
            .lines()
            .filter_map(|line| line.strip_prefix("mod ")?.strip_suffix(';'))
            .map(|name| format!("{name}::"))
            .collect();
        assert!(!modules.is_empty(), "{krate}");
        assert_eq!(picked.modules, modules, "{krate}");
        assert!(
            picked.targets.is_empty() && picked.crates.is_empty(),
            "{krate}"
        );
    }
}

#[test]
fn only_the_integration_registries_contribute_modules_to_a_whole_crate() {
    let dir = tempfile::tempdir().unwrap();
    let tests = dir.path().join("cli/tests");
    std::fs::create_dir_all(&tests).unwrap();
    std::fs::write(dir.path().join("cli/Cargo.toml"), "[package]\n").unwrap();
    std::fs::write(tests.join("integration.rs"), "mod listed;\n").unwrap();
    std::fs::write(tests.join("helper.rs"), "mod extra;\n").unwrap();
    std::fs::write(tests.join("integration_notes.txt"), "mod note;\n").unwrap();
    let mut picked = select(&paths(&["cli/tests/common/mod.rs"]), &[], &[], &[]);

    expand_crates(&mut picked, dir.path());

    assert_eq!(picked.modules, set(&["listed::"]));
}

#[test]
fn a_whole_crate_leaves_out_every_integration_target_and_reads_every_registry() {
    let dir = tempfile::tempdir().unwrap();
    let tests = dir.path().join("core/tests");
    std::fs::create_dir_all(&tests).unwrap();
    std::fs::write(
        dir.path().join("core/Cargo.toml"),
        "[[test]]\nname = \"integration\"\n\n[[test]]\nname = \"integration_media\"\n\n[[test]]\nname = \"claim_sweep\"\n",
    )
    .unwrap();
    std::fs::write(tests.join("integration.rs"), "mod listed;\n").unwrap();
    std::fs::write(tests.join("integration_media.rs"), "mod media;\n").unwrap();
    let mut picked = select(&paths(&["core/tests/common/mod.rs"]), &[], &[], &[]);

    expand_crates(&mut picked, dir.path());

    assert_eq!(picked.targets, set(&["claim_sweep"]));
    assert_eq!(picked.modules, set(&["listed::", "media::"]));
}

#[test]
fn a_folder_that_only_holds_helpers_selects_its_whole_crate() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let plan = |path: &str| {
        let paths = [path.to_string()].into_iter().collect();
        plan_for_paths(root, warm_target().path(), paths).unwrap()
    };

    let helper = plan("core/tests/text_parallel_e2e/support.rs");
    assert!(!helper.complete, "{}", helper.note);
    assert!(
        helper.note.ends_with("modules; run the full preflight)"),
        "{}",
        helper.note
    );

    for module in [
        "core/tests/arrow_ipc/damaged_files.rs",
        "core/tests/geodata/geopackage.rs",
        "core/tests/deleted_module/cases.rs",
    ] {
        assert!(plan(module).note.contains("1 modules selected"), "{module}");
    }
}

#[test]
fn a_change_to_the_core_test_helpers_asks_for_the_full_preflight() {
    let repo = Repo::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for file in ["core/Cargo.toml", "core/tests/integration_text.rs"] {
        commit_file(
            repo.path(),
            file,
            &std::fs::read_to_string(root.join(file)).unwrap(),
        );
    }
    repo.publish_main();
    repo.branch_from_main("pr");
    commit_file(repo.path(), "core/tests/common/mod.rs", "x");
    let plan = plan_of(&repo, warm_target().path());

    assert!(!plan.complete, "{}", plan.note);
    assert!(
        plan.note.ends_with("modules; run the full preflight)"),
        "{}",
        plan.note
    );
}

#[test]
fn a_helper_under_an_image_tests_folder_selects_every_image_target() {
    let picked = select(
        &paths(&["iqleb-image/tests/support/sample_depth.rs"]),
        &[],
        &paths(&["gif_a", "gif_b"]),
        &paths(&["png_a::"]),
    );

    assert_eq!(picked.targets, set(&["gif_a", "gif_b"]));
    assert_eq!(picked.modules, set(&["png_a::"]));
}

#[test]
fn an_image_test_file_that_is_no_target_is_a_module_of_the_registry() {
    let picked = select(
        &paths(&[
            "iqleb-image/tests/png_a.rs",
            "iqleb-image/tests/gif_a.rs",
            "iqleb-image/tests/integration.rs",
        ]),
        &[],
        &paths(&["gif_a"]),
        &[],
    );

    assert_eq!(picked.modules, set(&["png_a::"]));
    assert_eq!(picked.targets, set(&["gif_a"]));
}

#[test]
fn every_image_test_file_is_a_target_or_a_registered_module() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let image = root.join("iqleb-image");
    let targets = test_targets(&std::fs::read_to_string(image.join("Cargo.toml")).unwrap());
    let registry = std::fs::read_to_string(image.join("tests/integration.rs")).unwrap();
    for entry in std::fs::read_dir(image.join("tests")).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".rs") else {
            continue;
        };
        let target = targets.iter().any(|target| target == stem);
        let module = registry.contains(&format!("mod {stem};"));
        assert!(target != module, "{name}");
    }
}

#[test]
fn an_image_test_with_process_wide_state_is_a_target_of_its_own() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let image = root.join("iqleb-image");
    let targets = test_targets(&std::fs::read_to_string(image.join("Cargo.toml")).unwrap());
    for entry in std::fs::read_dir(image.join("tests")).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".rs") else {
            continue;
        };
        let text = std::fs::read_to_string(entry.path()).unwrap();
        let sets_a_source = text.split("set_").skip(1).any(|rest| {
            rest.split('(')
                .next()
                .is_some_and(|name| name.ends_with("_source"))
        });
        let process_wide =
            sets_a_source || text.contains("#[global_allocator]") || text.contains("static SERIAL");
        assert!(
            !process_wide || targets.iter().any(|target| target == stem),
            "{name}"
        );
    }
}

#[test]
fn a_core_test_with_process_wide_state_is_a_target_of_its_own() {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../core");
    let targets = test_targets(&std::fs::read_to_string(core.join("Cargo.toml")).unwrap());
    let process_wide = [
        "#[global_allocator]",
        "env::set_var(",
        "env::remove_var(",
        "remove_live_claims(",
        "emit_diagnostic_reasons(",
    ];
    let mut standalone = 0;
    for entry in std::fs::read_dir(core.join("tests")).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".rs") else {
            continue;
        };
        let text = std::fs::read_to_string(entry.path()).unwrap();
        if process_wide.iter().any(|state| text.contains(state)) {
            assert!(targets.iter().any(|target| target == stem), "{name}");
            standalone += 1;
        }
    }
    assert!(standalone > 0);
}

#[test]
fn test_targets_reads_only_test_sections() {
    let manifest = "[package]\nname = \"iqleb-core\"\n\n[[test]]\nname = \"integration\"\npath = \"tests/integration.rs\"\n\n[[bench]]\nname = \"convert\"\n\n[[test]]\nname = \"claim_sweep\"\n";

    assert_eq!(test_targets(manifest), ["integration", "claim_sweep"]);
}

fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn every_rust_file_under_the_covered_tests_folders_maps_to_a_filter_or_a_target() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let core = test_targets(&std::fs::read_to_string(root.join("core/Cargo.toml")).unwrap());
    let image = paths(&["any"]);
    for krate in ["core", "cli", "core-formats", "iqleb-image", "xtask"] {
        let mut files = Vec::new();
        rust_files(&root.join(krate).join("tests"), &mut files);
        assert!(!files.is_empty(), "{krate}");
        for file in files {
            let relative = file
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let registry = relative
                .strip_prefix(&format!("{krate}/tests/integration"))
                .is_some_and(|rest| rest.ends_with(".rs") && !rest.contains('/'));
            let picked = select(std::slice::from_ref(&relative), &core, &image, &[]);
            assert!(registry || picked.len() > 0, "{relative}");
        }
    }
    let mut units = Vec::new();
    for krate in ["cli", "core", "iqleb-image", "xtask", "src-tauri"] {
        rust_files(&root.join(krate).join("src"), &mut units);
    }
    for file in units {
        let relative = file
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let is_test = relative.ends_with("/tests.rs") || relative.contains("/tests/");
        let picked = select(std::slice::from_ref(&relative), &core, &image, &[]);
        assert_eq!(picked.units.len(), usize::from(is_test), "{relative}");
    }
}

#[test]
fn a_modified_test_file_is_selected_as_well_as_an_added_one() {
    let repo = Repo::new();
    commit_file(repo.path(), "cli/tests/old.rs", "one");
    repo.publish_main();
    repo.branch_from_main("pr");
    commit_file(repo.path(), "cli/tests/old.rs", "two");
    let plan = plan_of(&repo, warm_target().path());

    assert_eq!(plan.note, "tests: 1 modules selected");
}

#[test]
fn the_module_cap_is_sixty() {
    assert_eq!(MAX_MODULES, 60);
}
