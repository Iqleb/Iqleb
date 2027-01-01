use crate::common::csv_text::csv_text;
use crate::common::error_fields::tag as detail_tag;
use crate::xls_sst_surrogate::{converted, record};
use crate::xls_stream_names::compound;

use iqleb_core::OutputFormat;

pub(crate) const BIFF5: u16 = 0x0500;
pub(crate) const BIFF8: u16 = 0x0600;
pub(crate) const TEXT_RESULT: [u8; 8] = [0, 0, 0, 0, 0, 0, 0xFF, 0xFF];

pub(crate) fn bof(version: u16, substream: u16) -> Vec<u8> {
    let mut data = version.to_le_bytes().to_vec();
    data.extend(substream.to_le_bytes());
    data.extend([0; 4]);
    record(0x0809, &data)
}

pub(crate) fn label(version: u16, row: u16, text: &str) -> Vec<u8> {
    let mut data = row.to_le_bytes().to_vec();
    data.extend([0, 0, 0, 0]);
    data.extend((text.len() as u16).to_le_bytes());
    if version == BIFF8 {
        data.push(0);
    }
    data.extend(text.as_bytes());
    record(0x0204, &data)
}

pub(crate) fn boundsheet(version: u16, offset: usize) -> Vec<u8> {
    let mut data = (offset as u32).to_le_bytes().to_vec();
    data.extend([0, 0, 1]);
    if version == BIFF8 {
        data.push(0);
    }
    data.push(b'S');
    record(0x0085, &data)
}

pub(crate) fn formula(kind: u16, row: u16, result: [u8; 8], length: usize) -> Vec<u8> {
    let mut data = row.to_le_bytes().to_vec();
    data.extend([0, 0, 0, 0]);
    data.extend(result);
    data.resize(length, 0);
    record(kind, &data)
}

pub(crate) fn number(cached: f64) -> [u8; 8] {
    cached.to_le_bytes()
}

pub(crate) fn string_record(version: u16, text: &str) -> Vec<u8> {
    let mut data = (text.len() as u16).to_le_bytes().to_vec();
    if version == BIFF8 {
        data.push(0);
    }
    data.extend(text.as_bytes());
    record(0x0207, &data)
}

pub(crate) fn workbook(version: u16, globals: &[u8], cells: &[Vec<u8>]) -> Vec<u8> {
    let head = bof(version, 5).len() + globals.len() + boundsheet(version, 0).len() + 4;
    let mut stream = bof(version, 5);
    stream.extend(globals);
    stream.extend(boundsheet(version, head));
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(version, 0x10));
    stream.extend(label(version, 0, "v"));
    for cell in cells {
        stream.extend(cell);
    }
    stream.extend(record(0x000A, &[]));
    stream
}

pub(crate) fn csv_of(version: u16, globals: &[u8], cells: &[Vec<u8>]) -> Result<String, String> {
    csv_of_book(version, &workbook(version, globals, cells))
}

pub(crate) fn csv_of_book(version: u16, stream: &[u8]) -> Result<String, String> {
    let name = if version == BIFF5 { "Book" } else { "Workbook" };
    converted(&compound(&[(name, stream)], 512), OutputFormat::Csv)
}

#[test]
fn a_formula_record_shorter_than_its_token_count_keeps_its_cached_number() {
    for version in [BIFF5, BIFF8] {
        for kind in [0x0006, 0x0206, 0x0406] {
            for length in 16..=21 {
                let cells = [
                    formula(kind, 1, number(2.5), length),
                    formula(kind, 2, number(-7.25), 22),
                ];
                assert_eq!(
                    csv_of(version, &[], &cells).as_deref(),
                    Ok("v\n2.5\n-7.25\n"),
                    "{kind:#06x} of {length} bytes in {version:#x}"
                );
            }
        }
    }
}

