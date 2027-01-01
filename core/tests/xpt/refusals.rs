use iqleb_core::{convert, ConvertOptions, CsvOptions, InputEncoding, OutputFormat};

use super::support::{
    character, convert_file, csv_of, fixture, header, library, member_bytes, numeric, refusal,
    single, text, write, Member, Variable,
};
use crate::common::cut_file::assert_cut_is_seen;

fn bytes_of(name: &str) -> Vec<u8> {
    std::fs::read(fixture(name)).unwrap()
}

fn data_start(bytes: &[u8]) -> usize {
    (0..bytes.len() / 80)
        .find(|record| bytes[record * 80..].starts_with(b"HEADER RECORD*******OBS"))
        .map(|record| (record + 1) * 80)
        .unwrap()
}

#[test]
fn a_file_that_is_not_a_transport_library_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "plain.xpt", b"id,name\n1,a\n");
    assert!(refusal(&input).contains("does not start like a SAS transport file"));
}

#[test]
fn version_8_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "v8.xpt", &bytes_of("numbers_v8.xpt"));
    let message = refusal(&input);
    assert!(
        message.contains("version 8 (LIBV8) is not supported"),
        "{message}"
    );
}

#[test]
fn a_cport_file_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes =
        b"**COMPRESSED** **COMPRESSED** **COMPRESSED** **COMPRESSED** **COMPRESSED********"
            .to_vec();
    bytes.resize(800, b' ');
    let input = write(dir.path(), "cport.xpt", &bytes);
    assert!(refusal(&input).contains("PROC CPORT"));
}

#[test]
fn vax_namestr_records_are_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = bytes_of("numbers_v5.xpt");
    let at = 240 + 75;
    assert_eq!(&bytes[at..at + 3], b"140");
    bytes[at..at + 3].copy_from_slice(b"136");
    let input = write(dir.path(), "vax.xpt", &bytes);
    assert!(refusal(&input).contains("136-byte VAX/VMS"));
}

#[test]
fn text_outside_ascii_is_refused_by_column_and_row() {
    let dir = tempfile::tempdir().unwrap();
    let rows = vec![vec![text("ok", 4)], vec![vec![b'c', b'a', b'f', 0xe9]]];
    let input = write(
        dir.path(),
        "latin.xpt",
        &single(vec![character("name", 4)], rows),
    );
    let message = refusal(&input);
    assert!(message.contains("column 'name'"), "{message}");
    assert!(message.contains("row 2"), "{message}");
    assert!(message.contains("not ASCII"), "{message}");
}

#[test]
fn a_label_outside_ascii_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let variable = Variable {
        label: "caf\u{e9}",
        ..numeric("x", 8)
    };
    let input = write(dir.path(), "label.xpt", &single(vec![variable], vec![]));
    assert!(refusal(&input).contains("variable label is not ASCII"));
}

#[test]
fn a_file_cut_inside_a_record_or_a_header_is_refused_and_no_cut_panics() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["numbers_v5.xpt", "dates_v5.xpt", "empty_v5.xpt"] {
        let bytes = bytes_of(name);
        for len in 1..bytes.len() {
            let input = write(dir.path(), "cut.xpt", &bytes[..len]);
            let outcome = convert_file(&input, OutputFormat::Csv);
            assert_cut_is_seen("xpt", &bytes, len, outcome.is_err());
        }
    }
}

#[test]
fn a_truncated_file_says_it_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = bytes_of("numbers_v5.xpt");
    let input = write(dir.path(), "cut.xpt", &bytes[..data_start(&bytes) + 20]);
    assert!(refusal(&input).contains("the file is truncated"));
}

#[test]
fn a_flipped_byte_anywhere_is_read_or_refused_and_never_panics() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["numbers_v5.xpt", "dates_v5.xpt"] {
        let bytes = bytes_of(name);
        for at in 0..bytes.len() {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0xff;
            let input = write(dir.path(), "flip.xpt", &damaged);
            let _ = convert_file(&input, OutputFormat::Csv);
        }
    }
}

#[test]
fn a_declared_variable_count_beyond_the_file_is_refused_before_any_allocation() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = bytes_of("numbers_v5.xpt");
    let at = 240 + 80 * 4 + 54;
    bytes[at..at + 4].copy_from_slice(b"9999");
    let input = write(dir.path(), "many.xpt", &bytes);
    assert!(refusal(&input).contains("truncated"));
}

#[test]
fn a_variable_of_an_unknown_type_or_width_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    for (kind, width) in [(3u16, 8u16), (1, 1), (1, 9), (2, 0)] {
        let mut bytes = single(vec![numeric("x", 8)], vec![]);
        let at = 240 + 80 * 5;
        bytes[at..at + 2].copy_from_slice(&kind.to_be_bytes());
        bytes[at + 4..at + 6].copy_from_slice(&width.to_be_bytes());
        let input = write(dir.path(), "kind.xpt", &bytes);
        assert!(
            refusal(&input).contains("variable description is damaged"),
            "{kind} {width}"
        );
    }
}

