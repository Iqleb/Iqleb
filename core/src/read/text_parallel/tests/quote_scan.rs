use super::support::*;
use super::*;

#[test]
fn quote_aware_scan_skips_a_newline_inside_a_quoted_field() {
    let content = b"a,b\n1,\"multi\nline\"\n2,three\n";
    let target = content.iter().position(|&b| b == b'l').unwrap() as u64;
    let ends = ends(content, &[target], Some(b','), 0).unwrap();
    assert_eq!(ends.len(), 1);
    let (boundary, records) = ends[0];
    assert_eq!(&content[..boundary as usize], b"a,b\n1,\"multi\nline\"\n");
    assert_eq!(records, 2);
}

#[test]
fn quote_oblivious_scan_treats_every_newline_as_a_boundary() {
    let content = b"line one\nline two\nline three\n";
    let target = content.iter().position(|&b| b == b'w').unwrap() as u64;
    let second_newline = content
        .iter()
        .enumerate()
        .filter(|(_, &b)| b == b'\n')
        .nth(1)
        .unwrap()
        .0 as u64;
    let ends = ends(content, &[target], None, 0).unwrap();
    assert_eq!(ends, vec![(second_newline + 1, 2)]);
}

#[test]
fn a_stray_non_leading_quote_does_not_open_quoting() {
    let content = b"id,note\n1,say hi\" ok\n2,\"multi\nline\"\n3,three\n";
    let targets = [1u64, 9, 22, 37];
    let ends = ends(content, &targets, Some(b','), 0).unwrap();
    assert_eq!(ends, vec![(8, 1), (21, 2), (36, 3), (44, 4)]);
}

#[test]
fn crlf_boundaries_count_each_record_once_and_skip_blank_lines() {
    let content = b"a,b\r\n1,2\r\n\r\n3,4\r\n5,6\r\n";
    let ends = ends(content, &[1, 6, 12, 18], Some(b','), 0).unwrap();
    assert_eq!(ends, vec![(4, 1), (9, 2), (16, 3), (21, 4)]);
}

#[test]
fn an_unterminated_quote_yields_no_plan() {
    let content = b"a,b\n1,\"unterminated";
    assert!(ends(content, &[5], Some(b','), 0).is_none());
}

#[test]
fn adjacent_targets_in_one_gap_collapse_to_the_same_boundary() {
    let content = b"a\nb\nc\nd\n";
    let ends = ends(content, &[0, 1], Some(b','), 0).unwrap();
    assert_eq!(ends, vec![(2, 1), (2, 1)]);
}

#[test]
fn csv_boundaries_skip_only_empty_records_and_preserve_multiline_quotes() {
    for delimiter in *b",\t|;" {
        for header in [
            "id,name\n",
            "\"first\ncolumn\",name\n",
            "\"first\r\n\"\"column\"\"\",name\r",
            " ,name\n",
            "\"\",name\n",
            ",\n",
        ] {
            let header = header.replace(',', &char::from(delimiter).to_string());
            let prefix = format!("\u{feff}\r\n\n\r{header}");
            let content = format!("{prefix}\n1{}value\n", char::from(delimiter));
            let ends = ends(content.as_bytes(), &[1], Some(delimiter), 3).unwrap();
            assert_eq!(ends, [(prefix.len() as u64, 1)], "{content:?}");
        }
    }
}

#[test]
fn csv_header_quoting_survives_scan_buffer_edges() {
    for padding in [
        SCAN_BUFFER_BYTES - 2,
        SCAN_BUFFER_BYTES - 1,
        SCAN_BUFFER_BYTES,
    ] {
        let prefix = format!("\"{}\"\"first\ncolumn\",name\n", "x".repeat(padding));
        let content = format!("{prefix}1,value\n");
        assert_eq!(
            ends(content.as_bytes(), &[1], Some(b','), 0).unwrap(),
            [(prefix.len() as u64, 1)]
        );
    }
    let prefix = format!("{}\"\n", " ".repeat(SCAN_BUFFER_BYTES));
    let content = format!("{prefix}value\n");
    assert_eq!(
        ends(content.as_bytes(), &[1], Some(b','), 0).unwrap(),
        [(prefix.len() as u64, 1)]
    );
}

#[test]
fn csv_scan_declines_empty_or_unterminated_headers() {
    for content in ["\u{feff}\r\n\n\r", "\u{feff}\n\"first\ncolumn,name\n"] {
        assert!(ends(content.as_bytes(), &[1], Some(b','), 3).is_none());
    }
}
