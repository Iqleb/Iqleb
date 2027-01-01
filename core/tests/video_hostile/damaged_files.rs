use std::io::Write;

use iqleb_core::video::{open_demuxer, Container, Demuxer, VideoLimits};

use super::support::*;
use crate::common::cut_file::assert_cut_is_seen;
use crate::common::parallel;

#[test]
fn every_prefix_of_every_fixture_reads_clean_and_never_more_than_the_whole() {
    let positions = |name: &&str| 0..parallel::file_len(&fixture(name));
    parallel::for_each_position(&FIXTURES, positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let extension = extension_of(name);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("in.{extension}"));
        std::fs::write(&path, &bytes).unwrap();
        let whole = count_packets(&path).unwrap().0;
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        for &cut in piece.iter().rev() {
            file.set_len(cut as u64).unwrap();
            let count = count_packets(&path).map(|(count, _)| count);
            let seen = match count {
                Ok(0) => convert_bytes(&bytes[..cut], extension, Container::Mkv)
                    .result
                    .is_err(),
                _ => count.is_err(),
            };
            assert_cut_is_seen(extension, &bytes, cut, seen);
            let count = count.unwrap_or(0);
            assert!(
                count <= whole,
                "{name}: {count} packets from a prefix of {whole}"
            );
        }
    });
}

#[test]
fn every_prefix_that_converts_leaves_only_the_input_and_the_output() {
    let positions = |name: &&str| (0..parallel::file_len(&fixture(name))).step_by(97);
    parallel::for_each_position(&FIXTURES, positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let extension = extension_of(name);
        for &cut in piece {
            for target in [Container::Mkv, Container::Mp4] {
                let outcome = convert_bytes(&bytes[..cut], extension, target);
                assert_cut_outcome(&outcome, name, &bytes, cut);
            }
        }
    });
}

#[test]
fn a_byte_flipped_anywhere_is_clean_in_every_fixture() {
    let positions = |name: &&str| 0..parallel::file_len(&fixture(name));
    parallel::for_each_position(&FIXTURES, positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let extension = extension_of(name);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("in.{extension}"));
        for &at in piece {
            let mut damaged = bytes.clone();
            damaged[at] ^= 0xFF;
            std::fs::File::create(&path)
                .unwrap()
                .write_all(&damaged)
                .unwrap();
            if let Ok(mut demuxer) = open_demuxer(&path, &VideoLimits::default()) {
                while let Ok(Some(_)) = demuxer.next_packet() {}
            }
        }
    });
}

#[test]
fn a_flipped_byte_converts_or_is_refused_cleanly_through_every_route() {
    let positions = |name: &&str| (0..parallel::file_len(&fixture(name))).step_by(23);
    parallel::for_each_position(&FIXTURES, positions, |name, piece| {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let extension = extension_of(name);
        for &at in piece {
            for mask in [0x01, 0x80] {
                let mut damaged = bytes.clone();
                damaged[at] ^= mask;
                for target in [Container::Mkv, Container::Mp4] {
                    let outcome = convert_bytes(&damaged, extension, target);
                    assert_clean_outcome(&outcome, &format!("{name} byte {at} mask {mask:#x}"));
                }
            }
        }
    });
}

#[test]
fn an_empty_file_and_a_file_of_noise_are_refused() {
    for bytes in [
        vec![],
        vec![0],
        vec![0xFF; 4096],
        vec![0; 4096],
        b"RIFF".to_vec(),
    ] {
        for extension in ["mp4", "mkv"] {
            let outcome = convert_bytes(&bytes, extension, Container::Mkv);
            let error = outcome.result.as_ref().expect_err("noise converted");
            assert!(is_clean(error), "{} / {error}", error.kind());
        }
    }
}
