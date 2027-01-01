use super::decompress::{cap_expansion, LimitedReader};
use super::*;
use std::io::Cursor;
use std::io::Read;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

fn unrelated(path: &str) -> IqlebError {
    IqlebError::EmptyInput {
        path: path.into(),
        detail: Detail::None,
    }
}

#[test]
fn limited_reader_passes_up_to_the_ceiling_then_fails() {
    let trip = guard::ExpansionTrip::default();
    let mut reader = LimitedReader {
        inner: Cursor::new(vec![b'x'; 32]),
        decoded: 0,
        limit: 16,
        path: PathBuf::from("bomb.csv.gz"),
        trip: trip.clone(),
    };

    let mut buf = [0u8; 16];
    assert_eq!(reader.read(&mut buf).unwrap(), 16);
    assert_eq!(&buf, &[b'x'; 16]);

    let err = reader.read(&mut buf).expect_err("past the ceiling");
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(
        trip.promote(unrelated("bomb.csv.gz")).kind(),
        "decompression-bomb"
    );
}

#[test]
fn limited_reader_leaves_an_ordinary_stream_alone() {
    let trip = guard::ExpansionTrip::default();
    let mut reader = LimitedReader {
        inner: Cursor::new(b"id,name\n1,Amina\n".to_vec()),
        decoded: 0,
        limit: guard::expansion_ceiling(64),
        path: PathBuf::from("small.csv.gz"),
        trip: trip.clone(),
    };
    let mut text = String::new();
    reader.read_to_string(&mut text).unwrap();
    assert_eq!(text, "id,name\n1,Amina\n");

    assert_eq!(
        trip.promote(unrelated("small.csv.gz")).kind(),
        "empty-input"
    );
}

#[test]
fn a_plain_input_carries_no_ceiling() {
    let trip = guard::ExpansionTrip::default();
    let mut reader = cap_expansion(
        Path::new("plain.csv"),
        1,
        Box::new(Cursor::new(vec![b'x'; 8192])),
        trip.clone(),
    );
    let mut sunk = Vec::new();
    reader.read_to_end(&mut sunk).unwrap();
    assert_eq!(sunk.len(), 8192, "far past what a 1-byte ratio would allow");
    assert!(!trip.tripped());
    assert_eq!(trip.promote(unrelated("plain.csv")).kind(), "empty-input");
}

#[test]
fn the_ceiling_does_not_disturb_byte_progress() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data.csv.gz");
    let csv = "id,name\n".to_string() + &"1,Amina\n".repeat(10_000);
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(csv.as_bytes()).unwrap();
    std::fs::write(&path, enc.finish().unwrap()).unwrap();
    let on_disk = std::fs::metadata(&path).unwrap().len();

    let (mut input, count) = open_after_bom_counted(&path).unwrap();
    let mut decoded = String::new();
    input.reader.read_to_string(&mut decoded).unwrap();

    assert_eq!(decoded.len(), csv.len());
    assert!(decoded.len() as u64 > on_disk, "the fixture must compress");
    assert_eq!(count.load(Ordering::Relaxed), on_disk);
}

#[test]
fn no_tail_makes_the_binary_signature_check_panic() {
    let alphabet = [0x00u8, 0x08, 0xFF, b'O', b'R', b'C', b'P', b'A', b'1'];
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    for magic in [&b"PAR1\x15"[..], &b"ORC\x0b"[..]] {
        for len in 1..=300usize {
            let mut tails: Vec<Vec<u8>> = alphabet.iter().map(|&b| vec![b; len]).collect();
            for _ in 0..200 {
                tails.push(
                    (0..len)
                        .map(|_| {
                            state = state
                                .wrapping_mul(6_364_136_223_846_793_005)
                                .wrapping_add(1_442_695_040_888_963_407);
                            alphabet[(state >> 33) as usize % alphabet.len()]
                        })
                        .collect(),
                );
            }
            for last in 0..=255u8 {
                let mut tail = vec![0u8; len];
                tail[len - 1] = last;
                if len > usize::from(last) + 1 {
                    tail[len - 1 - usize::from(last)] = 0x08;
                }
                tails.push(tail);
            }
            for tail in tails {
                let size = tail.len() as u64 + 8;
                encoding::detect_binary_format(magic, || (tail.clone(), size));
            }
        }
    }
}

#[test]
fn formats_that_convert_through_another_path_are_refused_as_ours() {
    let dir = tempfile::tempdir().unwrap();
    for (format, name) in [
        (InputFormat::Docx, "a.docx"),
        (InputFormat::Wav, "a.wav"),
        (InputFormat::Srt, "a.srt"),
        (InputFormat::Zip, "a.zip"),
        (InputFormat::Mp4, "a.mp4"),
        (InputFormat::Ttf, "a.ttf"),
        (InputFormat::Pptx, "a.pptx"),
        (InputFormat::Fwf, "a.fwf"),
    ] {
        let path = dir.path().join(name);
        std::fs::write(&path, b"x\n").unwrap();
        let error = open(
            &path,
            format,
            None,
            &CsvOptions::default(),
            &[],
            SchemaScope::Sample,
            &ConversionCancellation::new(),
        )
        .err()
        .unwrap_or_else(|| panic!("{name} must be refused"));
        assert!(
            error
                .fields()
                .contains(&("detailTag", "not-read-as-table".to_string())),
            "{name}: {error}"
        );
    }
}
