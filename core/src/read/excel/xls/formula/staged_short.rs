use super::staged::bof;
use crate::read::excel::xls::guard::book_tests::xls_book::{container, record};
use crate::read::excel::xls::normalized;
use crate::read::guard::Budget;

const BIFF5: u16 = 0x0500;
const BIFF8: u16 = 0x0600;
const TEXT: [u8; 8] = [0, 0, 0, 0, 0, 0, 0xFF, 0xFF];
const NUMBER: [u8; 8] = [0, 0, 0, 0, 0, 0, 0xF0, 0x3F];

pub(super) fn boundsheet(version: u16, offset: usize) -> Vec<u8> {
    let mut data = (offset as u32).to_le_bytes().to_vec();
    data.extend([0, 0, 1]);
    if version == BIFF8 {
        data.push(0);
    }
    data.push(b'S');
    record(0x0085, &data)
}

pub(super) fn workbook(version: u16, globals: &[u8], cells: &[Vec<u8>]) -> Vec<u8> {
    let head = bof(version, 5).len() + globals.len() + boundsheet(version, 0).len() + 4;
    let mut stream = bof(version, 5);
    stream.extend(globals);
    stream.extend(boundsheet(version, head));
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(version, 0x10));
    for cell in cells {
        stream.extend(cell);
    }
    stream.extend(record(0x000A, &[]));
    stream.resize(stream.len().max(4096), 0);
    stream
}

pub(super) fn stage(stream: &[u8]) -> Result<(Vec<u8>, Option<Vec<u8>>), String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xls");
    let original = container(stream);
    std::fs::write(&path, &original).unwrap();
    let copy =
        normalized(&path, &Budget::new(&path, u64::MAX)).map_err(|error| error.to_string())?;
    Ok((
        original,
        copy.map(|copy| std::fs::read(copy.path()).unwrap()),
    ))
}

pub(super) fn changed(original: &[u8], copy: &[u8]) -> Vec<usize> {
    (0..original.len())
        .filter(|at| original[*at] != copy[*at])
        .collect()
}

fn formula(kind: u16, result: [u8; 8], length: usize) -> Vec<u8> {
    let mut data = vec![1, 0, 2, 0, 3, 0];
    data.extend(result);
    data.resize(length, 0);
    record(kind, &data)
}

fn position(original: &[u8], needle: &[u8]) -> usize {
    original
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap()
}

fn string(text: &str) -> Vec<u8> {
    let mut data = (text.len() as u16).to_le_bytes().to_vec();
    data.push(0);
    data.extend(text.as_bytes());
    record(0x0207, &data)
}

#[track_caller]
fn repaired(stream: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let (original, copy) = stage(stream).unwrap();
    (original, copy.unwrap())
}

#[track_caller]
fn assert_numbers<'a>(
    stream: &[u8],
    cells: impl IntoIterator<Item = &'a Vec<u8>>,
) -> (Vec<u8>, Vec<u8>) {
    let (original, copy) = repaired(stream);
    for cell in cells {
        let at = position(&original, cell);
        assert_eq!(copy[at..at + 2], [0x03, 0x02]);
    }
    (original, copy)
}

fn staged(cells: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>) {
    repaired(&workbook(BIFF8, &[], cells))
}

fn refused(cells: &[Vec<u8>]) -> String {
    stage(&workbook(BIFF8, &[], cells)).unwrap_err()
}

#[test]
fn a_formula_of_the_token_count_length_is_not_staged() {
    let stream = workbook(BIFF8, &[], &[formula(0x0006, NUMBER, 22)]);
    assert!(stage(&stream).unwrap().1.is_none());
}

#[test]
fn a_formula_one_byte_short_of_the_token_count_is_staged() {
    let stream = workbook(BIFF8, &[], &[formula(0x0006, NUMBER, 21)]);
    assert!(stage(&stream).unwrap().1.is_some());
}

#[test]
fn a_number_result_becomes_a_number_record_in_place() {
    for kind in [0x0006, 0x0206, 0x0406] {
        for length in 16..22 {
            let cell = formula(kind, NUMBER, length);
            let (original, copy) = staged(std::slice::from_ref(&cell));
            let at = position(&original, &cell);
            assert_eq!(copy[at..at + 2], [0x03, 0x02], "{kind:#06x} {length}");
            assert!(changed(&original, &copy)
                .iter()
                .all(|i| (at..at + 2).contains(i)));
            assert_eq!(
                copy[at + 2..at + length + 4],
                original[at + 2..at + length + 4]
            );
        }
    }
}

