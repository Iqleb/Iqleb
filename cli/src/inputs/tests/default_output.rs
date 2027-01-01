use super::*;
use OutputCompression::Gzip;
use OutputFormat::{Csv, Jpeg, Jsonl, Parquet, Png};

fn planned(
    (input, to): (&str, OutputFormat),
    output_dir: Option<&str>,
    compression: Option<OutputCompression>,
    batch: bool,
) -> Result<PathBuf, String> {
    default_output_for(
        Path::new(input),
        to,
        output_dir.map(Path::new),
        compression,
        batch,
    )
    .map_err(|error| error.to_string())
}

#[test]
fn default_output_for_builds_the_folder_stem_and_suffix() {
    for (input, output_dir, compression, expected) in [
        (
            ("a.csv", Parquet),
            Some("/tmp/out"),
            None,
            "/tmp/out/a.parquet",
        ),
        (
            ("dir/report.csv.gz", Parquet),
            None,
            None,
            "dir/report.parquet",
        ),
        (
            ("dir/report.csv.gz", Jsonl),
            None,
            Some(Gzip),
            "dir/report.jsonl.gz",
        ),
        (("sf/snap.jpeg", Jpeg), Some("out"), None, "out/snap.jpg"),
    ] {
        assert_eq!(
            planned(input, output_dir, compression, false),
            Ok(PathBuf::from(expected)),
            "{input:?}"
        );
    }
}

#[test]
fn default_output_for_same_format_hint_names_the_way_out() {
    for (input, output_dir, compression, hint) in [
        (
            ("dir/a.parquet", Parquet),
            Some("dir"),
            None,
            "--output-dir, or convert it with -o a-recompressed.parquet",
        ),
        (
            ("a.parquet", Parquet),
            None,
            None,
            "-o a-recompressed.parquet",
        ),
        (
            ("report.csv.gz", Csv),
            None,
            Some(Gzip),
            "-o report-recompressed.csv.gz",
        ),
    ] {
        let error = planned(input, output_dir, compression, false).unwrap_err();
        assert!(error.contains(hint), "{input:?}: {error}");
        assert_eq!(
            error.contains("--output-dir"),
            output_dir.is_some(),
            "{input:?}: {error}"
        );
    }
}

#[test]
fn default_output_for_batch_hint_suggests_output_dir_instead_of_dash_o() {
    const ABSENT: &str =
        "Choose another format with --to, or give --output-dir to write it into another folder.";
    for (input, output_dir, hint) in [
        (
            ("dir/a.parquet", Parquet),
            Some("dir"),
            "Pick a different --output-dir.",
        ),
        (("dir/a.parquet", Parquet), None, ABSENT),
        (("a.png", Png), None, ABSENT),
    ] {
        let error = planned(input, output_dir, None, true).unwrap_err();
        assert!(error.ends_with(hint), "{input:?}: {error}");
        assert!(!error.contains("-o "), "{input:?}: {error}");
    }
}

#[test]
fn default_output_for_keeps_sibling_location_without_output_dir() {
    assert_eq!(
        planned(("dir/a.csv", Parquet), None, None, false),
        Ok(default_output_path(Path::new("dir/a.csv"), Parquet))
    );
}

#[test]
fn default_output_for_rejects_same_format_aliases_and_letter_case() {
    for (input, to) in [
        ("sf/photo.jpg", Jpeg),
        ("sf/snap.jpeg", Jpeg),
        ("sf/snap.jfif", Jpeg),
        ("sf/scan.tif", OutputFormat::Tiff),
        ("sf/scan.tiff", OutputFormat::Tiff),
        ("UPPER.PNG", Png),
        ("Mixed.JpEg", Jpeg),
    ] {
        for batch in [false, true] {
            let error = planned((input, to), None, None, batch).expect_err(input);
            assert!(error.contains("needs an explicit destination"), "{input}");
        }
    }
}

#[test]
fn default_output_for_allows_changing_compression_of_the_same_format() {
    planned(("report.csv.gz", Csv), None, None, false).expect("decompress");
    planned(("report.csv", Csv), None, Some(Gzip), false).expect("compress");
}

#[cfg(unix)]
#[test]
fn parent_segments_in_the_mirrored_path_are_refused_before_anything_is_created() {
    let dir = tempfile::tempdir().expect("tempdir");
    let out = dir.path().join("out");
    std::fs::create_dir(&out).expect("mkdir");
    let output = out.join("a/../../escape/f.parquet");
    assert!(contained_output_dir(&output, &out).is_err());
    assert!(!out.join("a").exists());
    assert!(!dir.path().join("escape").exists());
}
