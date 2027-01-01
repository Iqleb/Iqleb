#[path = "roundtrip_props/archives.rs"]
mod archives;
#[path = "roundtrip_props/generator_coverage.rs"]
mod generator_coverage;
#[path = "roundtrip_props/generators.rs"]
mod generators;
#[path = "roundtrip_props/harness.rs"]
mod harness;
#[path = "roundtrip_props/lossy_edges_flat.rs"]
mod lossy_edges_flat;
#[path = "roundtrip_props/lossy_edges_xlsx.rs"]
mod lossy_edges_xlsx;
#[path = "roundtrip_props/model.rs"]
mod model;
#[path = "roundtrip_props/regressions.rs"]
mod regressions;
#[path = "roundtrip_props/xlsx_serial.rs"]
mod xlsx_serial;

use chrono::Datelike;
use iqleb_core::{allowed_outputs, convert, ConvertOptions, InputFormat, OutputFormat};
use proptest::prelude::*;
use serde_json::Value;

use generators::{any_dataset, any_flat_grid_dataset, Target};
use harness::{round_trip, write_seed};
use model::{
    epoch_date, expected_json, expected_json_in, expected_row_text, format_timestamp, Cell,
    ColType, Column, Dataset, Leaf,
};
use xlsx_serial::US_PER_DAY;

const NATIVE_TARGETS: &[OutputFormat] = &[
    OutputFormat::Parquet,
    OutputFormat::Arrow,
    OutputFormat::Json,
    OutputFormat::Jsonl,
    OutputFormat::Msgpack,
    OutputFormat::Bson,
    OutputFormat::Cbor,
];

const FLAT_TARGETS: &[OutputFormat] = &[
    OutputFormat::Csv,
    OutputFormat::Tsv,
    OutputFormat::Psv,
    OutputFormat::DelimitedText,
    OutputFormat::Xlsx,
    OutputFormat::Ods,
];

const DELIMITED_TARGETS: &[OutputFormat] = &[
    OutputFormat::Csv,
    OutputFormat::Tsv,
    OutputFormat::Psv,
    OutputFormat::DelimitedText,
];

const NATIVE_CASES: u32 = 48;
const FLAT_CASES: u32 = 32;

fn case_budget(default: u32) -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .filter(|n| *n > 0)
        .unwrap_or(default)
}

fn config(cases: u32) -> ProptestConfig {
    ProptestConfig {
        cases,
        max_shrink_iters: 4096,
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

#[test]
fn every_output_is_covered_by_one_of_the_two_properties() {
    for to in allowed_outputs(InputFormat::Parquet) {
        if *to == OutputFormat::Markdown {
            continue;
        }
        let native = NATIVE_TARGETS.contains(to);
        let flat = FLAT_TARGETS.contains(to);
        assert!(
            native != flat,
            "{to} is in {} of the two property groups — every output of a \
             Parquet seed must be asserted by exactly one of them; add it to \
             NATIVE_TARGETS or FLAT_TARGETS (and to the flat-grid cell model \
             if it is a grid) rather than leaving it uncovered",
            if native { "both" } else { "neither" }
        );
    }
    for to in NATIVE_TARGETS.iter().chain(FLAT_TARGETS) {
        assert!(
            allowed_outputs(InputFormat::Parquet).contains(to),
            "{to} is asserted by a property but is no longer a legal output of \
             a Parquet input"
        );
    }
}

fn undeclared_utf16(bytes: &[u8]) -> Option<&'static str> {
    let head = &bytes[..bytes.len().min(1024)];
    let nuls = head.iter().filter(|byte| **byte == 0).count();
    let at_even = head.iter().step_by(2).filter(|byte| **byte == 0).count();
    let (offset, encoding) = match at_even {
        0 => (1, "UTF-16LE"),
        n if n == nuls => (0, "UTF-16BE"),
        _ => return None,
    };
    let lane: Vec<u8> = head.iter().skip(offset).step_by(2).copied().collect();
    let controls = lane
        .iter()
        .filter(|byte| **byte < 0x20 && !(0x09..=0x0D).contains(*byte))
        .count();
    let pairs = head
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| (p[offset], p[1 - offset]));
    let rows: Vec<_> = head.split_inclusive(|&b| b == 10).collect();
    let width = rows
        .first()
        .map_or(0, |row| row.iter().filter(|&&b| b == 9).count());
    let rectangular = rows.len() >= 2
        && width > 0
        && rows.iter().all(|row| {
            let tabs = row.iter().filter(|&&b| b == 9).count();
            tabs == width || (head.len() == 1024 && row.last() != Some(&10) && tabs < width)
        });
    let crlf = rows
        .iter()
        .all(|row| !row.ends_with(b"\n") || row.ends_with(b"\r\n"));
    let nul_cell = head.iter().enumerate().any(|(i, &b)| {
        b == 0
            && (i == 0 || matches!(head[i - 1], 9 | 10))
            && (i + 1 == head.len() || matches!(head[i + 1], 9 | 10 | 13))
    }) && pairs
        .clone()
        .any(|(hi, lo)| (matches!(hi, 9 | 10) && lo >= 32) || (matches!(lo, 9 | 10) && hi >= 32));
    let bare_cr = head
        .iter()
        .enumerate()
        .any(|(i, &b)| b == 13 && i != 1023 && head.get(i + 1) != Some(&10));
    let tsv = rectangular && !bare_cr && (nul_cell || crlf);
    let indic = lane.iter().filter(|&&b| b < 32).count() * 4 >= lane.len() * 3
        && !head
            .windows(2)
            .enumerate()
            .any(|(i, bytes)| i % 2 != offset && bytes == b"\r\n")
        && !tsv
        && pairs.clone().any(|unit| unit == (0, 10))
        && pairs
            .filter(|&(hi, lo)| (9..=13).contains(&hi) && !matches!(lo, 9 | 10 | 13))
            .count()
            >= 2;
    let looks_like = nuls * 4 >= head.len() || controls * 4 >= lane.len() * 3 || indic;
    (nuls >= 2 && looks_like).then_some(encoding)
}

