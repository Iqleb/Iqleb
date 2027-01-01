use std::path::{Path, PathBuf};

use iqleb_core::OutputFormat;
use serde_json::json;

use super::Planned;
use crate::commands::plan_folder::folder_plan;
use crate::error::AppError;
use crate::inputs::saving::{Saving, SavingArgs};
use crate::inputs::MAX_FANOUT_FILES;
use crate::known_folders::KnownFolders;
use crate::test_support::link_folder;
#[cfg(any(windows, target_os = "linux"))]
use crate::test_support::non_unicode_name;

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "id\n1\n").unwrap();
}

fn saving(out: &Path, rule: &str) -> Saving {
    let known = KnownFolders::default();
    known.record(out);
    serde_json::from_value::<SavingArgs>(json!({
        "folder": out.display().to_string(),
        "onExisting": rule,
    }))
    .unwrap()
    .planned(&known)
    .unwrap()
}

fn tree(root: &Path) -> Vec<PathBuf> {
    folder_plan(&[root.display().to_string()])
        .files
        .into_iter()
        .filter(|file| file.format.is_some())
        .map(|file| PathBuf::from(file.path))
        .collect()
}

fn plan_in(
    inputs: Vec<PathBuf>,
    root: &Path,
    saving: &Saving,
    to: OutputFormat,
) -> Result<Planned, AppError> {
    let items = inputs.into_iter().map(|input| (input, Ok(to))).collect();
    saving.kept_targets(items, Some(root))
}

fn plan(inputs: Vec<PathBuf>, root: &Path, out: &Path) -> Result<Planned, AppError> {
    plan_in(inputs, root, &saving(out, "number"), OutputFormat::Json)
}

fn outputs(planned: &[(PathBuf, super::Reservation)]) -> Vec<PathBuf> {
    planned
        .iter()
        .map(|(_, output)| output.as_ref().unwrap().path().to_path_buf())
        .collect()
}

fn source_and_output() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let (root, out) = (dir.path().join("source"), dir.path().join("output"));
    std::fs::create_dir(&out).unwrap();
    (dir, root, out)
}

#[test]
fn a_dropped_folder_tree_maps_each_file_to_its_relative_folder_under_the_output_folder() {
    let (_dir, root, out) = source_and_output();
    for name in [
        "top.csv",
        "2025/receipt.csv",
        "2025/q1/deep.csv",
        "2026/receipt.csv",
    ] {
        touch(&root.join(name));
    }

    let (planned, _created) = plan(tree(&root), &root, &out).unwrap();

    assert_eq!(
        planned
            .iter()
            .map(|(input, _)| input.clone())
            .collect::<Vec<_>>(),
        vec![
            root.join("2025").join("q1").join("deep.csv"),
            root.join("2025").join("receipt.csv"),
            root.join("2026").join("receipt.csv"),
            root.join("top.csv"),
        ]
    );
    assert_eq!(
        outputs(&planned),
        vec![
            out.join("2025").join("q1").join("deep.json"),
            out.join("2025").join("receipt.json"),
            out.join("2026").join("receipt.json"),
            out.join("top.json"),
        ]
    );
    assert!(out.join("2025").join("q1").is_dir());
}

#[test]
fn hidden_and_office_lock_entries_are_left_out_of_the_tree() {
    let (_dir, root, out) = source_and_output();
    for name in [
        "keep.csv",
        ".git/x.csv",
        ".hidden.csv",
        "~$lock.csv",
        "notes.unknown",
    ] {
        touch(&root.join(name));
    }

    let (planned, _created) = plan(tree(&root), &root, &out).unwrap();

    assert_eq!(outputs(&planned), vec![out.join("keep.json")]);
    assert!(!out.join(".git").exists());
}

#[test]
fn an_output_folder_inside_the_source_tree_is_never_converted_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    let out = root.join("converted");
    touch(&root.join("a.csv"));
    touch(&out.join("old.csv"));

    let (planned, _created) = plan(tree(&root), &root, &out).unwrap();

    assert_eq!(planned.len(), 2);
    assert_eq!(outputs(&planned[..1]), vec![out.join("a.json")]);
    let left_out = planned[1].1.as_ref().unwrap_err();
    assert_eq!(left_out.kind, "inside-output-folder");
    assert_eq!(
        left_out.fields["path"],
        out.join("old.csv").display().to_string()
    );
}

