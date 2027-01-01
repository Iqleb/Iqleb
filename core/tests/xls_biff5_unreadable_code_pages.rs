use crate::xls_sst_surrogate::{biff5_workbook, record, text_column};
use crate::xls_stream_names::compound;

const UNREADABLE: [u16; 32] = [
    437, 500, 708, 709, 710, 720, 737, 775, 850, 852, 855, 857, 858, 860, 861, 862, 863, 864, 865,
    869, 875, 10004, 10005, 10006, 10007, 10010, 10021, 10029, 10079, 10081, 10082, 20127,
];

fn read(codepage: u16, text: &[u8]) -> Result<Vec<String>, String> {
    read_stream(&biff5_workbook(codepage, &[text]))
}

fn read_stream(stream: &[u8]) -> Result<Vec<String>, String> {
    text_column(&compound(&[("Book", stream)], 512))
}

#[test]
fn ascii_text_in_an_unreadable_single_byte_code_page_is_read() {
    for codepage in UNREADABLE {
        assert_eq!(
            read(codepage, b"plain ascii").unwrap(),
            ["plain ascii"],
            "code page {codepage}"
        );
    }
}

#[test]
fn text_above_ascii_in_an_unreadable_code_page_is_refused_naming_it_in_decimal() {
    for codepage in UNREADABLE {
        let error = read(codepage, b"caf\x82").unwrap_err();
        assert!(
            error.contains("unsupported-encoding")
                && error.contains(&format!("code page {codepage},"))
                && error.contains("re-save it as .xlsx or as an Excel 97-2003 .xls")
                && !error.contains("not found"),
            "code page {codepage}: {error}"
        );
    }
}

#[test]
fn a_code_page_record_of_0_1_or_2_reads_as_windows_1252() {
    for codepage in [0, 1, 2] {
        assert_eq!(
            read(codepage, b"caf\xe9").unwrap(),
            ["caf\u{e9}"],
            "code page {codepage}"
        );
    }
}

#[test]
fn the_double_byte_refusal_keeps_its_wording() {
    let error = read(936, &[0xD6, 0xD0]).unwrap_err();
    assert!(
        error.contains(
            "GBK code page 936, a double-byte code page that cannot be read without garbling it"
        ),
        "{error}"
    );
}

#[test]
fn a_sheet_name_above_ascii_in_an_unreadable_code_page_is_refused() {
    let mut stream = biff5_workbook(437, &[b"plain"]);
    let at = stream
        .windows(4)
        .position(|window| window == [0x85, 0, 8, 0])
        .unwrap()
        + 11;
    stream[at] = 0xE9;
    let error = read_stream(&stream).unwrap_err();
    assert!(error.contains("code page 437,"), "{error}");
}

#[test]
fn string_results_and_rich_strings_above_ascii_are_refused() {
    let mut rich = vec![0; 6];
    rich.extend([1, 0, 0xE9, 0, 0]);
    let string = vec![1, 0, 0xE9];
    for (kind, body) in [(0x00D6, rich), (0x0207, string)] {
        let mut stream = biff5_workbook(437, &[b"plain"]);
        let end = stream.len() - 4;
        stream.splice(end..end, record(kind, &body));
        let error = read_stream(&stream).unwrap_err();
        assert!(error.contains("code page 437,"), "{kind:#x}: {error}");
    }
}

#[test]
fn a_record_older_than_excel_5_in_an_unreadable_code_page_is_refused_even_when_ascii() {
    for version in [0x0200u16, 0x0300, 0x0400] {
        let mut stream = biff5_workbook(437, &[b"ascii"]);
        stream[4..6].copy_from_slice(&version.to_le_bytes());
        let error = read_stream(&stream).unwrap_err();
        assert!(
            error.contains("unsupported-encoding") && error.contains("code page 437,"),
            "{version:#x}: {error}"
        );
    }
}