fn has_nul_text(dataset: &Dataset) -> bool {
    dataset.columns.iter().any(|column| {
        matches!(column.ty, ColType::Scalar(_))
            && column
                .cells
                .iter()
                .any(|cell| matches!(cell, Cell::Str(text) if text.contains('\0')))
    })
}

fn check_round_trip(
    dataset: &Dataset,
    to: OutputFormat,
    cell_of: impl Fn(&Column, usize) -> Value,
) -> Result<(), TestCaseError> {
    let dir = tempfile::tempdir().map_err(|e| TestCaseError::fail(e.to_string()))?;
    let observed = round_trip(dir.path(), dataset, to);
    if DELIMITED_TARGETS.contains(&to) && has_nul_text(dataset) {
        let written =
            std::fs::read(dir.path().join(format!("out.{}", to.extension()))).unwrap_or_default();
        if let Some(encoding) = undeclared_utf16(&written) {
            let refusal = format!("the file is in {encoding} with no byte order mark");
            prop_assert!(
                matches!(&observed, Err(message) if message.contains(&refusal)),
                "{} looks like {} but gave {:?}",
                to,
                encoding,
                observed
            );
            return Ok(());
        }
    }
    let observed = observed.map_err(TestCaseError::fail)?;
    prop_assert_eq!(
        observed.len(),
        dataset.rows(),
        "{} changed the row count",
        to
    );
    for (r, got) in observed.iter().enumerate() {
        let want = expected_row_text(dataset, r, &cell_of);
        prop_assert!(
            got == &want,
            "{} row {}: {}",
            to,
            r,
            first_difference(&want, got)
        );
    }
    Ok(())
}

use harness::first_difference;

fn flat_grid_cell(column: &Column, row: usize, to: OutputFormat) -> Value {
    let cell = &column.cells[row];
    if matches!(column.ty, ColType::Struct(_) | ColType::List(_)) {
        return match expected_json_in(&column.ty, cell) {
            Value::Null => Value::Null,
            nested => Value::String(nested.to_string()),
        };
    }
    match cell {
        Cell::Str(s) if s.is_empty() => Value::Null,
        Cell::Timestamp(us) if to == OutputFormat::Xlsx => {
            expected_json(&Cell::Timestamp(xlsx_serial::quantize(*us, &column.cells)))
        }
        other => expected_json(other),
    }
}

fn first_cell_outside_excels_calendar(dataset: &Dataset) -> Option<(String, String)> {
    (0..dataset.rows()).find_map(|row| {
        dataset.columns.iter().find_map(|column| {
            let (date, value) = match (&column.ty, &column.cells[row]) {
                (ColType::Scalar(_), Cell::Date(days)) => {
                    (epoch_date(*days), epoch_date(*days).to_string())
                }
                (ColType::Scalar(_), Cell::Timestamp(us)) => (
                    epoch_date(us.div_euclid(US_PER_DAY) as i32),
                    format_timestamp(*us),
                ),
                _ => return None,
            };
            (!(1900..=9999).contains(&date.year())).then(|| (column.name.clone(), value))
        })
    })
}