#[test]
fn a_boolean_or_error_result_becomes_a_bool_err_record() {
    for (result, value, is_error) in [
        ([1, 0, 1, 0, 0, 0, 0xFF, 0xFF], 1, 0),
        ([1, 0, 0, 0, 0, 0, 0xFF, 0xFF], 0, 0),
        ([2, 0, 7, 0, 0, 0, 0xFF, 0xFF], 7, 1),
    ] {
        let cell = formula(0x0006, result, 16);
        let (original, copy) = staged(std::slice::from_ref(&cell));
        let at = position(&original, &cell);
        assert_eq!(copy[at..at + 2], [0x05, 0x02]);
        assert_eq!(copy[at + 4 + 6..at + 4 + 8], [value, is_error]);
        assert_eq!(copy[at + 4..at + 4 + 6], original[at + 4..at + 4 + 6]);
    }
}

#[test]
fn an_empty_text_result_becomes_an_empty_label_record() {
    let cell = formula(0x0006, [3, 0, 9, 0, 0, 0, 0xFF, 0xFF], 20);
    let (original, copy) = staged(std::slice::from_ref(&cell));
    let at = position(&original, &cell);
    assert_eq!(copy[at..at + 2], [0x04, 0x02]);
    assert_eq!(copy[at + 4 + 6..at + 4 + 8], [0, 0]);
}

#[test]
fn an_unknown_result_type_is_left_for_calamine() {
    let cell = formula(0x0006, [4, 0, 0, 0, 0, 0, 0xFF, 0xFF], 20);
    let stream = workbook(BIFF8, &[], &[cell]);
    assert!(stage(&stream).unwrap().1.is_none());
}

fn records_from(bytes: &[u8], mut at: usize, count: usize) -> Vec<(u16, usize)> {
    let mut found = Vec::new();
    for _ in 0..count {
        let kind = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let length = usize::from(u16::from_le_bytes([bytes[at + 2], bytes[at + 3]]));
        found.push((kind, length));
        at += 4 + length;
    }
    found
}

#[test]
fn a_text_result_and_its_string_record_become_a_skipped_record_and_a_label() {
    for length in 16..22 {
        let cell = formula(0x0006, TEXT, length);
        let text = string("hello");
        let (original, copy) = staged(&[cell.clone(), text.clone()]);
        let at = position(&original, &cell);
        assert_eq!(
            records_from(&copy, at, 3),
            [(0xFFFF, length - 6), (0x0204, 6 + 8), (0x000A, 0)],
            "{length}"
        );
        let label = at + 4 + length - 6;
        assert_eq!(copy[label + 4..label + 10], original[at + 4..at + 10]);
        assert_eq!(
            copy[label + 10..label + 18],
            original[at + 4 + length + 4..at + 4 + length + 12]
        );
    }
}

#[test]
fn an_array_or_shared_formula_record_between_is_absorbed_by_the_skipped_record() {
    for between in [0x0221, 0x04BC] {
        let cell = formula(0x0006, TEXT, 20);
        let (original, copy) = staged(&[cell.clone(), record(between, &[0; 9]), string("hi")]);
        let at = position(&original, &cell);
        assert_eq!(
            records_from(&copy, at, 3),
            [(0xFFFF, 20 - 6 + 4 + 9), (0x0204, 6 + 5), (0x000A, 0)],
            "{between:#06x}"
        );
    }
}

#[test]
fn a_text_result_without_a_string_record_after_it_is_refused() {
    let label = record(0x0204, &[0; 9]);
    let two_between = [record(0x04BC, &[]), record(0x0221, &[]), string("x")];
    let continued = [record(0x003C, &[0; 4]), string("x")];
    for after in [
        vec![label],
        two_between.to_vec(),
        continued.to_vec(),
        vec![],
    ] {
        let mut cells = vec![formula(0x0006, TEXT, 20)];
        cells.extend(after);
        let message = refused(&cells);
        assert!(message.contains("invalid-data: the FORMULA record with id 0x0006 at offset"));
        assert!(message.contains("is 20 bytes long"), "{message}");
        assert!(!message.contains("damaged"), "{message}");
    }
}

fn long_string(length: usize) -> Vec<u8> {
    let mut data = vec![0; length];
    data[0] = 0xFF;
    record(0x0207, &data)
}

#[test]
fn a_string_record_that_fits_a_label_record_is_staged() {
    let cells = [formula(0x0006, TEXT, 16), long_string(65_529)];
    assert!(stage(&workbook(BIFF8, &[], &cells)).unwrap().1.is_some());
}

