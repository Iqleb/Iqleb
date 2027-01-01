use super::*;

fn staged(directory: &Path, name: &str, bytes: &[u8]) -> TempOutput {
    stage(&directory.join(name), bytes).unwrap()
}

#[test]

fn a_failed_output_commit_leaves_an_existing_library_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("out.mtl");
    std::fs::write(&library, b"old").unwrap();
    let blocked = dir.path().join("out.obj");
    std::fs::create_dir(&blocked).unwrap();
    std::fs::write(blocked.join("keep"), b"x").unwrap();
    let temp = staged(dir.path(), "out.obj", b"obj");
    let sibling = staged(dir.path(), "out.mtl", b"new");
    let result = commit_outputs(temp, Some(sibling), &blocked, &library, OnExisting::Replace);
    assert!(result.is_err());
    assert_eq!(std::fs::read(&library).unwrap(), b"old");
}

#[test]

fn preserving_an_existing_library_still_writes_a_new_output() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("out.mtl");
    std::fs::write(&library, b"old").unwrap();
    let output = dir.path().join("out.obj");
    let temp = staged(dir.path(), "out.obj", b"obj");
    let sibling = staged(dir.path(), "out.mtl", b"new");
    commit_outputs(temp, Some(sibling), &output, &library, OnExisting::Preserve).unwrap();
    assert_eq!(std::fs::read(&output).unwrap(), b"obj");
    assert_eq!(std::fs::read(&library).unwrap(), b"old");
}

#[test]

fn replacing_writes_both_files() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("out.mtl");
    let output = dir.path().join("out.obj");
    let temp = staged(dir.path(), "out.obj", b"obj");
    let sibling = staged(dir.path(), "out.mtl", b"new");
    commit_outputs(temp, Some(sibling), &output, &library, OnExisting::Replace).unwrap();
    assert_eq!(std::fs::read(&output).unwrap(), b"obj");
    assert_eq!(std::fs::read(&library).unwrap(), b"new");
}

#[test]

fn a_sibling_is_read_only_up_to_the_limit_and_one_byte() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("big.mtl"), vec![b'a'; 64]).unwrap();
    std::fs::write(dir.path().join("fit.mtl"), vec![b'a'; 10]).unwrap();
    let limits = ModelLimits {
        sibling_bytes: 10,
        ..ModelLimits::default()
    };
    let message = read_sibling(dir.path(), "big.mtl", &limits)
        .unwrap_err()
        .to_string();
    assert!(message.contains("is 64 B"), "{message}");
    assert_eq!(
        read_sibling(dir.path(), "fit.mtl", &limits)
            .unwrap()
            .unwrap()
            .len(),
        10
    );
    assert!(read_sibling(dir.path(), "none.mtl", &limits)
        .unwrap()
        .is_none());
}

#[test]
fn replacing_overwrites_an_existing_library() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("out.mtl");
    std::fs::write(&library, b"old").unwrap();
    let output = dir.path().join("out.obj");
    std::fs::write(&output, b"old").unwrap();
    let temp = staged(dir.path(), "out.obj", b"obj");
    let sibling = staged(dir.path(), "out.mtl", b"new");
    commit_outputs(temp, Some(sibling), &output, &library, OnExisting::Replace).unwrap();
    assert_eq!(std::fs::read(&output).unwrap(), b"obj");
    assert_eq!(std::fs::read(&library).unwrap(), b"new");
}

#[test]
fn a_folder_named_like_the_library_is_not_a_library() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("x.mtl")).unwrap();
    assert!(read_sibling(dir.path(), "x.mtl", &ModelLimits::default())
        .unwrap()
        .is_none());
}

