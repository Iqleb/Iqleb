use std::path::{Path, PathBuf};

use super::*;
use crate::test_support::link_folder;

fn write(dir: &Path, rel: &str) -> PathBuf {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "id\n1\n").unwrap();
    path
}

fn rel(parts: &[&str]) -> String {
    parts.iter().collect::<PathBuf>().display().to_string()
}

fn plan(path: &Path) -> FolderPlan {
    folder_plan(&[path.display().to_string()])
}

fn rels(plan: &FolderPlan) -> Vec<&str> {
    plan.files.iter().map(|file| file.rel.as_str()).collect()
}

fn find<'a>(plan: &'a FolderPlan, wanted: &str) -> &'a PlannedFile {
    plan.files
        .iter()
        .find(|file| file.rel == wanted)
        .unwrap_or_else(|| panic!("{wanted} missing from {:?}", rels(plan)))
}

#[test]
fn a_tree_lists_convertible_files_with_a_format_and_skipped_files_with_a_reason() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "a.csv",
        "sub/b.jpg",
        "sub/deep/c.heic",
        "README",
        ".hidden",
        "~$lock.xlsx",
        "Thumbs.db",
        "desktop.ini",
        "notes.qqq",
    ] {
        write(dir.path(), name);
    }

    let plan = plan(dir.path());

    assert_eq!(
        plan.root.as_deref(),
        Some(dir.path().display().to_string().as_str())
    );
    assert_eq!(plan.truncated, None);
    let mut expected = vec![
        rel(&["README"]),
        rel(&["a.csv"]),
        rel(&["notes.qqq"]),
        rel(&["sub", "b.jpg"]),
        rel(&["sub", "deep", "c.heic"]),
    ];
    expected.sort();
    assert_eq!(rels(&plan), expected);

    let csv = find(&plan, "a.csv");
    assert_eq!(csv.format, Some(InputFormat::Csv));
    assert_eq!(csv.skip, None);
    assert_eq!(csv.bytes, 5);
    assert_eq!(csv.path, dir.path().join("a.csv").display().to_string());
    assert_eq!(
        find(&plan, &rel(&["sub", "b.jpg"])).format,
        Some(InputFormat::Jpeg)
    );
    let heic = find(&plan, &rel(&["sub", "deep", "c.heic"]));
    assert_eq!(heic.format, None);
    assert_eq!(
        heic.skip,
        Some(FileSkip::Unsupported {
            name: "HEIC".into(),
            reason: "patent".into()
        })
    );
    assert_eq!(find(&plan, "README").skip, Some(FileSkip::NoExtension));
    assert_eq!(
        find(&plan, "notes.qqq").skip,
        Some(FileSkip::UnknownExtension)
    );
}

#[test]
fn the_plan_serializes_a_skip_as_a_tagged_object_and_leaves_out_empty_fields() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.csv");
    write(dir.path(), "c.heic");
    let value = serde_json::to_value(plan(dir.path())).unwrap();
    assert!(value.get("truncated").is_none(), "{value}");
    assert_eq!(value["files"][0]["format"], "csv");
    assert_eq!(value["files"][0]["family"], "tabular");
    assert!(value["files"][1].get("family").is_none(), "{value}");
    assert!(value["files"][0].get("skip").is_none(), "{value}");
    assert_eq!(
        value["files"][1]["skip"],
        serde_json::json!({ "kind": "unsupported", "name": "HEIC", "reason": "patent" })
    );
}

#[test]
fn a_selection_has_no_root_and_names_each_entry_from_its_own_name() {
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "z.csv");
    write(dir.path(), "Reports/q1.json");
    let plan = folder_plan(&[
        file.display().to_string(),
        dir.path().join("Reports").display().to_string(),
    ]);
    assert_eq!(plan.root, None);
    assert_eq!(rels(&plan), [rel(&["Reports", "q1.json"]), rel(&["z.csv"])]);
}

#[test]
fn a_file_given_twice_is_listed_once() {
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "a.csv").display().to_string();
    let folder = dir.path().display().to_string();
    let plan = folder_plan(&[file.clone(), file, folder.clone(), folder]);
    assert_eq!(rels(&plan), ["a.csv"]);
}

