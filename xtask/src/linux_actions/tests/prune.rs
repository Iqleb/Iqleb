use super::*;

#[test]
fn write_all_removes_stale_files_from_nautilus_and_kde_only() {
    let tmp = tempfile::tempdir().unwrap();
    for sub in ["nautilus", "kde", "xfce"] {
        std::fs::create_dir_all(tmp.path().join(sub)).unwrap();
        std::fs::write(tmp.path().join(sub).join("stale.txt"), "old").unwrap();
    }
    std::fs::write(tmp.path().join("README.md"), "keep").unwrap();

    write_all(tmp.path()).unwrap();

    assert!(!tmp.path().join("nautilus/stale.txt").exists());
    assert!(!tmp.path().join("kde/stale.txt").exists());
    assert!(tmp.path().join("xfce/stale.txt").exists());
    assert!(tmp.path().join("README.md").exists());
}

#[test]
fn write_all_into_an_empty_directory_leaves_only_generated_files() {
    let tmp = tempfile::tempdir().unwrap();
    write_all(tmp.path()).unwrap();
    let again = tempfile::tempdir().unwrap();
    write_all(again.path()).unwrap();
    write_all(again.path()).unwrap();

    for sub in ["nautilus", "kde"] {
        let names = |root: &Path| {
            let mut v: Vec<_> = std::fs::read_dir(root.join(sub))
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            v.sort();
            v
        };
        assert_eq!(names(tmp.path()), names(again.path()));
    }
}