#[test]
fn a_file_outside_the_root_fails_alone_naming_the_root_as_given() {
    let (dir, root, out) = source_and_output();
    let stray = dir.path().join("elsewhere").join("stray.csv");
    touch(&root.join("2025").join("a.csv"));
    touch(&stray);

    let (planned, _created) = plan(
        vec![root.join("2025").join("a.csv"), stray.clone()],
        &root,
        &out,
    )
    .unwrap();

    assert_eq!(
        planned[0].1.as_ref().unwrap().path(),
        out.join("2025").join("a.json")
    );
    let error = planned[1].1.as_ref().unwrap_err();
    assert_eq!(error.kind, "outside-source-folder");
    assert_eq!(error.fields["path"], stray.display().to_string());
    assert_eq!(error.fields["folder"], root.display().to_string());
}

#[test]
fn an_existing_output_keeps_its_bytes_and_the_new_one_takes_a_free_name() {
    let (_dir, root, out) = source_and_output();
    touch(&root.join("2025").join("a.csv"));
    std::fs::create_dir_all(out.join("2025")).unwrap();
    std::fs::write(out.join("2025").join("a.json"), "old").unwrap();

    let (planned, _created) = plan(tree(&root), &root, &out).unwrap();

    assert_eq!(outputs(&planned), vec![out.join("2025").join("a (1).json")]);
    assert_eq!(
        std::fs::read_to_string(out.join("2025").join("a.json")).unwrap(),
        "old"
    );
}

#[test]
fn with_replace_an_existing_mirrored_output_is_replaced() {
    let (_dir, root, out) = source_and_output();
    touch(&root.join("2025").join("a.csv"));
    std::fs::create_dir_all(out.join("2025")).unwrap();
    std::fs::write(out.join("2025").join("a.json"), "old").unwrap();

    let (planned, _created) = plan_in(
        tree(&root),
        &root,
        &saving(&out, "replace"),
        OutputFormat::Json,
    )
    .unwrap();

    let reserved = planned[0].1.as_ref().unwrap();
    assert_eq!(reserved.path(), out.join("2025").join("a.json"));
    assert!(reserved.replaces());
}

#[test]
fn with_replace_an_output_that_is_an_input_of_the_same_run_is_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    touch(&root.join("2025").join("a.csv"));
    std::fs::write(root.join("2025").join("a.json"), "[{\"id\":1}]").unwrap();
    let inputs = [
        root.join("2025").join("a.csv"),
        root.join("2025").join("a.json"),
    ];

    let items = vec![
        (inputs[0].clone(), Ok(OutputFormat::Json)),
        (inputs[1].clone(), Ok(OutputFormat::Csv)),
    ];
    let (planned, _created) = saving(&root, "replace")
        .kept_targets(items, Some(&root))
        .unwrap();

    assert_eq!(
        outputs(&planned),
        vec![
            root.join("2025").join("a (1).json"),
            root.join("2025").join("a (1).csv"),
        ]
    );
    assert!(planned
        .iter()
        .all(|(_, output)| !output.as_ref().unwrap().replaces()));
}

#[test]
fn folders_the_plan_created_are_removed_when_they_stay_empty_and_kept_otherwise() {
    let (_dir, root, out) = source_and_output();
    std::fs::create_dir_all(out.join("existed")).unwrap();
    for name in ["existed/a.csv", "empty/deeper/b.csv", "filled/c.csv"] {
        touch(&root.join(name));
    }

    let (planned, created) = plan(tree(&root), &root, &out).unwrap();
    assert!(out.join("empty").join("deeper").is_dir());
    std::fs::write(out.join("filled").join("c.json"), "{}").unwrap();
    drop(planned);
    drop(created);

    assert!(out.join("existed").is_dir());
    assert!(!out.join("empty").exists());
    assert!(out.join("filled").join("c.json").is_file());
}

#[test]
fn a_dropped_link_to_a_folder_is_walked_and_mapped_under_the_resolved_root() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let link = dir.path().join("link");
    let out = dir.path().join("output");
    std::fs::create_dir(&out).unwrap();
    touch(&target.join("sub").join("a.csv"));
    link_folder(&link, &target);

    let (planned, _created) = plan(tree(&link), &link, &out).unwrap();

    assert_eq!(outputs(&planned), vec![out.join("sub").join("a.json")]);
}