fn first_character_xml_cannot_hold(dataset: &Dataset) -> Option<char> {
    let unrepresentable = |c: &char| {
        (*c < ' ' && !matches!(c, '\t' | '\n' | '\r')) || matches!(c, '\u{FFFE}' | '\u{FFFF}')
    };
    let names = dataset
        .columns
        .iter()
        .flat_map(|column| column.name.chars());
    let texts = (0..dataset.rows()).flat_map(|row| {
        dataset
            .columns
            .iter()
            .flat_map(move |column| match (&column.ty, &column.cells[row]) {
                (ColType::Scalar(_), Cell::Str(text)) => text.chars().collect::<Vec<_>>(),
                _ => Vec::new(),
            })
    });
    names.chain(texts).find(unrepresentable)
}

fn check_ods_refusal(dataset: &Dataset, character: char) -> Result<(), TestCaseError> {
    let dir = tempfile::tempdir().map_err(|e| TestCaseError::fail(e.to_string()))?;
    let seed = write_seed(dir.path(), dataset);
    let options = ConvertOptions {
        to: OutputFormat::Ods,
        ..Default::default()
    };
    let error = convert(&seed, &dir.path().join("out.ods"), &options, |_| {})
        .err()
        .ok_or_else(|| TestCaseError::fail(format!("ods accepted U+{:04X}", character as u32)))?;
    prop_assert_eq!(error.kind(), "write-failed", "{}", error);
    prop_assert!(
        error
            .to_string()
            .contains(&format!("U+{:04X}", character as u32)),
        "{}",
        error
    );
    Ok(())
}

fn check_excel_calendar_refusal(
    dataset: &Dataset,
    column: &str,
    value: &str,
) -> Result<(), TestCaseError> {
    let dir = tempfile::tempdir().map_err(|e| TestCaseError::fail(e.to_string()))?;
    let seed = write_seed(dir.path(), dataset);
    let options = ConvertOptions {
        to: OutputFormat::Xlsx,
        ..Default::default()
    };
    let error = convert(&seed, &dir.path().join("out.xlsx"), &options, |_| {})
        .err()
        .ok_or_else(|| TestCaseError::fail(format!("xlsx accepted {value} in {column:?}")))?;
    prop_assert_eq!(error.kind(), "excel-date-out-of-range", "{}", error);
    prop_assert_eq!(
        error.fields(),
        vec![
            ("path", seed.display().to_string()),
            ("column", column.to_string()),
            ("value", value.to_string()),
        ]
    );
    Ok(())
}

proptest! {
    #![proptest_config(config(case_budget(NATIVE_CASES)))]

    #[test]
    fn nesting_capable_formats_round_trip_every_value(dataset in any_dataset(Target::Typed)) {
        for to in NATIVE_TARGETS {
            check_round_trip(&dataset, *to, |c, r| match (&c.ty, &c.cells[r]) {
                (ColType::Scalar(Leaf::Timestamp), Cell::Timestamp(us))
                    if *to == OutputFormat::Bson =>
                {
                    expected_json(&Cell::Timestamp(us.div_euclid(1_000) * 1_000))
                }
                _ => expected_json_in(&c.ty, &c.cells[r]),
            })?;
        }
    }
}

proptest! {
    #![proptest_config(config(case_budget(FLAT_CASES)))]

    #[test]
    fn flat_grids_flatten_nesting_to_one_json_text_cell(dataset in any_flat_grid_dataset()) {
        let outside_excel = first_cell_outside_excels_calendar(&dataset);
        let unrepresentable = first_character_xml_cannot_hold(&dataset);
        for to in FLAT_TARGETS {
            let to = *to;
            match (&outside_excel, unrepresentable) {
                (Some((column, value)), _) if to == OutputFormat::Xlsx => {
                    check_excel_calendar_refusal(&dataset, column, value)?
                }
                (_, Some(character)) if to == OutputFormat::Ods => {
                    check_ods_refusal(&dataset, character)?
                }
                _ => check_round_trip(&dataset, to, |c, r| flat_grid_cell(c, r, to))?,
            }
        }
    }
}
