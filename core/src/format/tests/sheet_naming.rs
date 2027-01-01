use super::*;

#[test]
fn sheet_selector_parses_index_name_and_all() {
    assert_eq!(
        "2".parse::<SheetSelector>().unwrap(),
        SheetSelector::Index(2)
    );
    assert_eq!(
        "Sales".parse::<SheetSelector>().unwrap(),
        SheetSelector::Name("Sales".to_string())
    );
    for spelling in ["all", "All", "ALL"] {
        assert_eq!(
            spelling.parse::<SheetSelector>().unwrap(),
            SheetSelector::All,
            "{spelling}"
        );
    }
}

#[cfg(any(unix, windows))]
fn native_name(marker: u8, tail: &str) -> std::ffi::OsString {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let units: Vec<u16> = "book-"
            .encode_utf16()
            .chain([0xD800 + u16::from(marker)])
            .chain(tail.encode_utf16())
            .collect();
        std::ffi::OsString::from_wide(&units)
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let mut bytes = b"book-".to_vec();
        bytes.push(0x80 + marker);
        bytes.extend_from_slice(tail.as_bytes());
        std::ffi::OsString::from_vec(bytes)
    }
}

#[cfg(any(unix, windows))]
#[test]
fn sheet_output_path_preserves_native_stems() {
    let dir = Path::new("data");
    for (marker, tail, suffix) in [(0, ".xlsx", "-people.csv"), (1, ".xlsx.gz", "-people.csv")] {
        let input = dir.join(native_name(marker, tail));
        let mut expected = native_name(marker, "");
        expected.push(suffix);
        assert_eq!(
            sheet_output_path(&input, "people", OutputFormat::Csv),
            dir.join(expected)
        );
    }
    assert_ne!(
        sheet_output_path(
            &dir.join(native_name(0, ".xlsx")),
            "people",
            OutputFormat::Csv
        ),
        sheet_output_path(
            &dir.join(native_name(1, ".xlsx")),
            "people",
            OutputFormat::Csv
        )
    );
}

#[test]
fn sheet_output_path_names_one_file_per_sheet() {
    let input = Path::new("/data/report.xlsx");
    assert_eq!(
        sheet_output_path(input, "Sheet1", OutputFormat::Parquet),
        PathBuf::from("/data/report-Sheet1.parquet")
    );
    assert_eq!(
        sheet_output_path(input, "Q1 Sales", OutputFormat::Parquet),
        PathBuf::from("/data/report-Q1 Sales.parquet")
    );
    assert_eq!(
        sheet_output_path(input, "Sheet1", OutputFormat::Csv),
        PathBuf::from("/data/report-Sheet1.csv")
    );
}

#[test]
fn sheet_outputs_share_the_compression_aware_stem() {
    assert_eq!(
        sheet_output_path(
            Path::new("/data/report.csv.gz"),
            "Sheet1",
            OutputFormat::Parquet
        ),
        PathBuf::from("/data/report-Sheet1.parquet")
    );
}

#[test]
fn sheet_names_are_sanitized_for_the_filesystem() {
    let input = Path::new("book.xlsx");
    assert_eq!(
        sheet_output_path(input, "a/b\\c:d*e?f\"g<h>i|j", OutputFormat::Csv),
        PathBuf::from("book-a_b_c_d_e_f_g_h_i_j.csv")
    );
    assert_eq!(
        sheet_output_path(input, "  padded  ", OutputFormat::Csv),
        PathBuf::from("book-padded.csv")
    );
    assert_eq!(
        sheet_output_path(input, "tab\there", OutputFormat::Csv),
        PathBuf::from("book-tab_here.csv")
    );
    assert_eq!(
        sheet_output_path(input, "   ", OutputFormat::Csv),
        PathBuf::from("book-sheet.csv")
    );
}
