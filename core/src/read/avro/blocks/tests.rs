use super::{
    payload_decodes_empty, yields_nothing, zstd_frames_are_empty, Codec, EmptyBlockWindow,
    MAX_EMPTY_BLOCK_BYTES,
};
use std::cell::Cell;
use std::io::{self, Read, Write};

struct Counting<'a> {
    requested: &'a Cell<usize>,
    produced: &'a Cell<usize>,
}

impl Read for Counting<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.requested.set(self.requested.get() + buffer.len());
        self.produced.set(self.produced.get() + buffer.len());
        buffer.fill(0);
        Ok(buffer.len())
    }
}

fn frame(
    descriptor: u8,
    window: Option<u8>,
    content: &[u8],
    blocks: &[u8],
    tail: &[u8],
) -> Vec<u8> {
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd, descriptor];
    out.extend(window);
    out.extend(content);
    out.extend(blocks);
    out.extend(tail);
    out
}

const EMPTY_LAST_RAW_BLOCK: [u8; 3] = [0x01, 0x00, 0x00];

fn windowed(window: u8) -> Vec<u8> {
    frame(0x00, Some(window), &[], &EMPTY_LAST_RAW_BLOCK, &[])
}

fn declared(payload: &[u8]) -> Result<bool, u64> {
    zstd_frames_are_empty(payload).map_err(|window| window.0)
}

#[test]
fn the_output_check_asks_the_decoder_for_one_byte_at_most() {
    let requested = Cell::new(0);
    let produced = Cell::new(0);
    let decoder = Counting {
        requested: &requested,
        produced: &produced,
    };
    assert!(!yields_nothing(decoder));
    assert!(requested.get() <= 1, "{}", requested.get());
    assert_eq!(produced.get(), requested.get());
}

#[test]
fn an_empty_decoder_is_asked_for_one_byte_at_most() {
    let requested = Cell::new(0);
    struct Dry<'a>(&'a Cell<usize>);
    impl Read for Dry<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.0.set(self.0.get() + buffer.len());
            Ok(0)
        }
    }
    assert!(yields_nothing(Dry(&requested)));
    assert!(requested.get() <= 1);
}

#[test]
fn a_failing_decoder_does_not_count_as_empty() {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::ErrorKind::InvalidData.into())
        }
    }
    assert!(!yields_nothing(Broken));
}

#[test]
fn deflate_and_zstandard_payloads_that_expand_are_not_empty_and_stay_bounded() {
    let zeros = vec![0u8; 8 * 1024 * 1024];
    let mut deflate = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    deflate.write_all(&zeros).unwrap();
    let deflate = deflate.finish().unwrap();
    let zstandard = zstd::encode_all(zeros.as_slice(), 19).unwrap();
    assert!(!payload_decodes_empty(Codec::Deflate, &deflate).unwrap());
    assert!(!payload_decodes_empty(Codec::Zstandard, &zstandard).unwrap());
}

#[test]
fn empty_payloads_decode_as_empty_for_every_codec() {
    let deflate = {
        let encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.finish().unwrap()
    };
    let snappy = [0, 0, 0, 0, 0];
    assert!(payload_decodes_empty(Codec::Null, &[]).unwrap());
    assert!(payload_decodes_empty(Codec::Deflate, &deflate).unwrap());
    assert!(payload_decodes_empty(Codec::Snappy, &snappy).unwrap());
    assert!(
        payload_decodes_empty(Codec::Zstandard, &zstd::encode_all(&[][..], 0).unwrap()).unwrap()
    );
    assert!(payload_decodes_empty(Codec::Other, &[1]).unwrap());
}

#[test]
fn a_frame_at_the_block_budget_is_accepted_and_one_step_above_is_refused() {
    assert_eq!(MAX_EMPTY_BLOCK_BYTES, 1 << 26);
    assert_eq!(declared(&windowed(16 << 3)), Ok(true));
    assert_eq!(declared(&windowed(16 << 3 | 1)), Err((1 << 26) + (1 << 23)));
    assert_eq!(declared(&windowed(17 << 3)), Err(1 << 27));
    assert_eq!(
        declared(&windowed(31 << 3 | 7)),
        Err((1 << 41) + (1 << 38) * 7)
    );
}

#[test]
fn a_frame_below_the_block_budget_is_accepted() {
    assert_eq!(declared(&windowed(0)), Ok(true));
    assert_eq!(declared(&windowed(15 << 3 | 7)), Ok(true));
}

#[test]
fn a_single_segment_frame_is_sized_by_its_content() {
    let empty = frame(0x20, None, &[0], &EMPTY_LAST_RAW_BLOCK, &[]);
    assert_eq!(declared(&empty), Ok(true));
    let one = frame(0x20, None, &[1], &EMPTY_LAST_RAW_BLOCK, &[]);
    assert_eq!(declared(&one), Ok(false));
}

#[test]
fn a_declared_content_size_is_empty_only_when_zero() {
    for (flag, width) in [(0x80u8, 4usize), (0xc0, 8)] {
        let zero = frame(
            flag | 0x20,
            None,
            &vec![0; width],
            &EMPTY_LAST_RAW_BLOCK,
            &[],
        );
        assert_eq!(declared(&zero), Ok(true), "{width}");
        let mut size = vec![0; width];
        size[width - 1] = 1;
        let large = frame(flag | 0x20, None, &size, &EMPTY_LAST_RAW_BLOCK, &[]);
        assert_eq!(declared(&large), Ok(false), "{width}");
    }
    let padded = [[0u8; 6].as_slice(), &EMPTY_LAST_RAW_BLOCK].concat();
    let two_byte = frame(0x60, None, &[0, 0], &padded, &[]);
    assert_eq!(declared(&two_byte), Ok(false));
}