#[test]
fn a_string_record_one_byte_too_long_for_a_label_record_is_refused() {
    let message = refused(&[formula(0x0006, TEXT, 16), long_string(65_530)]);
    assert!(message.contains("too long"), "{message}");
}

#[test]
fn a_skipped_record_that_fits_its_length_field_is_staged() {
    let cells = [
        formula(0x0006, TEXT, 16),
        record(0x0221, &vec![0; 65_521]),
        string("x"),
    ];
    assert!(stage(&workbook(BIFF8, &[], &cells)).unwrap().1.is_some());
}

#[test]
fn a_skipped_record_one_byte_too_long_for_its_length_field_is_refused() {
    let cells = [
        formula(0x0006, TEXT, 16),
        record(0x0221, &vec![0; 65_522]),
        string("x"),
    ];
    let message = refused(&cells);
    assert!(message.contains("too long"), "{message}");
}

#[test]
fn a_formula_of_sixteen_bytes_is_read_and_one_of_fifteen_is_refused() {
    let ok = workbook(BIFF8, &[], &[formula(0x0006, NUMBER, 16)]);
    assert!(stage(&ok).unwrap().1.is_some());
    for kind in [0x0006, 0x0206, 0x0406] {
        for length in [0, 4, 14, 15] {
            let message = refused(&[formula(kind, NUMBER, length)]);
            assert!(
                message.contains("invalid-data: the FORMULA record with id"),
                "{message}"
            );
            assert!(message.contains(&format!("{kind:#06x}")), "{message}");
            assert!(
                message.contains(&format!("is {length} bytes long")),
                "{message}"
            );
        }
    }
}

#[test]
fn a_short_formula_outside_every_listed_sheet_is_left_alone() {
    let mut stream = workbook(BIFF8, &[], &[formula(0x0006, NUMBER, 22)]);
    let mut tail = bof(BIFF8, 0x10);
    tail.extend(formula(0x0006, NUMBER, 3));
    tail.extend(record(0x000A, &[]));
    let start = stream.iter().rposition(|b| *b != 0).unwrap() + 1;
    stream[start..start + tail.len()].copy_from_slice(&tail);
    assert!(stage(&stream).unwrap().1.is_none());
}

#[test]
fn a_short_formula_after_the_sheet_end_record_is_left_alone() {
    let cells = [record(0x000A, &[]), formula(0x0006, NUMBER, 3)];
    let stream = workbook(BIFF8, &[], &cells);
    assert!(stage(&stream).unwrap().1.is_none());
}

#[test]
fn an_excel_5_workbook_is_staged_like_an_excel_97_one() {
    let stream = workbook(BIFF5, &[], &[formula(0x0006, NUMBER, 20)]);
    assert!(stage(&stream).unwrap().1.is_some());
}

#[test]
fn a_biff4_workbook_is_staged_like_a_biff5_one() {
    let stream = workbook(0x0400, &[], &[formula(0x0006, NUMBER, 20)]);
    assert!(stage(&stream).unwrap().1.is_some());
}

fn with_opening_bof(opening: Vec<u8>) -> Vec<u8> {
    let mut stream = opening.clone();
    stream.extend(boundsheet(
        BIFF8,
        opening.len() + boundsheet(BIFF8, 0).len() + 4,
    ));
    stream.extend(record(0x000A, &[]));
    stream.extend(bof(BIFF8, 0x10));
    stream.extend(formula(0x0006, NUMBER, 20));
    stream.extend(record(0x000A, &[]));
    stream.resize(4096, 0);
    stream
}

#[test]
fn a_workbook_opening_bof_of_two_bytes_still_holds_its_version() {
    let stream = with_opening_bof(record(0x0809, &BIFF8.to_le_bytes()));
    assert!(stage(&stream).unwrap().1.is_some());
}

#[test]
fn a_workbook_opening_bof_of_one_byte_is_refused_by_name() {
    let stream = with_opening_bof(record(0x0809, &[0x00]));
    let message = stage(&stream).unwrap_err();
    assert!(
        message.contains("the BOF record with id 0x0809 at offset 0"),
        "{message}"
    );
}

#[test]
fn a_short_formula_after_records_with_odd_lengths_is_found() {
    let cells = [
        record(0x0204, &[0xFF; 7]),
        record(0x0203, &[0xFF; 8]),
        formula(0x0006, NUMBER, 20),
    ];
    let (original, copy) = staged(&cells);
    let at = position(&original, &cells[2]);
    assert_eq!(copy[at..at + 2], [0x03, 0x02]);
}

fn substream(cells: &[Vec<u8>]) -> Vec<u8> {
    let mut stream = bof(BIFF8, 0x10);
    for cell in cells {
        stream.extend(cell);
    }
    stream.extend(record(0x000A, &[]));
    stream
}

