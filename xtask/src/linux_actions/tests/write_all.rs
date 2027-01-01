use super::*;

#[test]
fn write_all_produces_one_nautilus_and_kde_file_per_output_format() {
    let tmp = tempfile::tempdir().unwrap();
    write_all(tmp.path()).unwrap();

    let nautilus: Vec<_> = std::fs::read_dir(tmp.path().join("nautilus"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    let kde: Vec<_> = std::fs::read_dir(tmp.path().join("kde"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(nautilus.len(), offered_targets().len());
    assert_eq!(
        kde.len(),
        offered_targets()
            .into_iter()
            .map(|target| kde_service_menus(target).len())
            .sum::<usize>()
    );
    assert!(tmp.path().join("xfce/iqleb-uca-fragment.xml").is_file());
}

#[cfg(unix)]
#[test]
fn write_all_writes_every_nautilus_script_as_mode_0755() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().unwrap();
    write_all(tmp.path()).unwrap();

    for entry in std::fs::read_dir(tmp.path().join("nautilus")).unwrap() {
        let path = entry.unwrap().path();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o755, "{} has mode {mode:o}", path.display());
    }
}
