use iqleb_core::audio::{open_mp3, NumberOf, PcmDecoder, MAX_ART_BYTES, MAX_TAG_BYTES};
use iqleb_core::OutputFormat;

use super::support::*;

fn syncsafe(size: usize) -> [u8; 4] {
    [
        (size >> 21) as u8 & 0x7F,
        (size >> 14) as u8 & 0x7F,
        (size >> 7) as u8 & 0x7F,
        size as u8 & 0x7F,
    ]
}

fn frame(major: u8, id: &[u8], flags: u16, body: &[u8]) -> Vec<u8> {
    let mut out = id.to_vec();
    match major {
        2 => out.extend(&(body.len() as u32).to_be_bytes()[1..]),
        3 => out.extend((body.len() as u32).to_be_bytes()),
        _ => out.extend(syncsafe(body.len())),
    }
    if major > 2 {
        out.extend(flags.to_be_bytes());
    }
    out.extend(body);
    out
}

fn text(value: &str) -> Vec<u8> {
    let mut body = vec![3];
    body.extend(value.as_bytes());
    body
}

fn tag(major: u8, flags: u8, frames: &[Vec<u8>]) -> Vec<u8> {
    let body: Vec<u8> = frames.concat();
    let mut out = b"ID3".to_vec();
    out.extend([major, 0, flags]);
    out.extend(syncsafe(body.len()));
    out.extend(body);
    out
}

fn mp3_with(prefix: &[u8], suffix: &[u8]) -> Vec<u8> {
    [prefix, &mp3_fixture("cbr_stereo.mp3"), suffix].concat()
}

fn assert_sounds_clean(bytes: &[u8]) {
    let [tagged, clean] = [bytes, &mp3_fixture("cbr_stereo.mp3")].map(|bytes| {
        let outcome = convert_bytes(bytes, "mp3", OutputFormat::Wav);
        parse_wav(&outcome.output.unwrap()).data
    });
    assert_eq!(tagged, clean);
}

fn tags_of(bytes: &[u8]) -> iqleb_core::audio::AudioTags {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("in.mp3");
    std::fs::write(&path, bytes).unwrap();
    open_mp3(&path).unwrap().tags().clone()
}

fn picture(data_len: usize) -> Vec<u8> {
    let mut body = vec![0];
    body.extend(b"image/png\0");
    body.push(3);
    body.push(0);
    body.extend(vec![0x89; data_len]);
    body
}

#[test]
fn tag_text_at_the_limit_converts_and_one_byte_more_is_refused() {
    let at_limit = tag(
        3,
        0,
        &[frame(3, b"TIT2", 0, &text(&"a".repeat(MAX_TAG_BYTES)))],
    );
    let outcome = convert_bytes(&mp3_with(&at_limit, &[]), "mp3", OutputFormat::Wav);
    assert!(outcome.result.is_ok(), "{:?}", outcome.result.err());
    let over = tag(
        3,
        0,
        &[frame(3, b"TIT2", 0, &text(&"a".repeat(MAX_TAG_BYTES + 1)))],
    );
    let outcome = convert_bytes(&mp3_with(&over, &[]), "mp3", OutputFormat::Wav);
    assert_refused(&outcome, "mp3");
    assert_eq!(refusal(&outcome.result.unwrap_err()), "audio-tag-limit");
}

#[test]
fn a_text_frame_far_above_the_limit_is_refused_before_it_is_read() {
    let huge = tag(
        3,
        0,
        &[frame(3, b"TALB", 0, &text(&"b".repeat(3 * MAX_TAG_BYTES)))],
    );
    let outcome = convert_bytes(&mp3_with(&huge, &[]), "mp3", OutputFormat::Flac);
    assert_refused(&outcome, "mp3");
    let error = outcome.result.unwrap_err();
    assert_eq!(refusal(&error), "audio-tag-limit");
}