fn sheets_workbook(
    sheets: &[Vec<Vec<u8>>],
    offsets: impl Fn(&[usize]) -> Vec<usize>,
) -> (Vec<u8>, Vec<usize>) {
    let layout = |count: usize| {
        let head = bof(BIFF8, 5).len() + count * boundsheet(BIFF8, 0).len() + 4;
        let mut starts = Vec::new();
        let mut body = Vec::new();
        for sheet in sheets {
            starts.push(head + body.len());
            body.extend(substream(sheet));
        }
        (starts, body)
    };
    let count = offsets(&layout(sheets.len()).0).len();
    let (starts, body) = layout(count);
    let mut stream = bof(BIFF8, 5);
    for offset in offsets(&starts) {
        stream.extend(boundsheet(BIFF8, offset));
    }
    stream.extend(record(0x000A, &[]));
    stream.extend(body);
    stream.resize(stream.len().max(4096), 0);
    (stream, starts)
}

fn embedded() -> Vec<u8> {
    formula(0x0006, [9, 0, 0, 0, 0, 0, 0xF0, 0x3F], 20)
}

fn label_holding(bytes: &[u8]) -> Vec<u8> {
    let mut data = vec![0; 6];
    data.extend((bytes.len() as u16).to_le_bytes());
    data.push(0);
    data.extend(bytes);
    record(0x0204, &data)
}

fn formula_holding(bytes: &[u8]) -> Vec<u8> {
    let mut data = vec![1, 0, 2, 0, 3, 0];
    data.resize(22, 0);
    data.extend(bytes);
    record(0x0006, &data)
}

fn left_alone(stream: &[u8]) {
    let mut stream = stream.to_vec();
    stream.resize(stream.len().max(4096), 0);
    assert!(stage(&stream).unwrap().1.is_none());
}

#[test]
fn boundsheet_offsets_that_overlap_are_left_alone_whatever_the_record_or_their_order() {
    for (name, host) in [
        ("label", label_holding(&embedded())),
        ("formula", formula_holding(&embedded())),
    ] {
        let sheets = [vec![host], vec![]];
        let (probe, _) = sheets_workbook(&sheets, |starts| starts.to_vec());
        let inside = position(&probe, &embedded());
        let (forward, _) = sheets_workbook(&sheets, |starts| vec![starts[0], inside]);
        let (reverse, _) = sheets_workbook(&sheets, |starts| vec![inside, starts[0]]);
        for (order, stream) in [("forward", forward), ("reverse", reverse)] {
            let rewritten = stage(&stream).map(|(_, copy)| copy.is_some());
            assert_eq!(rewritten, Ok(false), "{name} {order}");
        }
    }
}

#[test]
fn a_boundsheet_offset_inside_the_workbook_globals_is_left_alone() {
    let cells = vec![formula(0x0006, NUMBER, 20)];
    let (probe, _) = sheets_workbook(std::slice::from_ref(&cells), |starts| starts.to_vec());
    let globals_end = bof(BIFF8, 5).len() + boundsheet(BIFF8, 0).len() + 4;
    assert!(probe.len() > globals_end);
    for inside in [2, globals_end - 1] {
        let (stream, _) = sheets_workbook(std::slice::from_ref(&cells), |_| vec![inside]);
        left_alone(&stream);
    }
}

#[test]
fn a_boundsheet_offset_at_the_end_of_the_globals_is_read() {
    let cells = vec![formula(0x0006, NUMBER, 20)];
    let (stream, starts) = sheets_workbook(&[cells], |starts| starts.to_vec());
    assert!(stage(&stream).unwrap().1.is_some());
    assert_eq!(
        starts[0],
        bof(BIFF8, 5).len() + boundsheet(BIFF8, 0).len() + 4
    );
}

#[test]
fn a_boundsheet_offset_at_the_end_of_the_previous_sheet_is_read_and_one_byte_before_is_left_alone()
{
    let first = vec![formula(0x0006, NUMBER, 20)];
    let second = vec![formula(0x0006, NUMBER, 21)];
    let (stream, _) = sheets_workbook(&[first.clone(), second.clone()], |s| s.to_vec());
    assert_numbers(&stream, [&first[0], &second[0]]);
    let (stream, _) = sheets_workbook(&[first.clone(), second.clone()], |s| vec![s[0], s[1] - 1]);
    let (original, copy) = assert_numbers(&stream, &first);
    let at = position(&original, &second[0]);
    assert_eq!(copy[at..at + 2], second[0][..2]);
}

