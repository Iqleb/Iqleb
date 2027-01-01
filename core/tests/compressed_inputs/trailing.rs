use super::support::*;
use crate::common;
use crate::common::options::options_for;
use common::inspect;
use std::path::{Path, PathBuf};

fn with_tail(dir: &Path, name: &str, member: Vec<u8>, tail: &[u8]) -> PathBuf {
    let mut bytes = member;
    bytes.extend_from_slice(tail);
    common::write_file(dir, name, bytes)
}

const CODECS: [(&str, Encoder); 2] = [("gz", gzip_bytes), ("bz2", bzip2_bytes)];

#[test]
fn zero_padding_after_the_last_gzip_or_bzip2_member_is_accepted() {
    let dir = tempfile::tempdir().unwrap();
    for (ext, encode) in CODECS {
        let plain = with_tail(
            dir.path(),
            &format!("plain.csv.{ext}"),
            encode(CSV.as_bytes()),
            b"",
        );
        let expected = to_jsonl(&plain, &format!("plain-{ext}.jsonl")).unwrap();
        for pad in [1usize, 512, 4096] {
            let name = format!("padded{pad}.csv.{ext}");
            let padded = with_tail(dir.path(), &name, encode(CSV.as_bytes()), &vec![0; pad]);
            let rows = to_jsonl(&padded, &format!("padded{pad}-{ext}.jsonl")).unwrap();
            assert_eq!(rows, expected, "{name}");
        }
    }
}

#[test]
fn non_zero_bytes_after_the_last_member_are_refused_with_their_offset() {
    let dir = tempfile::tempdir().unwrap();
    for (ext, encode) in CODECS {
        let member = encode(CSV.as_bytes());
        let end = member.len();
        for (label, tail) in [("junk", &b"junk"[..]), ("padjunk", &b"\0\0\0junk"[..])] {
            let name = format!("{label}.csv.{ext}");
            let path = with_tail(dir.path(), &name, member.clone(), tail);
            let err = to_jsonl(&path, &format!("{label}-{ext}.jsonl")).unwrap_err();
            let message = err.to_string();
            assert_eq!(err.kind(), "invalid-data", "{name}: {message}");
            assert!(
                message.contains("extra bytes after the end of the compressed data"),
                "{name}: {message}"
            );
            assert!(
                message.contains(&format!("starting at byte {end}")),
                "{name}: {message}"
            );
            assert!(!message.contains("Csv error"), "{name}: {message}");
            assert!(
                !message.contains("unexpected end of file"),
                "{name}: {message}"
            );
        }
    }
}

#[test]
fn a_truncated_stream_keeps_its_own_message() {
    let dir = tempfile::tempdir().unwrap();
    let gz = gzip_bytes(CSV.as_bytes());
    let truncated = with_tail(dir.path(), "cut.csv.gz", gz[..gz.len() - 5].to_vec(), b"");
    let junk = with_tail(dir.path(), "junk.csv.gz", gz.clone(), b"junk");
    let cut = to_jsonl(&truncated, "cut.jsonl").unwrap_err().to_string();
    let extra = to_jsonl(&junk, "junk.jsonl").unwrap_err().to_string();
    assert!(cut.contains("damaged or cut short"), "{cut}");
    assert!(!cut.contains("extra bytes"), "{cut}");
    assert_ne!(cut, extra);

    let mut second = gz.clone();
    second.extend_from_slice(&gz[..gz.len() - 5]);
    let second = common::write_file(dir.path(), "second.csv.gz", second);
    let message = to_jsonl(&second, "second.jsonl").unwrap_err().to_string();
    assert!(message.contains("damaged or cut short"), "{message}");
    assert!(!message.contains("extra bytes"), "{message}");
}

fn refused_as_trailing(path: &Path, name: &str, end: usize) {
    let err = to_jsonl(path, &format!("{name}.jsonl")).unwrap_err();
    let message = err.to_string();
    assert_eq!(err.kind(), "invalid-data", "{name}: {message}");
    assert!(
        message.contains(&format!(
            "the file has extra bytes after the end of the compressed data, starting at byte {end}"
        )),
        "{name}: {message}"
    );
    assert!(!message.contains("Csv error"), "{name}: {message}");
}

#[test]
fn a_tail_that_starts_with_the_lead_byte_but_has_no_member_header_is_trailing_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let tails: [(&str, &str, &[u8]); 10] = [
        ("gz", "lead", b"\x1fjunk"),
        ("gz", "lead-only", b"\x1f"),
        ("gz", "magic", b"\x1f\x8bjunk"),
        ("gz", "method", b"\x1f\x8b\x07\0\0\0\0\0\0\x03junk"),
        ("gz", "short", b"\x1f\x8b\x08"),
        (
            "gz",
            "text",
            b"\x1f\x8b\x08\x08\0\0\0\0\0\x03name-without-end",
        ),
        ("bz2", "lead", b"Bjunk"),
        ("bz2", "text", b"Bye"),
        ("bz2", "level", b"BZh0\x31\x41\x59\x26\x53\x59"),
        ("bz2", "magic", b"BZh9junkjunk"),
    ];
    for (ext, label, tail) in tails {
        let encode = CODECS.iter().find(|(e, _)| *e == ext).unwrap().1;
        let member = encode(CSV.as_bytes());
        let end = member.len();
        let name = format!("{label}.csv.{ext}");
        let path = with_tail(dir.path(), &name, member, tail);
        refused_as_trailing(&path, &format!("{label}-{ext}"), end);
    }
}