#[test]
fn cover_art_at_the_limit_converts_and_beyond_it_is_refused() {
    let at_limit = tag(3, 0, &[frame(3, b"APIC", 0, &picture(MAX_ART_BYTES))]);
    let outcome = convert_bytes(&mp3_with(&at_limit, &[]), "mp3", OutputFormat::Wav);
    assert!(outcome.result.is_ok(), "{:?}", outcome.result.err());
    let over = tag(3, 0, &[frame(3, b"APIC", 0, &picture(MAX_ART_BYTES + 1))]);
    let outcome = convert_bytes(&mp3_with(&over, &[]), "mp3", OutputFormat::Flac);
    assert_refused(&outcome, "mp3");
    assert_eq!(refusal(&outcome.result.unwrap_err()), "audio-art-limit");
    let far = tag(
        3,
        0,
        &[frame(3, b"APIC", 0, &picture(MAX_ART_BYTES + 4096))],
    );
    let outcome = convert_bytes(&mp3_with(&far, &[]), "mp3", OutputFormat::Flac);
    assert_refused(&outcome, "mp3");
}

#[test]
fn a_tag_declaring_more_bytes_than_the_file_holds_is_refused() {
    let mut header = b"ID3\x03\x00\x00".to_vec();
    header.extend(syncsafe(200 << 20));
    let outcome = convert_bytes(&mp3_with(&header, &[]), "mp3", OutputFormat::Wav);
    assert_refused(&outcome, "mp3");
}

#[test]
fn a_frame_declaring_more_than_its_tag_holds_ends_the_tag_without_allocating() {
    let mut lying = b"TIT2".to_vec();
    lying.extend((250_000_000_u32).to_be_bytes());
    lying.extend([0, 0, 3, b'x']);
    let bytes = mp3_with(
        &tag(3, 0, &[frame(3, b"TPE1", 0, &text("Kept")), lying]),
        &[],
    );
    let tags = tags_of(&bytes);
    assert_eq!(tags.artist.as_deref(), Some("Kept"));
    assert_eq!(tags.title, None);
}

#[test]
fn frames_outside_the_model_compressed_and_encrypted_frames_are_skipped() {
    let bytes = mp3_with(
        &tag(
            3,
            0,
            &[
                frame(3, b"PRIV", 0, &vec![7; 300_000]),
                frame(3, b"TIT2", 0x0080, &text("compressed")),
                frame(3, b"TIT2", 0x0040, &text("encrypted")),
                frame(3, b"TIT2", 0, &text("Plain")),
            ],
        ),
        &[],
    );
    assert_eq!(tags_of(&bytes).title.as_deref(), Some("Plain"));
}

#[test]
fn utf16_latin1_and_numeric_genres_are_decoded() {
    let mut utf16 = vec![1, 0xFF, 0xFE];
    utf16.extend("Ünïcode".encode_utf16().flat_map(u16::to_le_bytes));
    let mut big = vec![2];
    big.extend("Big".encode_utf16().flat_map(u16::to_be_bytes));
    let bytes = mp3_with(
        &tag(
            3,
            0,
            &[
                frame(3, b"TIT2", 0, &utf16),
                frame(3, b"TPE1", 0, &[0, b'C', 0xE9, b'l', b'i', b'a']),
                frame(3, b"TALB", 0, &big),
                frame(3, b"TCON", 0, &text("(17)")),
            ],
        ),
        &[],
    );
    let tags = tags_of(&bytes);
    assert_eq!(tags.title.as_deref(), Some("Ünïcode"));
    assert_eq!(tags.artist.as_deref(), Some("Célia"));
    assert_eq!(tags.album.as_deref(), Some("Big"));
    assert_eq!(tags.genre.as_deref(), Some("Rock"));
}