#[test]
fn boundsheet_offsets_in_reverse_order_are_read() {
    let first = vec![formula(0x0006, NUMBER, 20)];
    let second = vec![formula(0x0006, NUMBER, 21)];
    let (stream, _) = sheets_workbook(&[first.clone(), second.clone()], |s| vec![s[1], s[0]]);
    assert_numbers(&stream, [&first[0], &second[0]]);
}

#[test]
fn boundsheet_offsets_that_are_identical_are_read_once() {
    let cells = vec![formula(0x0006, NUMBER, 20)];
    let (shared, starts) = sheets_workbook(&[cells.clone(), vec![]], |s| vec![s[0], s[0]]);
    assert_eq!(starts.len(), 2);
    let (original, copy) = assert_numbers(&shared, &cells);
    assert_eq!(changed(&original, &copy).len(), 2);
}

#[test]
fn a_number_whose_exponent_bytes_are_close_to_the_text_marker_stays_a_number() {
    let doubles: [[u8; 8]; 5] = [
        [0, 0, 0, 0, 0, 0, 0xFF, 0x3F],
        [0, 0, 0, 0, 0, 0, 0xF0, 0xFF],
        [0, 0, 0, 0, 0, 0, 0xF0, 0x7F],
        [0, 0, 0, 0, 0, 0, 0xF8, 0x7F],
        [0, 0, 0, 0, 0, 0, 0xFF, 0x7F],
    ];
    for result in doubles {
        for length in [16, 20, 21] {
            let cell = formula(0x0006, result, length);
            let (original, copy) = staged(std::slice::from_ref(&cell));
            let at = position(&original, &cell);
            assert_eq!(copy[at..at + 2], [0x03, 0x02], "{result:?} {length}");
            assert_eq!(
                changed(&original, &copy),
                [at, at + 1],
                "{result:?} {length}"
            );
        }
        let cell = formula(0x0006, result, 22);
        let stream = workbook(BIFF8, &[], &[cell]);
        assert!(stage(&stream).unwrap().1.is_none(), "{result:?}");
    }
}

fn without_globals_end(stream: &mut [u8]) {
    let at = position(stream, &record(0x000A, &[]));
    stream[at..at + 2].copy_from_slice(&0x00FFu16.to_le_bytes());
}

#[test]
fn workbook_globals_with_no_end_record_are_read_like_any_others() {
    let cells = vec![formula(0x0006, NUMBER, 20)];
    let (mut stream, _) = sheets_workbook(std::slice::from_ref(&cells), |starts| starts.to_vec());
    without_globals_end(&mut stream);
    assert_numbers(&stream, [&cells[0]]);
}

#[test]
fn boundsheet_offsets_with_no_readable_record_do_not_overlap_anything_unless_past_the_stream() {
    let cells = vec![formula(0x0006, NUMBER, 20)];
    let (stream, starts) = sheets_workbook(std::slice::from_ref(&cells), |starts| starts.to_vec());
    let end = stream.len();
    for tail in [
        vec![end - 2, end - 1],
        vec![end, end + 5000],
        vec![end - 1, end],
    ] {
        let (stream, _) = sheets_workbook(std::slice::from_ref(&cells), |starts| {
            starts.iter().copied().chain(tail.iter().copied()).collect()
        });
        if tail.last().is_some_and(|last| *last > end + 4000) {
            let message = stage(&stream).unwrap_err();
            assert!(
                message.contains("the BOUNDSHEET record with id 0x0085 at offset"),
                "{message}"
            );
            continue;
        }
        let (original, copy) = repaired(&stream);
        let at = position(&original, &cells[0]);
        assert_eq!(copy[at..at + 2], [0x03, 0x02], "{tail:?} {starts:?}");
    }
}

#[test]
fn a_boundsheet_offset_on_a_record_boundary_inside_another_sheet_is_read() {
    let cells = vec![
        label_holding(&[b'a'; 3]),
        formula(0x0006, NUMBER, 20),
        formula(0x0206, NUMBER, 21),
    ];
    let (probe, _) = sheets_workbook(std::slice::from_ref(&cells), |starts| {
        vec![starts[0], starts[0]]
    });
    let second = position(&probe, &cells[1]);
    let (stream, _) = sheets_workbook(std::slice::from_ref(&cells), |starts| {
        vec![starts[0], second]
    });
    assert_numbers(&stream, &cells[1..]);
}