#[test]
fn a_short_formula_record_keeps_its_cached_boolean_error_and_empty_text() {
    let results: [[u8; 8]; 5] = [
        [1, 0, 1, 0, 0, 0, 0xFF, 0xFF],
        [1, 0, 0, 0, 0, 0, 0xFF, 0xFF],
        [2, 0, 7, 0, 0, 0, 0xFF, 0xFF],
        [2, 0, 0x2A, 0, 0, 0, 0xFF, 0xFF],
        [3, 0, 0, 0, 0, 0, 0xFF, 0xFF],
    ];
    for version in [BIFF5, BIFF8] {
        for length in [16, 20, 21] {
            for result in results {
                let cells = |length| {
                    [
                        formula(0x0006, 1, result, length),
                        formula(0x0006, 2, number(3.0), 22),
                    ]
                };
                let whole = csv_of(version, &[], &cells(22)).unwrap();
                assert!(whole.ends_with("\n3\n"), "{whole}");
                assert_eq!(
                    csv_of(version, &[], &cells(length)).as_deref(),
                    Ok(whole.as_str()),
                    "{result:?} of {length} bytes in {version:#x}"
                );
            }
        }
    }
}

#[test]
fn a_short_formula_record_keeps_the_text_of_the_string_record_after_it() {
    for version in [BIFF5, BIFF8] {
        for length in [16, 20, 21] {
            for between in [None, Some(0x0221), Some(0x04BC)] {
                let mut cells = vec![formula(0x0006, 1, TEXT_RESULT, length)];
                cells.extend(between.map(|kind| record(kind, &[0; 12])));
                cells.push(string_record(version, "hello"));
                cells.push(formula(0x0006, 2, number(4.0), 22));
                assert_eq!(
                    csv_of(version, &[], &cells).as_deref(),
                    Ok("v\nhello\n4\n"),
                    "{between:?} after {length} bytes in {version:#x}"
                );
            }
        }
    }
}

fn name_record(version: u16, length: usize, characters: u8, declared: u16) -> Vec<u8> {
    let mut data = vec![0, 0, 0, characters];
    data.extend(declared.to_le_bytes());
    if version == BIFF8 && length > 14 {
        data.resize(14, 0);
        data.push(0);
    }
    data.resize(length, b'n');
    record(0x0018, &data)
}

#[test]
fn a_name_record_that_calamine_cannot_parse_keeps_the_cached_values() {
    let shapes: [(&str, usize, u8, u16); 6] = [
        ("cch past the record", 15, 9, 0),
        ("cce past the record", 16, 1, 0xFFFF),
        ("cce at the record", 16, 1, 16),
        ("a one byte formula", 16, 1, 1),
        ("an error reference token with no operand", 16, 1, 2),
        ("no name text", 14, 0, 0),
    ];
    for version in [BIFF5, BIFF8] {
        for (shape, length, characters, declared) in shapes {
            let mut body = name_record(version, length, characters, declared);
            if shape.starts_with("an error reference") {
                let at = body.len() - usize::from(declared);
                body[at] = 0x3C;
            }
            let cells = [formula(0x0006, 1, number(2.5), 22)];
            assert_eq!(
                csv_of(version, &body, &cells).as_deref(),
                Ok("v\n2.5\n"),
                "{shape} in {version:#x}"
            );
        }
    }
}

pub(crate) fn failure(version: u16, globals: &[u8], cells: &[Vec<u8>]) -> String {
    csv_of(version, globals, cells).unwrap_err()
}

pub(crate) fn assert_named_refusal(message: &str, record: &str, id: &str, length: usize) {
    assert!(message.contains("invalid-data"), "{message}");
    assert!(
        message.contains(&format!("the {record} record with id {id} at offset")),
        "{message}"
    );
    assert!(
        message.contains(&format!("is {length} bytes long")),
        "{message}"
    );
    assert!(!message.contains("damaged"), "{message}");
    assert!(!message.contains("could not decode"), "{message}");
}

#[test]
fn a_formula_record_too_short_to_hold_a_cell_is_refused_by_its_id_length_and_offset() {
    for version in [BIFF5, BIFF8] {
        for kind in [0x0006, 0x0206, 0x0406] {
            for length in [0, 4, 14, 15] {
                let message = failure(version, &[], &[formula(kind, 1, number(2.5), length)]);
                assert_named_refusal(&message, "FORMULA", &format!("{kind:#06x}"), length);
            }
        }
    }
}