#[test]
fn a_comment_with_a_description_is_not_taken_for_the_comment() {
    let described = [vec![3], b"eng".to_vec(), b"iTunNORM\0 000 111".to_vec()].concat();
    let plain = [vec![3], b"eng".to_vec(), b"\0Liner notes".to_vec()].concat();
    let bytes = mp3_with(
        &tag(
            3,
            0,
            &[
                frame(3, b"COMM", 0, &described),
                frame(3, b"COMM", 0, &plain),
            ],
        ),
        &[],
    );
    assert_eq!(tags_of(&bytes).comment.as_deref(), Some("Liner notes"));
}

#[test]
fn an_unsynchronised_v23_tag_and_a_v24_frame_with_flags_are_read() {
    let body = frame(3, b"TIT2", 0, &[0, b'a', 0xFF, b'b']);
    let mut unsynced = Vec::new();
    for byte in body {
        unsynced.push(byte);
        if byte == 0xFF {
            unsynced.push(0);
        }
    }
    let mut v23 = b"ID3\x03\x00\x80".to_vec();
    v23.extend(syncsafe(unsynced.len()));
    v23.extend(unsynced);
    assert_eq!(tags_of(&mp3_with(&v23, &[])).title.as_deref(), Some("aÿb"));

    let raw = [0, b'x', 0xFF, 0x00, b'y'];
    let mut data = vec![0x55];
    data.extend(5_u32.to_be_bytes());
    data.extend(raw);
    let v24 = tag(4, 0, &[frame(4, b"TIT2", 0x0040 | 0x0002 | 0x0001, &data)]);
    assert_eq!(
        tags_of(&mp3_with(&v24, &[])).title.as_deref(),
        Some("x\u{FF}y")
    );
}

#[test]
fn a_v22_tag_and_back_to_back_tags_are_read_with_the_first_value_kept() {
    let mut pic = vec![0];
    pic.extend(b"JPG");
    pic.extend([3, 0, 0xFF, 0xD8]);
    let first = tag(
        2,
        0,
        &[
            frame(2, b"TT2", 0, &text("First")),
            frame(2, b"PIC", 0, &pic),
        ],
    );
    let second = tag(
        3,
        0,
        &[
            frame(3, b"TIT2", 0, &text("Second")),
            frame(3, b"TPE1", 0, &text("Artist")),
        ],
    );
    let tags = tags_of(&mp3_with(&[first, second].concat(), &[]));
    assert_eq!(tags.title.as_deref(), Some("First"));
    assert_eq!(tags.artist.as_deref(), Some("Artist"));
    assert_eq!(tags.cover.as_ref().unwrap().mime, "image/jpeg");
}

fn id3v1(title: &str, track: u8, genre: u8) -> Vec<u8> {
    let mut block = b"TAG".to_vec();
    let mut field = |value: &[u8], width: usize| {
        let mut bytes = value.to_vec();
        bytes.resize(width, 0);
        block.extend(bytes);
    };
    field(title.as_bytes(), 30);
    field(b"V1 Artist", 30);
    field(b"V1 Album", 30);
    field(b"1999", 4);
    field(b"note", 28);
    block.extend([0, track, genre]);
    block
}

#[test]
fn an_id3v1_block_fills_fields_and_is_not_decoded_as_audio() {
    assert_sounds_clean(&mp3_with(&[], &id3v1("Old", 7, 8)));
    let tags = tags_of(&mp3_with(&[], &id3v1("Old", 7, 8)));
    assert_eq!(tags.title.as_deref(), Some("Old"));
    assert_eq!(tags.artist.as_deref(), Some("V1 Artist"));
    assert_eq!(tags.year, Some(1999));
    assert_eq!(tags.comment.as_deref(), Some("note"));
    assert_eq!(
        tags.track,
        Some(NumberOf {
            number: 7,
            total: None
        })
    );
    assert_eq!(tags.genre.as_deref(), Some("Jazz"));
    let both = mp3_with(
        &tag(3, 0, &[frame(3, b"TIT2", 0, &text("New"))]),
        &id3v1("Old", 1, 255),
    );
    let tags = tags_of(&both);
    assert_eq!(tags.title.as_deref(), Some("New"));
    assert_eq!(tags.genre, None);
}