#[test]
fn boundsheet_offsets_that_overlap_a_later_sheet_are_left_alone() {
    let first = vec![formula(0x0006, NUMBER, 21)];
    let host = vec![label_holding(&embedded())];
    let sheets = [first, host, vec![]];
    let (probe, starts) = sheets_workbook(&sheets, |starts| starts.to_vec());
    let inside = position(&probe, &embedded());
    let (stream, _) = sheets_workbook(&sheets, |starts| vec![starts[0], starts[1], inside]);
    assert!(starts[1] < inside);
    let (original, copy) = repaired(&stream);
    let at = position(&original, &sheets[0][0]);
    assert_eq!(changed(&original, &copy), [at, at + 1]);
    assert_eq!(copy[at..at + 2], [0x03, 0x02]);
}

#[test]
fn a_sheet_after_a_gap_is_the_anchor_of_the_sheets_inside_it() {
    let overshooting = vec![vec![0xFF, 0, 4, 0, 0, 0, 0]];
    let later = vec![label_holding(b"abc"), formula(0x0006, NUMBER, 20)];
    let sheets = [vec![], overshooting, later.clone()];
    let (probe, _) = sheets_workbook(&sheets, |starts| vec![starts[0], starts[2], starts[2]]);
    let inside = position(&probe, &later[1]);
    let (stream, _) = sheets_workbook(&sheets, |starts| vec![starts[0], starts[2], inside]);
    assert_numbers(&stream, [&later[1]]);
}

#[test]
fn a_workbook_with_no_end_record_at_all_still_leaves_a_misaligned_sheet_alone() {
    let cells = vec![formula(0x0006, NUMBER, 20)];
    let (mut stream, _) = sheets_workbook(&[cells], |_| vec![2]);
    while stream
        .windows(4)
        .any(|window| window == record(0x000A, &[]))
    {
        without_globals_end(&mut stream);
    }
    left_alone(&stream);
}

fn unknown_holding(bytes: &[u8]) -> Vec<u8> {
    record(0x1234, bytes)
}

#[test]
fn a_sheet_that_starts_inside_the_payload_of_an_unknown_record_is_left_alone() {
    let inner = [bof(BIFF8, 0x10), label_holding(b"x"), record(0x000A, &[])].concat();
    let host = vec![unknown_holding(&inner)];
    let (probe, _) = sheets_workbook(&[host.clone(), vec![]], |starts| starts.to_vec());
    let inside = position(&probe, &inner);
    for end in [false, true] {
        let (mut stream, _) =
            sheets_workbook(&[host.clone(), vec![]], |starts| vec![starts[0], inside]);
        if end {
            without_globals_end(&mut stream);
        }
        left_alone(&stream);
    }
}

#[test]
fn an_inflated_record_length_that_steps_over_the_next_sheet_leaves_it_alone() {
    let second = vec![label_holding(b"two")];
    let reach = record(0x000A, &[]).len() + substream(&second).len();
    for inflated in 1..=reach {
        let header = vec![0x34, 0x12, inflated as u8, (inflated >> 8) as u8];
        let (stream, _) =
            sheets_workbook(&[vec![header], second.clone()], |starts| starts.to_vec());
        left_alone(&stream);
    }
}

fn trap(lead: &[u8]) -> Vec<u8> {
    let mut data = lead.to_vec();
    data.extend(formula(0x0006, NUMBER, 20));
    record(0x0004, &data)
}

#[test]
fn a_sheet_that_starts_inside_the_end_record_of_the_previous_sheet_is_left_alone() {
    let globals = |first: usize, second: usize| {
        let mut stream = bof(BIFF8, 5);
        stream.extend(boundsheet(BIFF8, first));
        stream.extend(boundsheet(BIFF8, second));
        stream.extend(record(0x000A, &[]));
        stream
    };
    let first = globals(0, 0).len();
    let end = first + bof(BIFF8, 0x10).len();
    let mut stream = globals(first, end + 2);
    stream.extend(bof(BIFF8, 0x10));
    stream.extend(record(0x000A, &[]));
    stream.extend(trap(&[0, 0]));
    left_alone(&stream);
}

#[test]
fn a_sheet_that_starts_inside_the_end_record_of_the_globals_is_left_alone() {
    let globals = |sheet: usize| {
        let mut stream = bof(BIFF8, 5);
        stream.extend(boundsheet(BIFF8, sheet));
        stream.extend(record(0x000A, &[]));
        stream
    };
    let end = globals(0).len();
    let mut stream = globals(end - 2);
    stream.extend(trap(&[0, 0]));
    left_alone(&stream);
}

#[test]
fn a_sheet_that_starts_inside_a_record_of_globals_with_no_end_record_is_left_alone() {
    let head = bof(BIFF8, 5).len() + boundsheet(BIFF8, 0).len();
    let mut stream = bof(BIFF8, 5);
    stream.extend(boundsheet(BIFF8, head + 4));
    stream.extend(trap(&[0, 0, 2, 0, 0, 0]));
    left_alone(&stream);
}

