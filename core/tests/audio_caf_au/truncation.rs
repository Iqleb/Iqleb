use iqleb_core::OutputFormat;

use super::inputs::*;
use super::support::*;
use crate::common::parallel;

const HEADER_BYTES: usize = 128;
const FILES: [Reader; 6] = [
    Reader::AuPcm,
    Reader::AuMuLaw,
    Reader::CafPcm,
    Reader::CafAlac,
    Reader::CafFlac,
    Reader::CafMp3,
];

#[test]
fn a_file_cut_inside_its_header_is_refused_by_every_writer_and_leaves_nothing() {
    parallel::for_each(&FILES, |&reader| {
        let file = input(reader, 400);
        for cut in 0..HEADER_BYTES.min(file.len()) {
            for to in WRITERS {
                assert_refused(
                    &convert_bytes(&file[..cut], reader.extension(), to),
                    reader.extension(),
                );
            }
        }
    });
}

#[test]
fn a_file_cut_anywhere_is_refused_when_its_sizes_are_known() {
    for reader in FILES {
        let file = input(reader, 400);
        for cut in (HEADER_BYTES..file.len()).step_by(7) {
            assert_refused(
                &convert_bytes(&file[..cut], reader.extension(), OutputFormat::Wav),
                reader.extension(),
            );
        }
    }
}

fn unknown_au() -> (Vec<u8>, usize) {
    let mut file = input(Reader::AuPcm, 100);
    file[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
    (file, 24)
}

fn unknown_caf() -> (Vec<u8>, usize) {
    let mut file = input(Reader::CafPcm, 100);
    let at = file.windows(4).position(|w| w == b"data").unwrap() + 4;
    file[at..at + 8].copy_from_slice(&(-1_i64).to_be_bytes());
    (file, at + 8 + 4)
}

#[test]
fn an_unknown_size_file_cut_anywhere_keeps_exactly_the_whole_frames_it_has() {
    for ((file, start), extension_in) in [(unknown_au(), "au"), (unknown_caf(), "caf")] {
        for cut in 0..file.len() {
            let outcome = convert_bytes(&file[..cut], extension_in, OutputFormat::Wav);
            let frames = cut.saturating_sub(start) / 4;
            if frames == 0 {
                assert_refused(&outcome, extension_in);
                continue;
            }
            assert_converted_or_refused(&outcome, extension_in, OutputFormat::Wav);
            let wav = parse_wav(outcome.output.as_ref().expect("the file converts"));
            assert_eq!(wav.data.len(), frames * 4, "{extension_in} cut at {cut}");
        }
    }
}

#[test]
fn a_flipped_byte_in_any_header_converts_or_refuses_cleanly_to_every_writer() {
    let files = FILES.map(|reader| (reader, input(reader, 200)));
    let positions = |(_, file): &(Reader, Vec<u8>)| 0..HEADER_BYTES.min(file.len());
    parallel::for_each_position(&files, positions, |(reader, file), piece| {
        for &at in piece {
            for mask in [0x01, 0x10, 0x80, 0xFF] {
                let mut damaged = file.clone();
                damaged[at] ^= mask;
                for to in WRITERS {
                    assert_converted_or_refused(
                        &convert_bytes(&damaged, reader.extension(), to),
                        reader.extension(),
                        to,
                    );
                }
            }
        }
    });
}
