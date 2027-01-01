use std::io::{BufReader, Cursor};

use super::*;

fn blocks(text: &[u8], rows: usize, bytes: usize) -> Vec<Vec<u8>> {
    let reader = BufReader::with_capacity(3, Cursor::new(text));
    let mut blocks = Blocks::of_rows(reader, rows, bytes);
    std::iter::from_fn(|| blocks.next().unwrap()).collect()
}

#[test]
fn blocks_end_at_a_line_and_join_to_the_input() {
    let text = b"one\ntwo\r\n\nthree\nlast";
    for rows in 1..7 {
        for bytes in 1..30 {
            let blocks = blocks(text, rows, bytes);
            assert_eq!(blocks.concat(), text, "{rows} rows, {bytes} bytes");
            let (last, whole) = blocks.split_last().unwrap();
            assert!(whole.iter().all(|block| block.ends_with(b"\n")));
            assert!(!last.is_empty());
        }
    }
}

#[test]
fn a_block_stops_at_either_limit() {
    let lines = |blocks: Vec<Vec<u8>>| -> Vec<usize> {
        blocks
            .iter()
            .map(|block| block.iter().filter(|&&byte| byte == b'\n').count())
            .collect()
    };
    let text = b"aa\nbb\ncc\ndd\nee\n";
    assert_eq!(lines(blocks(text, 2, usize::MAX)), [2, 2, 1]);
    assert_eq!(lines(blocks(text, 100, 5)), [2, 2, 1]);
    assert_eq!(lines(blocks(text, 100, 6)), [3, 2]);
    assert_eq!(blocks(b"", 1, 1), Vec::<Vec<u8>>::new());
}

#[test]
fn a_line_over_the_record_limit_is_an_error_before_it_is_held_whole() {
    let endless = BufReader::new(std::io::repeat(b'x'));
    let mut blocks = Blocks::of_rows(endless, 10, 1024);
    assert!(blocks.next().is_err());
    assert!(blocks.held.len() <= MAX_JSON_RECORD_BYTES + 2 * READ_BYTES);
}

#[test]
fn blocks_of_members_join_to_the_input_and_end_after_a_record() {
    let lines = |ending: &str| -> String {
        (0..60_000)
            .map(|n| match n % 3 {
                0 => format!("{{\"n\":{n}}},{ending}"),
                1 => "{\n".to_owned(),
                _ => "\"x\":1}\n".to_owned(),
            })
            .collect()
    };
    let one_line: String = (0..60_000).map(|n| format!("{{\"n\":{n}}},")).collect();
    for (text, end) in [
        (lines("\n"), "},\n"),
        (lines("\r\n"), "},\r\n"),
        (one_line, "},"),
    ] {
        let mut blocks = Blocks::of_members(Cursor::new(&text), 100_000, 1000);
        let blocks: Vec<Vec<u8>> = std::iter::from_fn(|| blocks.next().unwrap()).collect();
        assert_eq!(blocks.concat(), text.as_bytes());
        let (_, whole) = blocks.split_last().unwrap();
        assert!(whole.len() >= 2, "{end:?}");
        for block in whole {
            assert!(block.ends_with(end.as_bytes()), "{end:?}");
            assert!(block.len() <= 100_000 + READ_BYTES);
        }
    }
}

#[test]
fn an_end_split_between_two_reads_is_found() {
    for text in ["{\"n\":1},{\"n\":2}", "{\"n\":1},\r\n{\"n\":2}"] {
        for cut in 1..text.len() {
            let (before, after) = text.split_at(cut);
            let pad = " ".repeat(READ_BYTES - before.len());
            let text = [&pad, before, after].concat();
            let mut blocks = Blocks::of_members(Cursor::new(text), READ_BYTES, 1000);
            let first = String::from_utf8(blocks.next().unwrap().unwrap()).unwrap();
            assert!(first.trim_end().ends_with("},"), "{before:?}|{after:?}");
        }
    }
}

#[test]
fn members_without_an_end_are_an_error_or_one_last_block() {
    let mut short = Blocks::of_members(Cursor::new(b"[1,\n2]"), 1, 1000);
    assert_eq!(short.next().unwrap().unwrap(), b"[1,\n2]");
    assert!(short.next().unwrap().is_none());
    let endless = BufReader::new(std::io::repeat(b'x'));
    let mut blocks = Blocks::of_members(endless, 1024, 1024);
    assert!(blocks.next().is_err());
    assert!(blocks.next().unwrap().is_none());
}