#[test]
fn content_is_checked_before_the_memory_it_implies() {
    let content = [0xff; 8];
    let frame = frame(0xe0, None, &content, &EMPTY_LAST_RAW_BLOCK, &[]);
    assert_eq!(declared(&frame), Ok(false));
}

#[test]
fn a_dictionary_id_is_skipped_before_the_content_size() {
    for (bits, width) in [(1u8, 1usize), (2, 2), (3, 4)] {
        let mut fields = vec![7; width];
        fields.push(0);
        let payload = frame(0x20 | bits, None, &fields, &EMPTY_LAST_RAW_BLOCK, &[]);
        assert_eq!(declared(&payload), Ok(true), "{width}");
    }
}

#[test]
fn every_frame_of_the_payload_is_checked() {
    let mut payload = windowed(0);
    payload.extend(windowed(17 << 3));
    assert_eq!(declared(&payload), Err(1 << 27));
    let mut fine = windowed(0);
    fine.extend(windowed(16 << 3));
    assert_eq!(declared(&fine), Ok(true));
}

#[test]
fn skippable_frames_are_empty_and_a_cut_one_is_not() {
    let mut skippable = vec![0x55, 0x2a, 0x4d, 0x18, 3, 0, 0, 0, 9, 9, 9];
    assert_eq!(declared(&skippable), Ok(true));
    skippable.pop();
    assert_eq!(declared(&skippable), Ok(false));
}

#[test]
fn a_malformed_frame_is_not_empty() {
    assert_eq!(declared(&[0x28, 0xb5, 0x2f]), Ok(false));
    assert_eq!(declared(&[0, 0, 0, 0]), Ok(false));
    let mut wrong_magic = windowed(0);
    wrong_magic[3] = 0xfe;
    assert_eq!(declared(&wrong_magic), Ok(false));
    assert_eq!(declared(&windowed(0)[..6]), Ok(false));
    assert_eq!(
        declared(&frame(0x00, Some(0), &[], &[0x06, 0, 0], &[])),
        Ok(false)
    );
    assert_eq!(
        declared(&frame(0x00, Some(0), &[], &[0x00, 0, 0], &[])),
        Ok(false)
    );
    assert_eq!(declared(&frame(0x00, Some(0), &[], &[], &[])), Ok(false));
}

#[test]
fn trailing_bytes_after_the_last_block_are_a_second_frame() {
    let mut payload = windowed(0);
    payload.push(0);
    assert_eq!(declared(&payload), Ok(false));
}

#[test]
fn rle_and_compressed_blocks_are_stepped_over_and_a_checksum_is_skipped() {
    let rle_then_last = [0x02, 0x00, 0x00, 0xaa, 0x01, 0x00, 0x00];
    let raw_then_last = [0x08, 0x00, 0x00, 0xaa, 0x01, 0x00, 0x00];
    assert_eq!(
        declared(&frame(0x00, Some(0), &[], &raw_then_last, &[])),
        Ok(true)
    );
    assert_eq!(
        declared(&frame(0x00, Some(0), &[], &rle_then_last, &[])),
        Ok(true)
    );
    let compressed = [0x01 | 2 << 1 | 2 << 3, 0x00, 0x00, 0xaa, 0xbb];
    assert_eq!(
        declared(&frame(0x00, Some(0), &[], &compressed, &[])),
        Ok(true)
    );
    let checksummed = frame(0x04, Some(0), &[], &EMPTY_LAST_RAW_BLOCK, &[1, 2, 3, 4]);
    assert_eq!(declared(&checksummed), Ok(true));
    let cut = frame(0x04, Some(0), &[], &EMPTY_LAST_RAW_BLOCK, &[1, 2, 3]);
    assert_eq!(declared(&cut), Ok(false));
}

#[test]
fn the_memory_refusal_names_the_declared_bytes() {
    assert!(EmptyBlockWindow(5).to_string().contains("5 byte"));
}

#[test]
fn a_frame_the_encoder_writes_with_content_is_not_empty() {
    let mut encoder = zstd::Encoder::new(Vec::new(), 19).unwrap();
    encoder.window_log(27).unwrap();
    encoder.set_pledged_src_size(Some(1 << 20)).unwrap();
    encoder.write_all(&vec![0u8; 1 << 20]).unwrap();
    let payload = encoder.finish().unwrap();
    assert!(!payload_decodes_empty(Codec::Zstandard, &payload).unwrap());
}

#[test]
fn a_snappy_payload_declaring_any_length_is_not_empty() {
    assert!(!payload_decodes_empty(Codec::Snappy, &[1, 0, 0x61, 0, 0, 0, 0]).unwrap());
    assert!(!payload_decodes_empty(Codec::Snappy, &[1, 0, 0, 0, 0, 0]).unwrap());
    assert!(
        !payload_decodes_empty(Codec::Snappy, &[0x80, 0x80, 0x80, 0x80, 0x08, 0, 0, 0, 0]).unwrap()
    );
}
