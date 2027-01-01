use super::super::walk::Walk;

#[test]
fn an_escaped_folder_is_joined_as_typed_and_not_matched_by_case() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("Sales[1]");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("a.csv"), "id\n1\n").unwrap();
    let typed = dir.path().join("sales[1]");
    let found = |part: &str| {
        let pattern = format!("{}/{part}/*.csv", dir.path().display());
        Walk::new(&pattern, true, 100)
            .unwrap()
            .filter_map(Result::ok)
            .count()
    };
    assert_eq!(found("sales[[]1[]]"), usize::from(typed.is_dir()));
    assert_eq!(found("Sales[[]1[]]"), 1);
    assert_eq!(found("Sales[[]?[]]"), 1);
}