#[test]
fn trailing_bytes_after_the_last_of_several_members_name_the_end_of_that_member() {
    let dir = tempfile::tempdir().unwrap();
    for (ext, encode) in CODECS {
        let mut bytes = encode(b"id,name\n1,Amina\n");
        bytes.extend(encode(b"2,Omar\n"));
        bytes.extend(encode(b"3,Sara\n"));
        let end = bytes.len();
        bytes.extend_from_slice(if ext == "gz" {
            b"\x1f\x8bjunk"
        } else {
            b"BZh9junk"
        });
        let path = common::write_file(dir.path(), &format!("three.csv.{ext}"), bytes);
        refused_as_trailing(&path, &format!("three-{ext}"), end);
    }
}

#[test]
fn a_second_member_with_a_decodable_header_that_is_cut_short_stays_truncated() {
    let dir = tempfile::tempdir().unwrap();
    for (ext, encode) in CODECS {
        let first = encode(b"id,name\n1,Amina\n");
        let second = encode(b"2,Omar\n3,Sara\n");
        let mut bytes = first.clone();
        bytes.extend_from_slice(&second[..second.len() - 5]);
        let path = common::write_file(dir.path(), &format!("cut2.csv.{ext}"), bytes);
        let message = to_jsonl(&path, &format!("cut2-{ext}.jsonl"))
            .unwrap_err()
            .to_string();
        assert!(!message.contains("extra bytes"), "{ext}: {message}");
        assert!(message.contains("damaged or cut short"), "{ext}: {message}");
    }
}

#[test]
fn multi_member_streams_still_concatenate() {
    let dir = tempfile::tempdir().unwrap();
    for (ext, encode) in CODECS {
        let mut bytes = encode(b"id,name\n1,Amina\n");
        bytes.extend(encode(b"2,Omar\n"));
        bytes.extend(vec![0; 64]);
        let path = common::write_file(dir.path(), &format!("multi.csv.{ext}"), bytes);
        let rows = to_jsonl(&path, &format!("multi-{ext}.jsonl")).unwrap();
        assert_eq!(rows.lines().count(), 2, "{ext}: {rows}");
    }
}

#[test]
fn padded_json_and_jsonl_inputs_convert_and_junk_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let json = br#"[{"a":1},{"a":2}]"#;
    let jsonl = b"{\"a\":1}\n{\"a\":2}\n";
    for (name, content, encode) in [
        ("rows.json.gz", &json[..], gzip_bytes as Encoder),
        ("rows.jsonl.bz2", &jsonl[..], bzip2_bytes),
    ] {
        let padded = with_tail(dir.path(), &format!("p-{name}"), encode(content), &[0; 512]);
        let opts = options_for(iqleb_core::OutputFormat::Csv);
        let out = dir.path().join(format!("{name}.csv"));
        iqleb_core::convert(&padded, &out, &opts, |_| {}).unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap().lines().count(), 3);

        let junk = with_tail(dir.path(), &format!("j-{name}"), encode(content), b"junk");
        let out = dir.path().join(format!("junk-{name}.csv"));
        let message = iqleb_core::convert(&junk, &out, &opts, |_| {})
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("extra bytes after the end of the compressed data"),
            "{message}"
        );
    }
}

#[test]
fn inspect_accepts_padding_and_names_trailing_bytes() {
    let dir = tempfile::tempdir().unwrap();
    for (ext, encode) in CODECS {
        let padded = with_tail(
            dir.path(),
            &format!("p.csv.{ext}"),
            encode(CSV.as_bytes()),
            &[0; 512],
        );
        assert_eq!(inspect(&padded).format.to_string(), "CSV");
        let junk = with_tail(
            dir.path(),
            &format!("j.csv.{ext}"),
            encode(CSV.as_bytes()),
            b"junk",
        );
        let message = iqleb_core::inspect(&junk, None).unwrap_err().to_string();
        assert!(
            message.contains("extra bytes after the end of the compressed data"),
            "{message}"
        );
    }
}

#[test]
fn a_huge_zero_tail_is_skipped_in_bounded_time() {
    let dir = tempfile::tempdir().unwrap();
    let path = with_tail(dir.path(), "tail.csv.gz", gzip_bytes(CSV.as_bytes()), b"");
    let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    let member = file.metadata().unwrap().len();
    file.set_len(member + (1 << 28)).unwrap();
    let started = std::time::Instant::now();
    let rows = to_jsonl(&path, "tail.jsonl").unwrap();
    assert_eq!(rows.lines().count(), 3);
    assert!(started.elapsed() < std::time::Duration::from_secs(180));
}
