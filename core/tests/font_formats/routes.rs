use crate::common::options::options_for as options;
use std::path::{Path, PathBuf};

use iqleb_core::font::FontFormat;
use iqleb_core::OutputFormat;
use iqleb_core::{convert, ConvertOptions, IqlebError};

use super::support::{fixture, fixture_path, read, tables, write};

fn convert_to(
    input: &Path,
    dir: &Path,
    to: OutputFormat,
) -> Result<(PathBuf, iqleb_core::ConvertReport), IqlebError> {
    let output = dir.join(format!("out.{}", to.extension()));
    let report = convert(input, &output, &options(to), |_| {})?;
    Ok((output, report))
}

#[test]
fn ttf_to_woff2_and_back_through_files_keeps_every_table() {
    let dir = tempfile::tempdir().unwrap();
    let (woff2, report) =
        convert_to(&fixture_path("latin.ttf"), dir.path(), OutputFormat::Woff2).unwrap();
    assert!(report.notes.is_empty());
    assert_eq!(report.input_bytes, fixture("latin.ttf").len() as u64);
    assert_eq!(
        report.output_bytes,
        std::fs::metadata(&woff2).unwrap().len()
    );
    let back_dir = tempfile::tempdir().unwrap();
    let (ttf, _) = convert_to(&woff2, back_dir.path(), OutputFormat::Ttf).unwrap();
    assert_eq!(std::fs::read(ttf).unwrap(), fixture("latin.ttf"));
}

#[test]
fn every_route_of_the_matrix_converts_a_font_it_accepts() {
    let dir = tempfile::tempdir().unwrap();
    let woff = dir.path().join("in.woff");
    std::fs::write(
        &woff,
        write(&read(&fixture("arabic.ttf")), FontFormat::Woff),
    )
    .unwrap();
    let woff2 = dir.path().join("in.woff2");
    std::fs::write(
        &woff2,
        write(&read(&fixture("arabic.ttf")), FontFormat::Woff2),
    )
    .unwrap();
    let expected = tables(&read(&fixture("arabic.ttf")));
    for (input, to) in [
        (fixture_path("arabic.ttf"), OutputFormat::Woff),
        (fixture_path("arabic.ttf"), OutputFormat::Woff2),
        (woff.clone(), OutputFormat::Ttf),
        (woff.clone(), OutputFormat::Woff2),
        (woff2.clone(), OutputFormat::Ttf),
        (woff2.clone(), OutputFormat::Woff),
    ] {
        let out = tempfile::tempdir().unwrap();
        let (output, _) = convert_to(&input, out.path(), to).unwrap();
        assert_eq!(
            tables(&read(&std::fs::read(output).unwrap())),
            expected,
            "{input:?} to {to}"
        );
    }
}

#[test]
fn dropping_wrapper_blocks_is_noted_and_fail_on_loss_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let (ttf, report) = convert_to(
        &fixture_path("metadata.woff2"),
        dir.path(),
        OutputFormat::Ttf,
    )
    .unwrap();
    assert_eq!(report.notes.len(), 2);
    assert!(report.notes[0].contains("extended metadata"));
    assert!(report.notes[1].contains("private data"));
    assert_eq!(report.note_details.len(), 2);
    assert!(ttf.exists());
    let strict = ConvertOptions {
        fail_on_loss: true,
        ..options(OutputFormat::Ttf)
    };
    let refused = dir.path().join("strict.ttf");
    let error = convert(&fixture_path("metadata.woff"), &refused, &strict, |_| {}).unwrap_err();
    assert!(matches!(error, IqlebError::FidelityLoss { .. }), "{error}");
    assert!(!refused.exists());
}

#[test]
fn a_cff_font_cannot_become_a_ttf_and_nothing_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let woff = dir.path().join("cff.woff");
    std::fs::write(&woff, write(&read(&fixture("cff.otf")), FontFormat::Woff)).unwrap();
    let output = dir.path().join("cff.ttf");
    let error = convert(&woff, &output, &options(OutputFormat::Ttf), |_| {}).unwrap_err();
    match error {
        IqlebError::FontRefused { refusal, message } => {
            assert_eq!(refusal, "font-outline-mismatch");
            assert!(message.contains("CFF"));
        }
        other => panic!("{other}"),
    }
    assert!(!output.exists());
    let (otf, _) = convert_to(&woff, dir.path(), OutputFormat::Otf).unwrap();
    assert_eq!(std::fs::read(otf).unwrap(), fixture("cff.otf"));
}

#[test]
fn a_same_format_route_is_not_registered() {
    let dir = tempfile::tempdir().unwrap();
    for (name, to) in [
        ("latin.ttf", OutputFormat::Ttf),
        ("latin.ttf", OutputFormat::Otf),
        ("cff.otf", OutputFormat::Ttf),
        ("metadata.woff", OutputFormat::Woff),
        ("metadata.woff2", OutputFormat::Woff2),
        ("latin.ttf", OutputFormat::Png),
        ("latin.ttf", OutputFormat::Csv),
    ] {
        let error = convert_to(&fixture_path(name), dir.path(), to).unwrap_err();
        assert!(
            matches!(error, IqlebError::UnsupportedConversion { .. }),
            "{name} to {to}: {error}"
        );
    }
}

#[test]
fn a_damaged_font_is_a_read_failure_that_names_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("broken.woff2");
    std::fs::write(&input, &fixture("metadata.woff2")[..40]).unwrap();
    let error = convert_to(&input, dir.path(), OutputFormat::Ttf).unwrap_err();
    assert!(matches!(error, IqlebError::ReadFailed { .. }), "{error}");
    assert!(error.to_string().contains("broken.woff2"));
    assert!(!dir.path().join("out.ttf").exists());
}

#[test]
fn a_collection_is_refused_with_its_own_error_kind() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("set.ttf");
    let mut bytes = fixture("latin.ttf");
    bytes[..4].copy_from_slice(b"ttcf");
    std::fs::write(&input, bytes).unwrap();
    let error = convert_to(&input, dir.path(), OutputFormat::Woff2).unwrap_err();
    assert!(
        matches!(
            error,
            IqlebError::FontRefused {
                refusal: "font-collection",
                ..
            }
        ),
        "{error}"
    );
}

#[test]
fn an_existing_output_is_kept_when_the_conversion_fails() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("out.ttf");
    std::fs::write(&output, b"keep me").unwrap();
    let error = convert(
        &fixture_path("cff.otf"),
        &output,
        &options(OutputFormat::Ttf),
        |_| {},
    )
    .unwrap_err();
    assert!(
        matches!(error, IqlebError::UnsupportedConversion { .. }),
        "{error}"
    );
    assert_eq!(std::fs::read(&output).unwrap(), b"keep me");
}

#[test]
fn the_output_may_not_be_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.woff");
    std::fs::write(&input, fixture("metadata.woff")).unwrap();
    let error = convert(&input, &input, &options(OutputFormat::Woff2), |_| {}).unwrap_err();
    assert!(error.to_string().len() > 10);
    assert_eq!(std::fs::read(&input).unwrap(), fixture("metadata.woff"));
}

#[test]
fn the_default_target_of_a_font_is_a_web_wrapper_or_an_sfnt() {
    use iqleb_core::{default_output_format, InputFormat};
    assert_eq!(default_output_format(InputFormat::Ttf), OutputFormat::Woff2);
    assert_eq!(default_output_format(InputFormat::Otf), OutputFormat::Woff2);
    assert_eq!(default_output_format(InputFormat::Woff), OutputFormat::Ttf);
    assert_eq!(default_output_format(InputFormat::Woff2), OutputFormat::Ttf);
}
