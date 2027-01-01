use super::test_support::*;
use super::*;
use flate2::FlushCompress;

const PROGRAM: &str = "BT /F1 12 Tf 72 700 Td (sync flushed text) Tj ET";
const TRUNCATED: &str = "Flate content stream ends inside its deflate data";
const MARKER: [u8; 4] = [0, 0, 0xff, 0xff];

fn text_of(encoded: &[u8], filter: &str) -> Result<String, String> {
    document_text(&filtered_pdf(filter, encoded), &ProcessingLimits::default())
        .map_err(|error| error.to_string())
}

fn reference_text(program: &[u8]) -> String {
    text_of(&flate(program), "/FlateDecode").unwrap()
}

#[test]
fn a_content_stream_ending_in_a_sync_flush_is_read_like_a_finished_one() {
    for filter in ["/FlateDecode", "[/FlateDecode]"] {
        let text = text_of(&flate_sync_flushed(PROGRAM.as_bytes()), filter).unwrap();
        assert!(text.contains("sync flushed text"), "{filter}: {text}");
        assert_eq!(text, reference_text(PROGRAM.as_bytes()), "{filter}");
    }
}

#[test]
fn a_sync_flushed_stream_larger_than_one_decode_chunk_is_read_whole() {
    let program = PROGRAM.repeat(1500);
    assert!(program.len() > 64 * 1024);
    let text = text_of(&flate_sync_flushed(program.as_bytes()), "/FlateDecode").unwrap();
    assert_eq!(text, reference_text(program.as_bytes()));
}

#[test]
fn a_stream_ending_at_any_flush_boundary_is_read() {
    let (first, second) = PROGRAM.split_at(20);
    for (name, mode, level) in [
        ("sync", FlushCompress::Sync, 6),
        ("full", FlushCompress::Full, 6),
        ("stored sync", FlushCompress::Sync, 0),
        ("stored full", FlushCompress::Full, 0),
        ("fast sync", FlushCompress::Sync, 1),
        ("best sync", FlushCompress::Sync, 9),
    ] {
        let encoded = flate_flushed(&[first.as_bytes(), second.as_bytes()], mode, level);
        assert!(encoded.ends_with(&MARKER), "{name}");
        let text =
            text_of(&encoded, "/FlateDecode").unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(text, reference_text(PROGRAM.as_bytes()), "{name}");
    }
}

#[test]
fn a_sync_flushed_stream_with_no_data_is_an_empty_stream() {
    let encoded = flate_sync_flushed(b"");
    assert_eq!(
        text_of(&encoded, "/FlateDecode").unwrap(),
        text_of(&flate(b""), "/FlateDecode").unwrap()
    );
}

#[test]
fn a_stream_flushed_in_the_middle_and_then_finished_is_read() {
    let (first, second) = PROGRAM.split_at(20);
    let mut encoded = flate_flushed(&[first.as_bytes()], FlushCompress::Sync, 6);
    let tail = flate(second.as_bytes());
    encoded.extend_from_slice(&tail[2..]);
    assert_eq!(
        text_of(&encoded, "/FlateDecode").unwrap(),
        reference_text(PROGRAM.as_bytes())
    );
}

#[test]
fn a_stream_cut_anywhere_before_its_end_is_still_refused_as_truncated() {
    let valid = flate(PROGRAM.repeat(40).as_bytes());
    for cut in 2..valid.len() - 4 {
        let message = text_of(&valid[..cut], "/FlateDecode").unwrap_err();
        assert!(message.contains(TRUNCATED), "{cut}: {message}");
    }
}

#[test]
fn a_flushed_stream_cut_before_its_marker_is_refused_as_truncated() {
    let encoded = flate_sync_flushed(PROGRAM.repeat(40).as_bytes());
    for cut in 2..encoded.len() - MARKER.len() {
        let message = text_of(&encoded[..cut], "/FlateDecode").unwrap_err();
        assert!(message.contains(TRUNCATED), "{cut}: {message}");
    }
    for partial in 1..MARKER.len() {
        let message = text_of(&encoded[..encoded.len() - partial], "/FlateDecode").unwrap_err();
        assert!(message.contains(TRUNCATED), "{partial}: {message}");
    }
}