#[test]
fn a_name_record_with_a_cut_3d_reference_formula_is_refused_by_name() {
    for (version, fixed, sizes) in [(BIFF5, 14, [18, 21]), (BIFF8, 15, [7, 11])] {
        for (ptg, whole) in [0x3A, 0x3B].into_iter().zip(sizes) {
            let mut data = name_record(version, fixed + whole - 1, 0, (whole - 1) as u16);
            let at = data.len() - (whole - 1);
            data[at] = ptg;
            let message = failure(version, &data, &[]);
            assert_named_refusal(&message, "NAME", "0x0018", fixed + whole - 1);
            assert!(message.contains("3-D reference"), "{message}");
        }
    }
}

#[test]
fn a_text_result_with_no_string_record_after_it_is_refused_by_name() {
    for version in [BIFF5, BIFF8] {
        let cells = [
            formula(0x0006, 1, TEXT_RESULT, 20),
            label(version, 2, "next"),
        ];
        let message = failure(version, &[], &cells);
        assert_named_refusal(&message, "FORMULA", "0x0006", 20);
        assert!(message.contains("STRING"), "{message}");
    }
}

#[test]
fn a_name_record_too_short_to_hold_its_fixed_fields_is_refused_by_its_id_length_and_offset() {
    for version in [BIFF5, BIFF8] {
        for length in [0, 3, 4, 5, 6, 13] {
            let message = failure(version, &record(0x0018, &vec![0; length]), &[]);
            assert_named_refusal(&message, "NAME", "0x0018", length);
        }
    }
}

#[test]
fn a_short_name_or_formula_record_outside_the_workbook_globals_and_sheets_is_ignored() {
    for version in [BIFF5, BIFF8] {
        let cells = [
            formula(0x0006, 1, number(2.5), 22),
            record(0x000A, &[]),
            record(0x0018, &[0; 3]),
            formula(0x0006, 2, number(1.0), 3),
        ];
        assert_eq!(csv_of(version, &[], &cells).as_deref(), Ok("v\n2.5\n"));
    }
}

#[test]
fn a_file_named_like_another_sentence_and_a_valid_workbook_with_odd_tails_convert_as_before() {
    for version in [BIFF5, BIFF8] {
        let legal_name = name_record(version, 20, 1, 4);
        let cells = vec![
            formula(0x0006, 1, number(2.5), 22),
            label(version, 2, "tail"),
        ];
        let dir = tempfile::tempdir().unwrap();
        let book = dir
            .path()
            .join("the Excel reader could not decode this file; it is probably damaged.xls");
        let mut stream = workbook(version, &legal_name, &cells);
        stream.extend([0xAB; 100]);
        let sheet = if version == BIFF5 { "Book" } else { "Workbook" };
        std::fs::write(&book, compound(&[(sheet, &stream)], 512)).unwrap();
        assert_eq!(csv_text(&book).unwrap(), "v\n2.5\ntail\n");
    }
}

fn two_sheets(
    offsets: impl Fn(usize, usize) -> [usize; 2],
    hidden: Option<Vec<u8>>,
    length: usize,
) -> Vec<u8> {
    let first = {
        let mut sheet = bof(BIFF8, 0x10);
        if let Some(embedded) = hidden {
            let mut data = vec![0; 4];
            data.extend([0; 2]);
            data.extend((embedded.len() as u16).to_le_bytes());
            data.push(0);
            data.extend(&embedded);
            sheet.extend(record(0x0204, &data));
        } else {
            sheet.extend(label(BIFF8, 0, "v"));
            sheet.extend(formula(0x0006, 1, number(2.5), length));
        }
        sheet.extend(record(0x000A, &[]));
        sheet
    };
    let head = bof(BIFF8, 5).len() + 2 * boundsheet(BIFF8, 0).len() + 4;
    let inside = head + 4 + 16 + 4 + 9;
    let mut stream = bof(BIFF8, 5);
    for offset in offsets(head, inside) {
        stream.extend(boundsheet(BIFF8, offset));
    }
    stream.extend(record(0x000A, &[]));
    stream.extend(first);
    stream
}

#[test]
fn boundsheet_offsets_that_overlap_are_refused() {
    let stream = two_sheets(
        |head, inside| [head, inside],
        Some(formula(0x0006, 0, number(99.0), 20)),
        20,
    );
    let message = csv_of_book(BIFF8, &stream).unwrap_err();
    assert!(message.contains("expected XLS"), "{message}");
    assert!(message.contains("probably damaged"), "{message}");
}

