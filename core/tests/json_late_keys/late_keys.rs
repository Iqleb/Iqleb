use super::support::*;
use iqleb_core::{convert, ConvertOptions, CsvOptions, OutputFormat};
use std::io::Write;

fn all_string_row(index: usize) -> String {
    if index == SAMPLE_ROWS {
        format!(r#"{{"a":"{index}","b":"{LATE_VALUE}"}}"#)
    } else {
        format!(r#"{{"a":"{index}"}}"#)
    }
}

#[test]
fn jsonl_all_strings_mode_does_not_hide_a_key_first_seen_in_row_10_001() {
    let dir = tempfile::tempdir().unwrap();
    let input = write_fixture(
        dir.path(),
        "all-strings-late-key.jsonl",
        JsonFixtureKind::Lines,
        all_string_row,
    );
    let options = ConvertOptions {
        to: OutputFormat::Json,
        csv: CsvOptions {
            all_strings: true,
            ..Default::default()
        },
        ..Default::default()
    };
    assert_late_key_survives(
        &input,
        JsonFixtureKind::Lines,
        &["b"],
        &options,
        &dir.path().join("output.json"),
    );
}

fn row_with_late_key_at(index: usize, late_index: usize) -> String {
    if index == late_index {
        format!(r#"{{"a":{index},"b":"{LATE_VALUE}"}}"#)
    } else {
        format!(r#"{{"a":{index}}}"#)
    }
}

#[test]
fn a_key_first_seen_on_either_side_of_the_sample_window_survives() {
    let dir = tempfile::tempdir().unwrap();
    for late_record in [9_999usize, 10_000, 10_001] {
        for (kind, extension, to) in [
            (JsonFixtureKind::Lines, "jsonl", OutputFormat::Json),
            (JsonFixtureKind::BareArray, "json", OutputFormat::Jsonl),
            (
                JsonFixtureKind::WrappedArray,
                "wrapped.json",
                OutputFormat::Jsonl,
            ),
        ] {
            let name = format!("late-{late_record}.{extension}");
            let input = dir.path().join(&name);
            std::fs::write(
                &input,
                fixture_text(kind, |index| row_with_late_key_at(index, late_record - 1)),
            )
            .expect("write boundary fixture");
            let output = dir.path().join(format!("out-{name}.out"));
            assert_late_key_at_record_survives(
                &input,
                kind,
                &["b"],
                &output_options(to),
                &output,
                late_record,
            );
        }
    }
}

#[test]
fn a_late_key_survives_a_compressed_input() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("late-key.jsonl.gz");
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder
        .write_all(fixture_text(JsonFixtureKind::Lines, top_level_row).as_bytes())
        .expect("gzip the fixture");
    std::fs::write(&input, encoder.finish().expect("finish gzip")).expect("write gzip fixture");

    let plain = write_fixture(
        dir.path(),
        "late-key-plain.jsonl",
        JsonFixtureKind::Lines,
        top_level_row,
    );
    let source_rows = selected_source_rows(&plain, JsonFixtureKind::Lines);

    let output = dir.path().join("out.json");
    let report = convert(&input, &output, &output_options(OutputFormat::Json), |_| {})
        .expect("gzip input discovers the same complete schema");
    assert_eq!(report.rows, TOTAL_ROWS as u64);
    assert_values_match_source(
        &source_rows,
        &output_rows(&output, OutputFormat::Json),
        "gzip conversion",
    );
}
