use super::*;

fn touch(path: &Path) {
    std::fs::write(path, b"").expect("create collision file");
}

#[test]
fn skips_every_taken_counter_in_the_collision_loop() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv");
    touch(&dir.path().join("data.parquet"));
    touch(&dir.path().join("data (1).parquet"));
    touch(&dir.path().join("data (2).parquet"));

    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    assert_eq!(output.path(), dir.path().join("data (3).parquet"));
}

#[test]
fn sheet_outputs_are_named_by_the_engine_one_per_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("report.xlsx");
    let sheets = vec!["Sheet1".to_string(), "Q1 Sales".to_string()];

    let planned = plan_sheet_outputs(&book, &sheets, OutputFormat::Parquet).unwrap();
    assert_eq!(
        planned
            .iter()
            .map(|(name, output)| (name.clone(), output.as_ref().unwrap().path().to_path_buf()))
            .collect::<Vec<_>>(),
        vec![
            (
                "Sheet1".to_string(),
                dir.path().join("report-Sheet1.parquet")
            ),
            (
                "Q1 Sales".to_string(),
                dir.path().join("report-Q1 Sales.parquet")
            ),
        ]
    );
}

#[test]
fn sheets_that_sanitize_alike_keep_their_names_and_get_distinct_outputs() {
    for (sheets, outputs) in [
        (
            ["R&D <Q>", "R&D _Q_"],
            ["book-R&D _Q_.csv", "book-R&D _Q_ (1).csv"],
        ),
        (["a/b", "a:b"], ["book-a_b.csv", "book-a_b (1).csv"]),
        (["a\u{202E}b", "a_b"], ["book-a_b.csv", "book-a_b (1).csv"]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let names = sheets.map(str::to_string);
        let planned =
            plan_sheet_outputs(&dir.path().join("book.xlsx"), &names, OutputFormat::Csv).unwrap();
        assert_eq!(planned.len(), 2, "{sheets:?}");
        for ((name, output), (sheet, file)) in planned.iter().zip(sheets.iter().zip(outputs)) {
            assert_eq!(name, sheet);
            assert_eq!(output.as_ref().unwrap().path(), dir.path().join(file));
        }
    }
}

#[test]
fn sheet_outputs_step_over_files_already_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let book = dir.path().join("book.xlsx");
    touch(&dir.path().join("book-Data.csv"));

    let planned = plan_sheet_outputs(&book, &["Data".to_string()], OutputFormat::Csv).unwrap();
    assert_eq!(
        planned[0].1.as_ref().unwrap().path(),
        dir.path().join("book-Data (1).csv")
    );
}

#[test]
fn parquet_to_parquet_recompression_never_targets_its_own_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.parquet");
    touch(&input);

    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    assert_eq!(output.path(), dir.path().join("data (1).parquet"));
    assert_ne!(
        output.path(),
        input,
        "must never write over the source file"
    );
}

#[test]
fn multi_dot_stem_keeps_the_inner_dots_and_counts_after_them() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.backup.csv");
    touch(&dir.path().join("data.backup.parquet"));

    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    assert_eq!(output.path(), dir.path().join("data.backup (1).parquet"));
}

#[test]
fn a_compressed_input_plans_an_output_without_the_inner_extension() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv.gz");

    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    assert_eq!(output.path(), dir.path().join("data.parquet"));
}

#[test]
fn a_compressed_input_counts_collisions_after_the_corrected_stem() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("data.csv.gz");
    touch(&dir.path().join("data.parquet"));

    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    assert_eq!(output.path(), dir.path().join("data (1).parquet"));
}

#[test]
fn collision_counter_works_beyond_max_path() {
    let dir = tempfile::tempdir().unwrap();
    let mut deep = dir.path().to_path_buf();
    while deep.as_os_str().len() < 300 {
        deep.push("subdirectory-with-a-deliberately-long-name");
    }
    std::fs::create_dir_all(&deep).unwrap();

    let input = deep.join("data.csv");
    touch(&deep.join("data.parquet"));

    let output = unique_output_path(&input, OutputFormat::Parquet).unwrap();
    assert_eq!(output.path(), deep.join("data (1).parquet"));
    assert!(output.path().as_os_str().len() > 260);
}

#[test]
fn fanout_cap_is_what_it_is() {
    assert_eq!(MAX_FANOUT_FILES, 2000);
}