#[test]
fn boundsheet_offsets_that_are_identical_convert_as_one_sheet() {
    let stream = two_sheets(|head, _| [head, head], None, 22);
    assert_eq!(csv_of_book(BIFF8, &stream).as_deref(), Ok("v\n2.5\n"));
}

#[test]
fn a_refusal_written_by_iqleb_carries_the_workbook_damaged_tag() {
    for stream in [
        workbook(BIFF8, &[], &[formula(0x0006, 1, number(2.5), 15)]),
        workbook(BIFF8, &name_record(BIFF8, 13, 0, 0), &[]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let book = dir.path().join("book.xls");
        std::fs::write(&book, compound(&[("Workbook", &stream)], 512)).unwrap();
        let converted = csv_text(&book).unwrap_err();
        let inspected = iqleb_core::inspect(&book, None).unwrap_err();
        for error in [converted, inspected] {
            assert_eq!(
                detail_tag(&error).as_deref(),
                Some("workbook-damaged"),
                "{error}"
            );
            assert!(error.to_string().contains("invalid-data"), "{error}");
        }
    }
}

#[test]
fn boundsheet_offsets_that_overlap_without_a_bof_are_refused_by_calamine_as_before() {
    let mut cell = vec![0; 6];
    cell.extend(number(99.0));
    let stream = two_sheets(
        |head, inside| [head, inside],
        Some(record(0x0203, &cell)),
        20,
    );
    let message = csv_of_book(BIFF8, &stream).unwrap_err();
    assert!(message.contains("probably damaged"), "{message}");
}

fn sheet_substream(version: u16, length: usize) -> Vec<u8> {
    let mut sheet = bof(version, 0x10);
    sheet.extend(label(version, 0, "v"));
    sheet.extend(formula(0x0006, 1, number(2.5), length));
    sheet.extend(record(0x000A, &[]));
    sheet
}

fn without_globals_end(version: u16, sheets: usize, length: usize, tail: &[u8]) -> Vec<u8> {
    let sheet = sheet_substream(version, length);
    let head =
        bof(version, 5).len() + sheets * boundsheet(version, 0).len() + record(0x00FF, &[]).len();
    let mut stream = bof(version, 5);
    for index in 0..sheets {
        stream.extend(boundsheet(version, head + index * sheet.len()));
    }
    stream.extend(record(0x00FF, &[]));
    for _ in 0..sheets {
        stream.extend(&sheet);
    }
    stream.extend(tail);
    stream
}

#[test]
fn a_workbook_whose_globals_have_no_end_record_converts_as_before() {
    for version in [BIFF5, BIFF8] {
        for sheets in [1, 2] {
            for tail in [&[][..], &[0x06, 0x00, 0xFF][..]] {
                for length in [20, 22] {
                    let stream = without_globals_end(version, sheets, length, tail);
                    let csv = csv_of_book(version, &stream).unwrap();
                    assert_eq!(
                        csv, "v\n2.5\n",
                        "{version:#x} {sheets} sheets, tail {tail:?}, formula of {length}"
                    );
                }
            }
        }
    }
}

fn embedded_sheet(version: u16, globals_end: u16) -> Vec<u8> {
    let inner = [
        bof(version, 0x10),
        label(version, 0, "emb"),
        record(0x000A, &[]),
    ]
    .concat();
    let sheet = [
        bof(version, 0x10),
        label(version, 0, "host"),
        record(0x1234, &inner),
        record(0x000A, &[]),
    ]
    .concat();
    let head = bof(version, 5).len() + 2 * boundsheet(version, 0).len() + record(0, &[]).len();
    let inside = head + bof(version, 0x10).len() + label(version, 0, "host").len() + 4;
    let mut stream = bof(version, 5);
    stream.extend(boundsheet(version, head));
    stream.extend(boundsheet(version, inside));
    stream.extend(record(globals_end, &[]));
    stream.extend(sheet);
    stream
}

#[test]
fn a_sheet_that_starts_inside_the_payload_of_an_unknown_record_converts_as_before() {
    for version in [BIFF5, BIFF8] {
        for globals_end in [0x000A, 0x00FF] {
            let stream = embedded_sheet(version, globals_end);
            let csv = csv_of_book(version, &stream).unwrap();
            assert!(
                csv.contains("host") || csv.contains("emb"),
                "{version:#x} {globals_end:#x} {csv}"
            );
        }
    }
}

#[test]
fn a_short_formula_inside_a_nested_substream_converts_as_before() {
    for version in [BIFF5, BIFF8] {
        for kind in [0x20, 0x40] {
            let mut cells = vec![label(version, 0, "v")];
            cells.push(bof(version, kind));
            cells.push(formula(0x0006, 1, number(2.5), 10));
            cells.push(record(0x000A, &[]));
            let mut tail = vec![1, 0, 0, 0, 0, 0];
            tail.extend(number(4.0));
            cells.push(record(0x0203, &tail));
            let stream = workbook(version, &[], &cells);
            let csv = csv_of_book(version, &stream).unwrap();
            assert_eq!(csv, "v\n4\n", "{version:#x} {kind:#x}");
        }
    }
}

#[test]
fn a_name_record_is_read_whole_whatever_its_length() {
    for version in [BIFF5, BIFF8] {
        for length in [14, 15, 63, 64, 65, 66, 127, 128, 129] {
            let body = name_record(version, length, 1, 0xFFFF);
            let cells = [formula(0x0006, 1, number(2.5), 22)];
            assert_eq!(
                csv_of(version, &body, &cells).as_deref(),
                Ok("v\n2.5\n"),
                "{length} bytes in {version:#x}"
            );
        }
    }
}

fn nested_chart_workbook(version: u16, filler: usize, length: usize) -> Vec<u8> {
    let globals = |first: usize, second: usize| {
        let mut stream = bof(version, 5);
        stream.extend(boundsheet(version, first));
        stream.extend(boundsheet(version, second));
        stream.extend(record(0x000A, &[]));
        stream.resize(stream.len() + filler, 0);
        stream
    };
    let first = globals(0, 0).len();
    let nested_at = first + bof(version, 0x10).len() + label(version, 0, "v").len();
    let mut stream = globals(first, nested_at);
    stream.extend(bof(version, 0x10));
    stream.extend(label(version, 0, "v"));
    stream.extend(bof(version, 0x20));
    stream.extend(formula(0x0006, 1, number(2.5), length));
    stream.extend(record(0x000A, &[]));
    stream.extend(record(0x000A, &[]));
    stream
}

#[test]
fn a_sheet_that_starts_at_a_nested_chart_with_a_short_formula_converts() {
    for version in [BIFF5, BIFF8] {
        for filler in [0, 1, 3, 4, 7, 8] {
            for length in [16, 20, 21] {
                let stream = nested_chart_workbook(version, filler, length);
                let csv = csv_of_book(version, &stream).unwrap();
                assert!(
                    csv == "v\n" || csv == "2.5\n",
                    "{version:#x} filler {filler} length {length}: {csv:?}"
                );
            }
        }
    }
}

fn globals_nested_workbook(version: u16, filler: usize, sheet_type: u8) -> Vec<u8> {
    let globals = |first: usize, second: usize| {
        let mut stream = bof(version, 5);
        let mut one = boundsheet(version, first);
        let mut two = boundsheet(version, second);
        one[9] = sheet_type;
        two[9] = 0;
        stream.extend(one);
        stream.extend(two);
        stream.extend(bof(version, 0x20));
        stream.extend(bof(version, 0x20));
        stream.extend(record(0x000A, &[]));
        stream.resize(stream.len() + filler, 0);
        stream
    };
    let probe = globals(0, 0);
    let nested_at = probe.len() - filler - record(0x000A, &[]).len() - 2 * bof(version, 0x20).len();
    let mut stream = globals(nested_at, probe.len());
    stream.extend(sheet_substream(version, 16));
    stream.extend(record(0x000A, &[]));
    stream
}

#[test]
fn a_sheet_listed_beside_one_that_starts_inside_the_globals_converts() {
    for sheet_type in [0u8, 1, 2] {
        for filler in [1usize, 3, 5, 7] {
            let stream = globals_nested_workbook(BIFF5, filler, sheet_type);
            let csv = converted(&compound(&[("Workbook", &stream)], 512), OutputFormat::Csv)
                .unwrap_or_else(|error| panic!("type {sheet_type} filler {filler}: {error}"));
            assert!(
                csv.contains("2.5"),
                "type {sheet_type} filler {filler}: {csv:?}"
            );
        }
    }
}