#[test]
fn a_missing_path_is_listed_as_not_a_regular_file() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("gone.csv").display().to_string();
    let plan = folder_plan(&[missing, write(dir.path(), "b.csv").display().to_string()]);
    assert_eq!(plan.files[1].skip, Some(FileSkip::NotARegularFile));
}

#[test]
fn more_than_the_cap_returns_the_first_files_by_order_and_the_real_total() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..=MAX_FANOUT_FILES {
        std::fs::write(dir.path().join(format!("f{i:04}.csv")), "").unwrap();
    }
    std::fs::write(dir.path().join("zz.heic"), "").unwrap();
    let plan = plan(dir.path());
    assert_eq!(plan.truncated, Some(MAX_FANOUT_FILES + 1));
    let convertible: Vec<_> = plan
        .files
        .iter()
        .filter(|file| file.format.is_some())
        .collect();
    assert_eq!(convertible.len(), MAX_FANOUT_FILES);
    assert_eq!(convertible[0].rel, "f0000.csv");
    assert_eq!(convertible[MAX_FANOUT_FILES - 1].rel, "f1999.csv");
    assert!(plan.files.iter().any(|file| file.rel == "zz.heic"));
}

#[test]
fn exactly_the_cap_is_not_truncated() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..MAX_FANOUT_FILES {
        std::fs::write(dir.path().join(format!("f{i:04}.csv")), "").unwrap();
    }
    let plan = plan(dir.path());
    assert_eq!(plan.truncated, None);
    assert_eq!(plan.files.len(), MAX_FANOUT_FILES);
}

#[test]
fn the_walk_lists_files_down_to_the_depth_limit_and_no_deeper() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.csv");
    write(dir.path(), "deeper/b.csv");
    let mut walk = Walk::default();
    walk.folder(dir.path(), Path::new(""), MAX_WALK_DEPTH);
    let listed: Vec<&str> = walk.files.iter().map(|file| file.rel.as_str()).collect();
    assert_eq!(listed, ["a.csv"]);
}

#[test]
fn the_walk_stops_at_its_entry_limit() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.csv");
    write(dir.path(), "b.csv");
    let mut walk = Walk {
        visited: MAX_WALK_ENTRIES - 1,
        ..Walk::default()
    };
    walk.folder(dir.path(), Path::new(""), 0);
    assert_eq!(walk.files.len(), 1);
}

#[test]
fn path_kinds_answer_folder_file_and_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "a.csv");
    assert_eq!(path_kind(dir.path()), Some(PathKind::Folder));
    assert_eq!(path_kind(&file), Some(PathKind::File));
    assert_eq!(path_kind(&dir.path().join("missing")), None);
    assert_eq!(
        serde_json::to_value([Some(PathKind::Folder), Some(PathKind::File), None]).unwrap(),
        serde_json::json!(["folder", "file", null])
    );
}

#[cfg(any(windows, unix))]
#[test]
fn a_linked_folder_inside_the_tree_is_not_walked() {
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "far.csv");
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "near.csv");
    link_folder(&dir.path().join("linked"), outside.path());
    assert_eq!(rels(&plan(dir.path())), ["near.csv"]);
}

#[cfg(unix)]
#[test]
fn a_linked_file_inside_the_tree_is_listed_as_a_file() {
    let outside = tempfile::tempdir().unwrap();
    let target = write(outside.path(), "far.csv");
    let dir = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(&target, dir.path().join("near.csv")).expect("symlink");
    let plan = plan(dir.path());
    assert_eq!(rels(&plan), ["near.csv"]);
    assert!(find(&plan, "near.csv").format.is_some());
}