#[test]
fn a_mirrored_folder_that_resolves_outside_the_output_folder_fails_alone_and_creates_nothing() {
    let (dir, root, out) = source_and_output();
    let away = dir.path().join("away");
    std::fs::create_dir_all(&away).unwrap();
    touch(&root.join("2025").join("q1").join("a.csv"));
    touch(&root.join("b.csv"));
    link_folder(&out.join("2025"), &away);

    let (planned, _created) = plan(tree(&root), &root, &out).unwrap();

    let error = planned[0].1.as_ref().unwrap_err();
    assert_eq!(error.kind, "outside-output-folder");
    assert_eq!(
        error.fields["path"],
        out.join("2025").join("q1").display().to_string()
    );
    assert_eq!(std::fs::read_dir(&away).unwrap().count(), 0);
    assert_eq!(planned[1].1.as_ref().unwrap().path(), out.join("b.json"));
}

fn plan_count(count: usize) -> Result<usize, AppError> {
    let (_dir, root, out) = source_and_output();
    std::fs::create_dir(&root).unwrap();
    let inputs: Vec<PathBuf> = (0..count)
        .map(|i| {
            let input = root.join(format!("{i:05}.csv"));
            std::fs::write(&input, "").unwrap();
            input
        })
        .collect();
    plan(inputs, &root, &out).map(|(planned, _created)| planned.len())
}

#[test]
fn a_tree_at_the_file_cap_is_planned() {
    assert_eq!(plan_count(MAX_FANOUT_FILES).unwrap(), MAX_FANOUT_FILES);
}

#[test]
fn a_tree_one_file_over_the_cap_is_refused_before_anything_is_planned() {
    let error = plan_count(MAX_FANOUT_FILES + 1).unwrap_err();
    assert_eq!(error.kind, "fanout-truncated");
    assert_eq!(error.fields["total"], (MAX_FANOUT_FILES + 1).to_string());
}

#[test]
fn a_missing_output_folder_refuses_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("source");
    let out = dir.path().join("gone");
    touch(&root.join("a.csv"));
    std::fs::create_dir(&out).unwrap();
    let chosen = saving(&out, "number");
    std::fs::remove_dir(&out).unwrap();

    let error = plan_in(tree(&root), &root, &chosen, OutputFormat::Json).unwrap_err();

    assert_eq!(error.kind, "io");
}

#[test]
fn files_are_planned_in_path_order_not_in_the_folder_listing_order() {
    let (_dir, root, out) = source_and_output();
    for name in ["a.csv", "B.csv", "c/x.csv", "D/y.csv"] {
        touch(&root.join(name));
    }

    let (planned, _created) = plan(tree(&root), &root, &out).unwrap();

    assert_eq!(
        outputs(&planned),
        vec![
            out.join("B.json"),
            out.join("D").join("y.json"),
            out.join("a.json"),
            out.join("c").join("x.json"),
        ]
    );
}

#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_non_unicode_name_in_the_tree_fails_alone_and_creates_no_folder() {
    let (_dir, root, out) = source_and_output();
    let odd = root.join("odd").join(non_unicode_name("caf", ".csv"));
    touch(&odd);
    touch(&root.join("z.csv"));

    let (planned, _created) = plan(vec![odd, root.join("z.csv")], &root, &out).unwrap();

    let error = planned[0].1.as_ref().unwrap_err();
    assert_eq!(error.kind, "non-unicode-name");
    assert!(!out.join("odd").exists());
    assert_eq!(planned[1].1.as_ref().unwrap().path(), out.join("z.json"));
}

#[cfg(target_os = "linux")]
#[test]
fn a_limit_below_the_worker_floor_refuses_the_tree_naming_the_limit() {
    use crate::test_exec::LockedSpawn;
    const CASE_ENV: &str = "IQLEB_MIRROR_OPEN_FILE_LIMIT_DIR";
    if let Some(dir) = std::env::var_os(CASE_ENV).map(PathBuf::from) {
        let root = dir.join("source");
        let out = dir.join("output");
        let error = plan(tree(&root), &root, &out).unwrap_err();
        assert_eq!(error.kind, "output-reservation-failed");
        assert!(error.message.contains("open-file limit is 32"));
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    touch(&dir.path().join("source").join("sub").join("a.csv"));
    std::fs::create_dir(dir.path().join("output")).unwrap();
    let child = std::process::Command::new("sh")
        .args(["-c", "ulimit -n 32; exec \"$0\" \"$@\""])
        .arg(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "inputs::mirror::tests::a_limit_below_the_worker_floor_refuses_the_tree_naming_the_limit",
            "--nocapture",
        ])
        .env(CASE_ENV, dir.path())
        .stdin(std::process::Stdio::null())
        .locked_output()
        .unwrap();
    assert!(
        child.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
}
