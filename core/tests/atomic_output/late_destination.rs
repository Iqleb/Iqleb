use super::support::*;
use crate::common;
use common::write_file;
use iqleb_core::teardown::TempOutput;
use iqleb_core::{
    convert_on_existing, ConversionCancellation, ConvertOptions, OnExisting, OutputFormat,
};
use std::path::Path;

fn png_input(dir: &Path) -> std::path::PathBuf {
    let pixels = (0..16).flat_map(|n| [n as u8 * 16, 0, 0, 255]).collect();
    let image = iqleb_image::DecodedImage::from_rgba8(4, 4, pixels).unwrap();
    let path = dir.join("photo.png");
    iqleb_image::encode_to_path(&path, &image, iqleb_image::ImageOptions::default()).unwrap();
    path
}

fn convert_while_destination_appears(
    input: &Path,
    output: &Path,
    to: OutputFormat,
    on_existing: OnExisting,
) -> Result<(), iqleb_core::IqlebError> {
    let options = ConvertOptions {
        to,
        ..Default::default()
    };
    let mut published = false;
    convert_on_existing(
        input,
        output,
        &options,
        on_existing,
        &ConversionCancellation::new(),
        |_| {
            if !published {
                published = true;
                std::fs::write(output, LATE_WRITER).unwrap();
            }
        },
    )
    .map(|_| ())
}

#[test]
fn preserving_and_refusing_commits_keep_a_destination_published_after_reservation() {
    for on_existing in [OnExisting::Preserve, OnExisting::Refuse] {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("out.csv");
        let temp = TempOutput::reserve(&output).unwrap();
        std::fs::write(temp.path(), "staged result").unwrap();
        std::fs::write(&output, LATE_WRITER).unwrap();

        let error = temp
            .commit_with(&output, on_existing)
            .expect_err("an occupied destination must not be replaced");

        assert!(error.is_destination_occupied());
        assert_eq!(std::fs::read_to_string(&output).unwrap(), LATE_WRITER);
        assert_eq!(entries(dir.path()), ["out.csv"]);
    }
}

#[test]
fn preserving_commit_publishes_when_the_destination_is_free() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.csv");
    let temp = TempOutput::reserve(&output).unwrap();
    std::fs::write(temp.path(), "staged result").unwrap();

    temp.commit_with(&output, OnExisting::Preserve).unwrap();

    assert_eq!(std::fs::read_to_string(&output).unwrap(), "staged result");
    assert_eq!(entries(dir.path()), ["out.csv"]);
}

#[test]
fn replacing_commit_overwrites_a_destination_published_after_reservation() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.csv");
    let temp = TempOutput::reserve(&output).unwrap();
    std::fs::write(temp.path(), "staged result").unwrap();
    std::fs::write(&output, LATE_WRITER).unwrap();

    temp.commit_with(&output, OnExisting::Replace).unwrap();

    assert_eq!(std::fs::read_to_string(&output).unwrap(), "staged result");
    assert_eq!(entries(dir.path()), ["out.csv"]);
}

#[test]
fn preserving_conversion_keeps_a_destination_published_mid_conversion_on_every_route() {
    let routes: [(&str, &str, OutputFormat); 4] = [
        (
            "data.tsv",
            "a	b
1	x
",
            OutputFormat::Csv,
        ),
        (
            "notes.md",
            "# Title

Body
",
            OutputFormat::Docx,
        ),
        (
            "notes.md",
            "# Title

Body
",
            OutputFormat::PlainText,
        ),
        ("photo.png", "", OutputFormat::Jpeg),
    ];
    for ((name, content, to), on_existing) in routes
        .into_iter()
        .flat_map(|route| [(route, OnExisting::Preserve), (route, OnExisting::Refuse)])
    {
        let dir = tempfile::tempdir().unwrap();
        let input = if name == "photo.png" {
            png_input(dir.path())
        } else {
            write_file(dir.path(), name, content)
        };
        let output = dir.path().join(format!("result.{}", to.extension()));

        let error = convert_while_destination_appears(&input, &output, to, on_existing)
            .expect_err("the late destination must not be replaced");

        assert!(error.is_destination_occupied(), "{to}: {error}");
        assert_eq!(
            std::fs::read_to_string(&output).unwrap(),
            LATE_WRITER,
            "{to}"
        );
        assert_eq!(
            entries(dir.path()),
            [name, &format!("result.{}", to.extension())],
            "{to}"
        );
    }
}

#[test]
fn replacing_conversion_overwrites_a_destination_published_mid_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_file(
        dir.path(),
        "data.tsv",
        "a	b
1	x
",
    );
    let output = dir.path().join("data.csv");

    convert_while_destination_appears(&input, &output, OutputFormat::Csv, OnExisting::Replace)
        .unwrap();

    assert_eq!(
        std::fs::read_to_string(&output).unwrap(),
        "a,b
1,x
"
    );
}