fn nested(kind: u16, inside: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let mut cells = vec![
        label_holding(b"v"),
        record(0x0809, &[0, 6, kind as u8, (kind >> 8) as u8]),
    ];
    cells.extend(inside);
    cells.push(record(0x000A, &[]));
    cells.push(record(
        0x0203,
        &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10, 0x40],
    ));
    cells
}

#[test]
fn records_inside_a_nested_substream_are_neither_repaired_nor_refused() {
    let shapes: [Vec<Vec<u8>>; 4] = [
        vec![formula(0x0006, NUMBER, 10)],
        vec![formula(0x0006, NUMBER, 20)],
        vec![formula(0x0006, TEXT, 20)],
        vec![formula(0x0006, TEXT, 20), record(0x0204, &[0; 9])],
    ];
    for kind in [0x05, 0x06, 0x10, 0x20, 0x40, 0x100] {
        for inside in &shapes {
            let (stream, _) = sheets_workbook(&[nested(kind, inside.clone())], |s| s.to_vec());
            left_alone(&stream);
        }
    }
}

#[test]
fn a_substream_nested_in_a_nested_one_ends_at_its_own_end_record() {
    let deep = vec![
        record(0x0809, &[0, 6, 0x20, 0]),
        formula(0x0006, NUMBER, 10),
        record(0x000A, &[]),
        formula(0x0006, NUMBER, 10),
    ];
    let mut cells = nested(0x20, deep);
    cells.push(formula(0x0006, NUMBER, 20));
    let (stream, _) = sheets_workbook(&[cells.clone()], |s| s.to_vec());
    let (original, copy) = repaired(&stream);
    let at = position(&original, &cells[cells.len() - 1]);
    assert_eq!(changed(&original, &copy), [at, at + 1]);
}

#[test]
fn a_short_formula_after_a_nested_substream_is_still_repaired() {
    let mut cells = nested(0x20, vec![formula(0x0006, NUMBER, 10)]);
    cells.push(formula(0x0006, NUMBER, 20));
    let (stream, _) = sheets_workbook(&[cells.clone()], |s| s.to_vec());
    let (original, copy) = repaired(&stream);
    let at = position(&original, &cells[cells.len() - 1]);
    assert_eq!(copy[at..at + 2], [0x03, 0x02]);
    assert_eq!(changed(&original, &copy), [at, at + 1]);
}

fn text_workbook(records: usize) -> Vec<u8> {
    let mut cells = Vec::new();
    for _ in 0..records {
        cells.push(formula(0x0006, TEXT, 20));
        cells.push(string("x"));
    }
    workbook(BIFF8, &[], &cells)
}

fn staged_with_budget(stream: &[u8], budget: u64) -> Result<bool, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("book.xls");
    std::fs::write(&path, container(stream)).unwrap();
    normalized(&path, &Budget::new(&path, budget))
        .map(|copy| copy.is_some())
        .map_err(|error| error.to_string())
}

const EDITS_OF_A_TEXT_RECORD: u64 = 14 * 16;
const GUARD_CHARGE_OF_A_TEXT_RECORD: u64 = 96 + 32 + 4;
const GUARD_CHARGE_OF_THE_CELL: u64 = 128;
const HEADER_ALLOWANCE: u64 = 300 * 1024;

#[test]
fn the_repair_edits_are_charged_in_proportion_to_the_records() {
    for records in [5000u64, 40000] {
        let stream = text_workbook(records as usize);
        let enough = HEADER_ALLOWANCE + 5 * records * EDITS_OF_A_TEXT_RECORD;
        let short_of_it = (GUARD_CHARGE_OF_THE_CELL + records * GUARD_CHARGE_OF_A_TEXT_RECORD)
            .next_multiple_of(32);
        assert_eq!(staged_with_budget(&stream, enough), Ok(true), "{records}");
        let message = staged_with_budget(&stream, short_of_it).unwrap_err();
        assert!(
            message.contains("repairing short Excel records"),
            "{message}"
        );
    }
}

#[test]
fn a_workbook_that_needs_no_repair_charges_nothing() {
    let cells = vec![formula(0x0006, NUMBER, 22); 2000];
    let stream = workbook(BIFF8, &[], &cells);
    assert_eq!(staged_with_budget(&stream, HEADER_ALLOWANCE), Ok(false));
}