#[test]
fn data_that_is_not_whole_observations_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = single(vec![numeric("x", 3)], vec![]);
    bytes.extend(std::iter::repeat_n(b'X', 80));
    let input = write(dir.path(), "junk.xpt", &bytes);
    assert!(refusal(&input).contains("observation data is damaged"));
}

#[test]
fn a_library_without_members_is_refused_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "none.xpt", &library(&[]));
    assert!(!refusal(&input).is_empty());
}

#[test]
fn a_member_without_variables_is_refused_as_empty() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "novars.xpt", &single(vec![], vec![]));
    assert!(!refusal(&input).is_empty());
}

#[test]
fn bytes_after_the_last_member_header_that_are_not_a_member_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = library(&[]);
    bytes.extend(header("MEMBER", "000000000000000001600000000140  "));
    bytes.extend(vec![b' '; 40]);
    let input = write(dir.path(), "stub.xpt", &bytes);
    assert!(!refusal(&input).is_empty());
    let alone = member_bytes(&Member {
        name: "X",
        variables: vec![numeric("x", 8)],
        rows: vec![],
    });
    let input = write(dir.path(), "headless.xpt", &alone);
    assert!(refusal(&input).contains("does not start like a SAS transport file"));
}

#[test]
fn a_library_header_cut_short_says_it_is_truncated() {
    let dir = tempfile::tempdir().unwrap();
    let bytes = bytes_of("numbers_v5.xpt");
    let input = write(dir.path(), "short.xpt", &bytes[..200]);
    assert!(refusal(&input).contains("the file is truncated"));
}

fn one_row() -> Vec<u8> {
    single(
        vec![numeric("x", 8)],
        vec![vec![0x4110_0000_0000_0000u64.to_be_bytes().to_vec()]],
    )
}

fn refusal_with(at: usize, replacement: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let mut bytes = one_row();
    bytes[at..at + replacement.len()].copy_from_slice(replacement);
    refusal(&write(dir.path(), "field.xpt", &bytes))
}

#[test]
fn the_file_the_header_field_refusals_damage_converts_untouched() {
    assert_eq!(csv_of(&one_row()), "x\n1.0\n");
}

#[test]
fn a_library_header_without_the_sas_tag_is_refused() {
    let message = refusal_with(80 + 16, b"OTHERLIB");
    assert!(
        message.contains("the library header is damaged"),
        "{message}"
    );
}

#[test]
fn a_member_header_record_not_ending_in_two_blanks_is_refused() {
    let message = refusal_with(240 + 78, b"00");
    assert!(
        message.contains("the member header is damaged"),
        "{message}"
    );
}

#[test]
fn a_member_descriptor_without_the_leading_sas_tag_is_refused() {
    let message = refusal_with(400, b"SPSS    ");
    assert!(
        message.contains("the member header is damaged"),
        "{message}"
    );
}

#[test]
fn a_member_descriptor_without_the_sasdata_tag_is_refused() {
    let message = refusal_with(400 + 16, b"SASVIEW ");
    assert!(
        message.contains("the member header is damaged"),
        "{message}"
    );
}

#[test]
fn a_namestr_header_record_without_its_zero_tail_is_refused() {
    let message = refusal_with(560 + 58, b"1");
    assert!(
        message.contains("the member header is damaged"),
        "{message}"
    );
}

#[test]
fn a_damaged_observation_header_record_is_refused() {
    let message = refusal_with(800 + 20, b"OBX");
    assert!(
        message.contains("the observation header is damaged"),
        "{message}"
    );
}

#[test]
fn big5_is_refused_for_a_transport_file_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let input = write(dir.path(), "big5.xpt", &one_row());
    let options = ConvertOptions {
        to: OutputFormat::Csv,
        csv: CsvOptions {
            encoding: Some(InputEncoding::Big5),
            ..Default::default()
        },
        ..Default::default()
    };
    let message = convert(&input, &dir.path().join("big5.csv"), &options, |_| {})
        .unwrap_err()
        .to_string();
    let expected = "the input encoding is Big5, which Iqleb does not apply to a transport file";
    assert!(message.contains(expected), "{message}");
}

#[test]
fn a_datetime_beyond_the_representable_range_is_refused_on_either_side() {
    let dir = tempfile::tempdir().unwrap();
    let variable = || Variable {
        format: "DATETIME",
        format_width: 20,
        ..numeric("when", 8)
    };
    let expected = "column 'when' is declared DATETIME20. but holds a value that is not a representable date or datetime";
    for ibm in [0x4B80_0000_0000_0000u64, 0xCB80_0000_0000_0000] {
        let bytes = single(vec![variable()], vec![vec![ibm.to_be_bytes().to_vec()]]);
        let message = refusal(&write(dir.path(), "far.xpt", &bytes));
        assert!(message.contains(expected), "{ibm:x} {message}");
    }
}