#[cfg(unix)]
#[test]
fn a_pipe_named_like_the_library_is_not_a_library_and_does_not_block() {
    let dir = tempfile::tempdir().unwrap();
    let pipe = dir.path().join("x.mtl");
    assert!(std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap()
        .success());
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        sender
            .send(read_bounded(&pipe, 1024).map(|found| found.is_none()))
            .ok();
    });
    let answer = receiver
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("opening the pipe blocked");
    assert!(answer.unwrap());
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_is_read_and_a_link_to_a_folder_is_not_a_library() {
    let dir = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("real.mtl"), b"newmtl a\n").unwrap();
    std::os::unix::fs::symlink(other.path().join("real.mtl"), dir.path().join("file.mtl")).unwrap();
    std::os::unix::fs::symlink(other.path(), dir.path().join("folder.mtl")).unwrap();
    let limits = ModelLimits::default();
    assert_eq!(
        read_sibling(dir.path(), "file.mtl", &limits)
            .unwrap()
            .unwrap(),
        b"newmtl a\n"
    );
    assert!(read_sibling(dir.path(), "folder.mtl", &limits)
        .unwrap()
        .is_none());
}

#[test]
fn a_cancelled_library_read_in_a_conversion_stops() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("a.mtl"),
        "newmtl m\nKd 1 1 1\n".repeat(40_000),
    )
    .unwrap();
    let obj = b"mtllib a.mtl\nusemtl m\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n".to_vec();
    let limits = ModelLimits::default();
    let cancelled = || true;
    let error = load_model(
        ModelFormat::Obj,
        obj.clone(),
        Some(dir.path()),
        &limits,
        &Cancel::when(&cancelled),
    )
    .unwrap_err();
    assert!(matches!(error, ModelError::Cancelled));
    assert!(load_model(
        ModelFormat::Obj,
        obj,
        Some(dir.path()),
        &limits,
        &Cancel::never()
    )
    .is_ok());
}

fn refuse(dir: &Path) -> Result<(), IqlebError> {
    let temp = staged(dir, "out.obj", b"obj");
    let sibling = staged(dir, "out.mtl", b"new");
    commit_outputs(
        temp,
        Some(sibling),
        &dir.join("out.obj"),
        &dir.join("out.mtl"),
        OnExisting::Refuse,
    )
}

#[test]
fn refusing_writes_both_files_when_both_names_are_free() {
    let dir = tempfile::tempdir().unwrap();
    refuse(dir.path()).unwrap();
    assert_eq!(std::fs::read(dir.path().join("out.obj")).unwrap(), b"obj");
    assert_eq!(std::fs::read(dir.path().join("out.mtl")).unwrap(), b"new");
}

#[test]
fn refusing_writes_neither_file_when_one_name_is_taken() {
    for (taken, free) in [("out.mtl", "out.obj"), ("out.obj", "out.mtl")] {
        let dir = tempfile::tempdir().unwrap();
        let existing = dir.path().join(taken);
        std::fs::write(&existing, b"old").unwrap();
        let error = refuse(dir.path()).unwrap_err();
        assert!(error.is_destination_occupied(), "{error}");
        assert_eq!(
            error.fields()[0],
            ("path", existing.display().to_string()),
            "{taken}"
        );
        assert_eq!(std::fs::read(&existing).unwrap(), b"old");
        assert!(!dir.path().join(free).exists(), "{free}");
    }
}

#[test]
fn replacing_only_the_library_is_noted_as_replaced() {
    for (existing, expected) in [
        (Some("out.mtl"), true),
        (Some("other.mtl"), false),
        (None, false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        if let Some(name) = existing {
            std::fs::write(dir.path().join(name), b"old").unwrap();
        }
        let output = dir.path().join("out.obj");
        let library = dir.path().join("out.mtl");
        let temp = staged(dir.path(), "out.obj", b"obj");
        let sibling = staged(dir.path(), "out.mtl", b"new");
        let (result, replaced) = crate::convert::watch_replaced(&output, || {
            commit_outputs(temp, Some(sibling), &output, &library, OnExisting::Replace)
        });
        result.unwrap();
        assert_eq!(replaced, expected, "{existing:?}");
    }
}