#[test]
fn a_sync_flush_followed_by_a_cut_block_is_refused() {
    let flushed = flate_sync_flushed(PROGRAM.as_bytes());
    let tail = flate(PROGRAM.repeat(40).as_bytes());
    let body = &tail[2..tail.len() / 2];
    let message = text_of(&[&flushed[..], body].concat(), "/FlateDecode").unwrap_err();
    assert!(message.contains("Flate content stream"), "{message}");
}

#[test]
fn a_sync_flush_followed_by_garbage_is_refused() {
    let flushed = flate_sync_flushed(PROGRAM.as_bytes());
    for garbage in [
        &[0xffu8][..],
        &[0x00],
        &[0x07, 0x07, 0x07],
        b"endstream junk",
    ] {
        let message = text_of(&[&flushed[..], garbage].concat(), "/FlateDecode").unwrap_err();
        assert!(
            message.contains("Flate content stream"),
            "{garbage:?}: {message}"
        );
    }
}

#[test]
fn a_finished_stream_followed_by_garbage_is_still_read() {
    let encoded = [&flate(PROGRAM.as_bytes())[..], b"garbage"].concat();
    assert_eq!(
        text_of(&encoded, "/FlateDecode").unwrap(),
        reference_text(PROGRAM.as_bytes())
    );
}

#[test]
fn a_stream_cut_inside_a_block_with_a_marker_appended_is_refused() {
    let flushed = flate_sync_flushed(PROGRAM.repeat(40).as_bytes());
    let block = &flushed[..flushed.len() - MARKER.len()];
    for cut in 3..block.len() {
        let message = text_of(&[&block[..cut], &MARKER[..]].concat(), "/FlateDecode");
        let message = message.expect_err(&format!("cut {cut}"));
        assert!(message.contains("Flate content stream"), "{cut}: {message}");
    }
}

fn stored_block(last: bool, length: u16, data: &[u8]) -> Vec<u8> {
    let mut block = vec![u8::from(last)];
    block.extend_from_slice(&length.to_le_bytes());
    block.extend_from_slice(&(!length).to_le_bytes());
    block.extend_from_slice(data);
    block
}

fn stored_stream(blocks: &[Vec<u8>]) -> Vec<u8> {
    [&[0x78, 0x01][..], &blocks.concat()].concat()
}

#[test]
fn a_stored_block_cut_inside_its_data_is_refused_whether_or_not_it_is_final() {
    for last in [true, false] {
        let encoded = stored_stream(&[stored_block(last, 9, &MARKER)]);
        let message = text_of(&encoded, "/FlateDecode").unwrap_err();
        assert!(message.contains(TRUNCATED), "last {last}: {message}");
    }
    assert_eq!(
        stored_stream(&[stored_block(true, 9, &MARKER)]),
        [0x78, 0x01, 0x01, 0x09, 0x00, 0xf6, 0xff, 0x00, 0x00, 0xff, 0xff]
    );
}

#[test]
fn a_stored_stream_cut_inside_its_data_with_a_marker_appended_is_refused() {
    let data = PROGRAM.as_bytes();
    let length = data.len() as u16;
    for last in [true, false] {
        let block = stored_block(last, length, data);
        for cut in 5..block.len() - MARKER.len() {
            let encoded = [&[0x78, 0x01][..], &block[..cut], &MARKER[..]].concat();
            let message = text_of(&encoded, "/FlateDecode").unwrap_err();
            assert!(
                message.contains(TRUNCATED),
                "last {last} cut {cut}: {message}"
            );
        }
    }
}

#[test]
fn a_complete_stored_block_followed_by_a_sync_flush_is_read() {
    let data = PROGRAM.as_bytes();
    let encoded = stored_stream(&[
        stored_block(false, data.len() as u16, data),
        stored_block(false, 0, b""),
    ]);
    assert!(encoded.ends_with(&MARKER));
    assert_eq!(
        text_of(&encoded, "/FlateDecode").unwrap(),
        reference_text(data)
    );
}