#[cfg(any(windows, unix))]
#[test]
fn a_dropped_link_to_a_folder_is_walked() {
    let target = tempfile::tempdir().unwrap();
    write(target.path(), "inside.csv");
    let holder = tempfile::tempdir().unwrap();
    let link = holder.path().join("linked");
    link_folder(&link, target.path());
    let plan = plan(&link);
    assert_eq!(
        plan.root.as_deref(),
        Some(link.display().to_string().as_str())
    );
    assert_eq!(rels(&plan), ["inside.csv"]);
    assert_eq!(
        plan.files[0].path,
        link.join("inside.csv").display().to_string()
    );
}

#[cfg(unix)]
#[test]
fn an_unreadable_folder_is_listed_with_the_system_message() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable = std::fs::read_dir(&locked).is_ok();
    let plan = plan(dir.path());
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    if readable {
        return;
    }
    assert!(matches!(
        &plan.files[0].skip,
        Some(FileSkip::UnreadableFolder { message }) if !message.is_empty()
    ));
    assert_eq!(plan.files[0].rel, "locked");
}

#[test]
fn names_close_to_a_skipped_name_and_skipped_names_given_directly_are_listed() {
    let dir = tempfile::tempdir().unwrap();
    let near = ["MyThumbs.db", "Thumbs.db.csv", "a~$b.xlsx", "~a.csv"];
    for name in near {
        write(dir.path(), name);
    }
    let skipped = ["THUMBS.DB", "Desktop.INI", "._a.csv", "~$.csv"];
    for name in skipped {
        write(dir.path(), name);
    }

    assert_eq!(rels(&plan(dir.path())), near);
    for name in skipped {
        assert_eq!(rels(&plan(&dir.path().join(name))), [name]);
    }
}

#[cfg(unix)]
#[test]
fn a_path_through_a_linked_folder_is_the_same_file_and_a_linked_file_is_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let real = write(dir.path(), "real/a.csv");
    let alias = dir.path().join("alias");
    link_folder(&alias, &dir.path().join("real"));
    let link = dir.path().join("link.csv");
    std::os::unix::fs::symlink(&real, &link).expect("symlink");

    let plan = folder_plan(&[&real, &alias.join("a.csv"), &link].map(|p| p.display().to_string()));

    assert_eq!(rels(&plan), ["a.csv", "link.csv"]);
}

#[test]
fn rtfd_bundle_is_a_single_file_and_not_descended_into() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("note.rtfd");
    std::fs::create_dir(&bundle).unwrap();
    std::fs::write(bundle.join("TXT.rtf"), b"hello").unwrap();
    std::fs::write(bundle.join("pic.png"), b"1234").unwrap();

    assert_eq!(path_kind(&bundle), Some(PathKind::File));

    let lone = plan(&bundle);
    assert_eq!(lone.root, None);
    assert_eq!(rels(&lone), ["note.rtfd"]);
    assert_eq!(lone.files[0].format, Some(InputFormat::Rtfd));
    assert_eq!(lone.files[0].bytes, 9);

    let parent = plan(dir.path());
    assert_eq!(rels(&parent), ["note.rtfd"]);
    assert_eq!(parent.files[0].format, Some(InputFormat::Rtfd));
    assert_eq!(parent.files[0].bytes, 9);
}

#[test]
fn ensure_single_input_accepts_rtfd_bundle_and_refuses_regular_folder() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("note.rtfd");
    std::fs::create_dir(&bundle).unwrap();
    let regular = dir.path().join("folder");
    std::fs::create_dir(&regular).unwrap();

    assert!(crate::inputs::ensure_single_input(&bundle).is_ok());
    assert!(crate::inputs::ensure_single_input(&regular).is_err());
}

#[cfg(unix)]
#[test]
fn symlinked_rtfd_bundle_reports_zero_bundle_dir_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target_dir");
    std::fs::create_dir(&target).unwrap();
    std::fs::write(target.join("TXT.rtf"), b"secret payload").unwrap();
    let link = dir.path().join("evil.rtfd");
    std::os::unix::fs::symlink(&target, &link).unwrap();

    assert_eq!(crate::inputs::bundle_dir_bytes(&link), Some(0));
    assert_eq!(
        crate::inputs::bundle_dir_bytes(&PathBuf::from(format!("{}/", link.display()))),
        Some(0)
    );
}
