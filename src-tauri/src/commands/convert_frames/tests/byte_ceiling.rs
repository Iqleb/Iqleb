use std::path::{Path, PathBuf};

use iqleb_core::OutputFormat;

use super::gif_of;
use crate::commands::convert_frames::plan_frames;
use crate::test_support::file_names;

const FRAMES: usize = 4;

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn stored_zlib(raw: &[u8]) -> Vec<u8> {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in raw {
        a = (a + u32::from(*byte)) % 65_521;
        b = (b + a) % 65_521;
    }
    let len = raw.len() as u16;
    let mut out = vec![0x78, 0x01, 0x01];
    out.extend(len.to_le_bytes());
    out.extend((!len).to_le_bytes());
    out.extend(raw);
    out.extend(((b << 16) | a).to_be_bytes());
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let body = [kind.as_slice(), data].concat();
    out.extend(&body);
    out.extend(crc32(&body).to_be_bytes());
}

fn apng_of(frames: usize) -> Vec<u8> {
    let (width, height) = (4u32, 4u32);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 0, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    let mut control = Vec::new();
    control.extend((frames as u32).to_be_bytes());
    control.extend(0u32.to_be_bytes());
    chunk(&mut out, b"acTL", &control);
    let raw = vec![0u8; (1 + width as usize) * height as usize];
    let data = stored_zlib(&raw);
    let mut sequence = 0u32;
    for index in 0..frames {
        let mut frame = Vec::new();
        frame.extend(sequence.to_be_bytes());
        frame.extend(width.to_be_bytes());
        frame.extend(height.to_be_bytes());
        frame.extend([0u8; 8]);
        frame.extend(1u16.to_be_bytes());
        frame.extend(10u16.to_be_bytes());
        frame.extend([0, 0]);
        chunk(&mut out, b"fcTL", &frame);
        sequence += 1;
        if index == 0 {
            chunk(&mut out, b"IDAT", &data);
        } else {
            let mut update = sequence.to_be_bytes().to_vec();
            update.extend(&data);
            chunk(&mut out, b"fdAT", &update);
            sequence += 1;
        }
    }
    chunk(&mut out, b"IEND", &[]);
    out
}

fn tiff_of(pages: usize) -> Vec<u8> {
    let (width, height) = (3u32, 2u32);
    let data = width * height;
    let table = 2 + 12 * 8 + 4;
    let mut out = b"II*\0\x08\0\0\0".to_vec();
    for index in 0..pages as u32 {
        let ifd = 8 + index * (table + data);
        let entries: [(u16, u16, u32); 8] = [
            (256, 4, width),
            (257, 4, height),
            (258, 3, 8),
            (262, 3, 1),
            (273, 4, ifd + table),
            (277, 3, 1),
            (278, 4, height),
            (279, 4, data),
        ];
        out.extend(8u16.to_le_bytes());
        for (tag, kind, value) in entries {
            out.extend(tag.to_le_bytes());
            out.extend(kind.to_le_bytes());
            out.extend(1u32.to_le_bytes());
            out.extend(value.to_le_bytes());
        }
        let next = if index + 1 == pages as u32 {
            0
        } else {
            ifd + table + data
        };
        out.extend(next.to_le_bytes());
        out.extend(std::iter::repeat_n(7u8, data as usize));
    }
    out
}

fn fixtures(dir: &Path) -> Vec<(PathBuf, &'static str)> {
    let files = [
        ("a.gif", gif_of(FRAMES), "frame"),
        ("a.png", apng_of(FRAMES), "frame"),
        ("a.tiff", tiff_of(FRAMES), "page"),
    ];
    files
        .into_iter()
        .map(|(name, bytes, unit)| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).expect("write fixture");
            (path, unit)
        })
        .collect()
}

fn with_ceiling<T>(ceiling: Option<u64>, run: impl FnOnce() -> T) -> T {
    const NAME: &str = "IQLEB_FANOUT_TEST_MAX_OUTPUT_BYTES";
    let _guard = crate::commands::FD_HEAVY_TESTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match ceiling {
        Some(ceiling) => std::env::set_var(NAME, ceiling.to_string()),
        None => std::env::remove_var(NAME),
    }
    let result = run();
    std::env::remove_var(NAME);
    result
}

fn planned_bytes(input: &Path) -> u64 {
    with_ceiling(Some(0), || {
        iqleb_core::check_fanout_bytes(input, OutputFormat::Bmp)
            .expect("layouts")
            .expect_err("a zero ceiling refuses")
            .bytes
    })
}

#[test]
fn every_multi_frame_format_is_refused_above_a_lowered_ceiling_before_any_output() {
    let dir = tempfile::tempdir().expect("temp dir");
    for (input, unit) in fixtures(dir.path()) {
        let error = with_ceiling(Some(100), || {
            plan_frames(&input, OutputFormat::Bmp, &Default::default())
        })
        .map(|planned| planned.len())
        .expect_err(&format!("{input:?} refused"));
        assert_eq!(error.kind, "fanout-over-ceiling", "{input:?}");
        assert_eq!(error.fields["count"], FRAMES.to_string());
        assert_eq!(error.fields["ceiling"], "100");
        assert_eq!(error.fields["unit"], "bytes");
        assert_eq!(error.fields["path"], input.display().to_string());
        assert!(error.fields["bytes"].parse::<u64>().unwrap() > 100);
        assert!(error.message.contains("that would write about"), "{unit}");
    }
    assert_eq!(file_names(dir.path()).len(), 3);
}

#[test]
fn the_refusal_sentence_is_the_one_the_command_line_prints() {
    let dir = tempfile::tempdir().expect("temp dir");
    let input = dir.path().join("a.gif");
    std::fs::write(&input, gif_of(FRAMES)).expect("write");
    let error = with_ceiling(Some(100), || {
        plan_frames(&input, OutputFormat::Bmp, &Default::default())
    })
    .map(|planned| planned.len())
    .expect_err(&format!("{input:?} refused"));
    let refusal = iqleb_core::FanoutBytesRefusal {
        bytes: planned_bytes(&input),
        ceiling: 100,
    };
    assert_eq!(
        error.message,
        iqleb_core::fanout_bytes_message(&input, FRAMES, iqleb_core::FanoutPart::Frame, &refusal)
    );
}

#[test]
fn a_total_exactly_at_the_ceiling_plans_every_frame_and_one_byte_less_is_refused() {
    let dir = tempfile::tempdir().expect("temp dir");
    for (input, _) in fixtures(dir.path()) {
        let exact = planned_bytes(&input);
        let planned = with_ceiling(Some(exact), || {
            plan_frames(&input, OutputFormat::Bmp, &Default::default())
        })
        .map(|planned| planned.len());
        assert_eq!(planned.expect("at the ceiling"), FRAMES, "{input:?}");
        let error = with_ceiling(Some(exact - 1), || {
            plan_frames(&input, OutputFormat::Bmp, &Default::default())
        })
        .map(|planned| planned.len())
        .expect_err("one byte over");
        assert_eq!(error.fields["ceiling"], (exact - 1).to_string());
    }
}

#[test]
fn the_default_ceiling_leaves_small_animations_planned_as_before() {
    let dir = tempfile::tempdir().expect("temp dir");
    for (input, _) in fixtures(dir.path()) {
        let planned = with_ceiling(None, || {
            plan_frames(&input, OutputFormat::Bmp, &Default::default())
        })
        .map(|planned| planned.len());
        assert_eq!(planned.expect("below the ceiling"), FRAMES, "{input:?}");
    }
}