#[test]
fn an_apev2_tag_before_id3v1_is_not_decoded_as_audio() {
    let mut ape = vec![0x41; 40];
    let mut footer = b"APETAGEX".to_vec();
    footer.extend(2000_u32.to_le_bytes());
    footer.extend((40 + 32_u32).to_le_bytes());
    footer.extend(1_u32.to_le_bytes());
    footer.extend(0_u32.to_le_bytes());
    footer.extend([0; 8]);
    ape.extend(footer);
    assert_sounds_clean(&mp3_with(&[], &[ape, id3v1("x", 0, 0)].concat()));
}

#[test]
fn an_apev2_footer_with_a_lying_size_still_converts_the_clean_audio() {
    let mut footer = b"APETAGEX".to_vec();
    footer.extend(2000_u32.to_le_bytes());
    footer.extend(u32::MAX.to_le_bytes());
    footer.extend(1_u32.to_le_bytes());
    footer.extend(0_u32.to_le_bytes());
    footer.extend([0; 8]);
    assert_sounds_clean(&mp3_with(&[], &footer));
}

#[test]
fn a_utf16_title_exactly_at_the_limit_converts() {
    let mut body = vec![1, 0xFF, 0xFE];
    body.extend(
        "a".repeat(MAX_TAG_BYTES)
            .encode_utf16()
            .flat_map(u16::to_le_bytes),
    );
    let at_limit = tag(3, 0, &[frame(3, b"TIT2", 0, &body)]);
    let outcome = convert_bytes(&mp3_with(&at_limit, &[]), "mp3", OutputFormat::Wav);
    assert!(outcome.result.is_ok(), "{:?}", outcome.result.err());
}

#[test]
fn a_tag_that_ends_inside_a_frame_header_keeps_the_frames_before_it() {
    let truncated = [frame(3, b"TPE1", 0, &text("Kept")), b"TIT".to_vec()];
    let tags = tags_of(&mp3_with(&tag(3, 0, &truncated), &[]));
    assert_eq!(tags.artist.as_deref(), Some("Kept"));
    assert_eq!(tags.title, None);
}

#[test]
fn ffmpeg_metadata_in_mp3_maps_only_the_comment_description() {
    let unrelated = frame(4, b"TXXX", 0, &text("other\0Ignored"));
    let comment = frame(4, b"TXXX", 0, &text("comment\0你好\0"));
    let prefix = tag(4, 0, &[unrelated, comment.clone()]);
    assert_eq!(
        tags_of(&mp3_with(&prefix, &[])).comment.as_deref(),
        Some("你好")
    );
    let native = frame(4, b"COMM", 0, &text("eng\0Original"));
    for frames in [[comment.clone(), native.clone()], [native, comment]] {
        let prefix = tag(4, 0, &frames);
        assert_eq!(
            tags_of(&mp3_with(&prefix, &[])).comment.as_deref(),
            Some("Original")
        );
    }
}

#[test]
fn large_unrelated_user_text_is_skipped_before_another_tag() {
    let extra = frame(3, b"TXXX", 0, &text(&"x".repeat(3 * MAX_TAG_BYTES)));
    let alias = frame(3, b"TXXX", 0, &text("COMMENT\0Fallback"));
    let first = tag(3, 0, &[extra, alias]);
    assert_eq!(
        tags_of(&mp3_with(&first, &[])).comment.as_deref(),
        Some("Fallback")
    );
    let second = tag(4, 0, &[frame(4, b"COMM", 0, &text("eng\0Original"))]);
    assert_eq!(
        tags_of(&mp3_with(&[first, second].concat(), &[]))
            .comment
            .as_deref(),
        Some("Original")
    );
}