#[test]
fn a_name_record_is_read_whole_whatever_its_length_in_the_staged_bytes() {
    for length in [14, 63, 64, 65, 128, 129, 4096, 65_534, 65_535] {
        let mut data = vec![0, 0, 0, 1, 0, 0];
        data.resize(14, 0);
        data.push(0);
        data.resize(length, b'n');
        let name = record(0x0018, &data);
        let cell = formula(0x0006, NUMBER, 20);
        let stream = workbook(BIFF8, &name, std::slice::from_ref(&cell));
        let (original, copy) = stage(&stream).unwrap();
        let copy = copy.unwrap_or_else(|| panic!("{length}"));
        let at = position(&original, &cell);
        assert_eq!(copy[at..at + 2], [0x03, 0x02], "{length}");
    }
}

#[test]
fn the_edit_room_is_reserved_in_doubling_steps_and_charged_for_what_is_held() {
    use super::short::{make_room, FIRST_ROOM};
    let budget = crate::read::guard::Budget::new(std::path::Path::new("book.xls"), u64::MAX);
    let mut edits: Vec<(u64, u8)> = Vec::new();
    let mut capacities = Vec::new();
    for records in 0..20_000u64 {
        assert!(make_room(&mut edits, &budget).is_ok());
        assert!(edits.capacity() >= edits.len() + 14);
        assert!(budget.used() >= edits.capacity() as u64 * 16);
        if capacities.last() != Some(&edits.capacity()) {
            capacities.push(edits.capacity());
        }
        edits.extend((0..14).map(|at| (records * 14 + at, 0)));
    }
    assert_eq!(edits.len(), 20_000 * 14);
    assert!(edits
        .iter()
        .enumerate()
        .all(|(at, edit)| edit.0 == at as u64));
    assert!(capacities[0] >= FIRST_ROOM);
    assert!(capacities.len() <= 13, "{}", capacities.len());
    assert!(budget.used() <= 3 * edits.capacity() as u64 * 16);
}

#[test]
fn a_name_record_whose_formula_fills_the_record_is_not_rewritten_whatever_its_length() {
    for length in [65usize, 100, 129, 200, 4096, 65_535] {
        let mut data = vec![0, 0, 0, 0];
        data.extend(((length - 15) as u16).to_le_bytes());
        data.resize(14, 0);
        data.push(0);
        data.resize(length, b'n');
        let name = record(0x0018, &data);
        let stream = workbook(BIFF8, &name, &[]);
        assert!(stage(&stream).unwrap().1.is_none(), "{length}");
    }
}

#[test]
fn a_sheet_that_starts_at_a_nested_substream_repairs_the_formulas_the_first_sheet_skipped() {
    let nested_cells = vec![
        label_holding(b"v"),
        record(0x0809, &[0, 6, 0x20, 0]),
        formula(0x0006, NUMBER, 20),
        record(0x000A, &[]),
    ];
    for padding in [0usize, 1, 2, 3, 4, 5, 6, 7, 8] {
        let globals = |first: usize, second: usize| {
            let mut stream = bof(BIFF8, 5);
            stream.extend(boundsheet(BIFF8, first));
            stream.extend(boundsheet(BIFF8, second));
            stream.extend(record(0x000A, &[]));
            stream.resize(stream.len() + padding, 0);
            stream
        };
        let first = globals(0, 0).len();
        let nested_at = first + bof(BIFF8, 0x10).len() + nested_cells[0].len();
        let mut stream = globals(first, nested_at);
        stream.extend(substream(&nested_cells));
        stream.resize(stream.len().max(4096), 0);
        let (original, copy) = stage(&stream).unwrap();
        let copy = copy.unwrap_or_else(|| panic!("padding {padding}"));
        let at = position(&original, &nested_cells[2]);
        assert_eq!(copy[at..at + 2], [0x03, 0x02], "padding {padding}");
    }
}

#[test]
fn the_edit_buffer_grows_only_when_fewer_than_a_records_worth_of_slots_remain() {
    use super::short::{make_room, FIRST_ROOM};
    let capacity = 4 * FIRST_ROOM;
    let limit = 16 * (FIRST_ROOM + 2 * FIRST_ROOM + capacity) as u64;
    let budget = crate::read::guard::Budget::new(std::path::Path::new("book.xls"), limit);
    let mut edits: Vec<(u64, u8)> = Vec::new();
    let mut accepted = 0;
    while make_room(&mut edits, &budget).is_ok() {
        accepted += 1;
        edits.extend([(0, 0), (0, 0)]);
    }
    assert_eq!(accepted, (capacity - 16) / 2 + 1);
    assert_eq!(edits.capacity(), capacity);
}
