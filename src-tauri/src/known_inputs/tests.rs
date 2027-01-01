use super::*;

fn known(set: &KnownInputs) -> usize {
    set.0.lock().unwrap().canonical.len()
}

fn text(path: &Path) -> String {
    path.display().to_string()
}

#[test]
fn a_regular_file_is_recorded_once_under_its_canonical_path() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("orders.csv");
    std::fs::write(&file, b"a,b\n").unwrap();
    let set = KnownInputs::default();

    assert!(set.record(&file));
    assert!(set.record(&dir.path().join(".").join("orders.csv")));
    assert_eq!(known(&set), 1);
}

#[test]
fn a_missing_path_and_a_folder_are_not_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let set = KnownInputs::default();

    assert!(!set.record(&dir.path().join("gone.csv")));
    assert!(!set.record(dir.path()));
    assert!(!set.record(Path::new("")));
    assert_eq!(known(&set), 0);
}

#[test]
fn a_recorded_file_is_known_and_missing_once_it_is_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("orders.csv");
    std::fs::write(&file, b"a,b\n").unwrap();
    let set = KnownInputs::default();
    set.record(&file);

    assert_eq!(set.lookup(&text(&file)), InputLookup::Known);
    std::fs::remove_file(&file).unwrap();
    assert_eq!(set.lookup(&text(&file)), InputLookup::Missing);
}

#[test]
fn an_unrecorded_file_and_a_folder_are_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("orders.csv");
    let other = dir.path().join("other.csv");
    std::fs::write(&file, b"a,b\n").unwrap();
    std::fs::write(&other, b"a,b\n").unwrap();
    let set = KnownInputs::default();
    set.record_all(&[text(&file), text(dir.path())]);

    assert_eq!(set.lookup(&text(&file)), InputLookup::Known);
    assert_eq!(set.lookup(&text(&other)), InputLookup::Unknown);
    assert_eq!(set.lookup(&text(dir.path())), InputLookup::Unknown);
    assert_eq!(
        set.lookup(&text(&dir.path().join("gone.csv"))),
        InputLookup::Unknown
    );
}

#[test]
fn a_folder_that_replaces_a_recorded_file_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("orders.csv");
    std::fs::write(&file, b"a,b\n").unwrap();
    let set = KnownInputs::default();
    set.record(&file);
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();

    assert_eq!(set.lookup(&text(&file)), InputLookup::Unknown);
}

#[test]
fn a_file_of_a_type_iqleb_does_not_read_is_never_known() {
    let dir = tempfile::tempdir().unwrap();
    let set = KnownInputs::default();

    for name in [
        "setup.exe",
        "run.sh",
        "orders.csv.lnk",
        "start.desktop",
        "plain",
    ] {
        let file = dir.path().join(name);
        std::fs::write(&file, b"a,b\n").unwrap();
        assert!(set.record(&file), "{name}");
        set.record_all(&[text(&file)]);

        assert_eq!(set.lookup(&text(&file)), InputLookup::Unknown, "{name}");
        std::fs::remove_file(&file).unwrap();
        assert_eq!(set.lookup(&text(&file)), InputLookup::Unknown, "{name}");
    }
    assert_eq!(known(&set), 0);
}

#[test]
fn a_compressed_and_an_upper_case_source_are_known() {
    let dir = tempfile::tempdir().unwrap();
    let set = KnownInputs::default();

    for name in ["orders.csv.gz", "ORDERS.XLSX", "photo.heic.png"] {
        let file = dir.path().join(name);
        std::fs::write(&file, b"a,b\n").unwrap();
        set.record(&file);

        assert_eq!(set.lookup(&text(&file)), InputLookup::Known, "{name}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_is_known_only_when_its_name_and_its_target_are_of_a_readable_type() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("orders.csv");
    let program = dir.path().join("run.sh");
    std::fs::write(&data, b"a,b\n").unwrap();
    std::fs::write(&program, b"a,b\n").unwrap();
    let link = |name: &str, target: &Path| {
        let link = dir.path().join(name);
        std::os::unix::fs::symlink(target, &link).unwrap();
        link
    };
    let to_data = link("alias.csv", &data);
    let to_program = link("harmless.csv", &program);
    let named_as_program = link("alias.sh", &data);
    let set = KnownInputs::default();
    for path in [&to_program, &named_as_program] {
        set.record(path);
    }
    assert_eq!(known(&set), 0);
    set.record(&to_data);

    assert_eq!(set.lookup(&text(&to_data)), InputLookup::Known);
    assert_eq!(set.lookup(&text(&data)), InputLookup::Known);
    for path in [&to_program, &program, &named_as_program] {
        assert_eq!(set.lookup(&text(path)), InputLookup::Unknown);
    }
}

#[cfg(windows)]
#[test]
fn the_name_as_sent_is_checked_as_well_as_the_file_it_resolves_to() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("orders.csv");
    std::fs::write(&file, b"a,b\n").unwrap();
    let other_spelling = format!("{}.", text(&file));
    let set = KnownInputs::default();

    assert!(set.record(Path::new(&other_spelling)));
    assert_eq!(set.lookup(&text(&file)), InputLookup::Unknown);

    set.record(&file);
    assert_eq!(set.lookup(&text(&file)), InputLookup::Known);
    assert_eq!(set.lookup(&other_spelling), InputLookup::Unknown);
}

#[test]
fn every_convert_command_records_the_inputs_it_is_given() {
    for (command, source) in [
        ("convert", include_str!("../commands/convert.rs")),
        (
            "convert_combined",
            include_str!("../commands/convert_combined.rs"),
        ),
        ("convert_plan", include_str!("../commands/convert_plan.rs")),
        (
            "convert_frames",
            include_str!("../commands/convert_frames.rs"),
        ),
        (
            "convert_members",
            include_str!("../commands/convert_members.rs"),
        ),
        (
            "convert_sheets",
            include_str!("../commands/convert_sheets.rs"),
        ),
        (
            "convert_slides",
            include_str!("../commands/convert_slides.rs"),
        ),
    ] {
        assert!(
            source.contains("crate::known_inputs::record_inputs(&app, "),
            "{command}"
        );
    }
}

#[test]
fn an_rtfd_bundle_directory_is_recorded_and_known() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = dir.path().join("note.rtfd");
    std::fs::create_dir(&bundle).unwrap();
    std::fs::write(bundle.join("TXT.rtf"), b"hello").unwrap();
    let set = KnownInputs::default();

    assert!(set.record(&bundle));
    assert_eq!(set.lookup(&text(&bundle)), InputLookup::Known);
    assert!(!set.record(dir.path()));
    assert_eq!(set.lookup(&text(dir.path())), InputLookup::Unknown);
}
