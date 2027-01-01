use iqleb_core::audio::{MAX_ART_BYTES, MAX_TAG_BYTES};
use iqleb_core::OutputFormat;

use super::support::*;

type Build = fn(usize) -> Vec<u8>;

fn title(bytes: usize) -> String {
    "a".repeat(bytes)
}

fn wav_with_title(bytes: usize) -> Vec<u8> {
    let data = signal(Depth::S16, 2, 200);
    wav_with(
        44_100,
        2,
        Depth::S16,
        &[info_chunk(&[(b"INAM", &title(bytes))])],
        &data,
    )
}

fn aiff_with_title(bytes: usize) -> Vec<u8> {
    let data = swapped(&signal(Depth::S16, 2, 200), 2);
    aiff_with(
        RATE_44100,
        2,
        200,
        16,
        None,
        &[aiff_text(b"NAME", &title(bytes))],
        &data,
    )
}

fn flac_with_title(bytes: usize) -> Vec<u8> {
    let entries = [format!("TITLE={}", title(bytes))];
    flac_with_blocks(&flac_file(2, 2_000), &[(4, vorbis_block(&entries))])
}

#[test]
fn a_title_at_the_tag_limit_converts_and_one_byte_more_is_refused() {
    let cases: [(&str, Build); 3] = [
        ("wav", wav_with_title),
        ("aiff", aiff_with_title),
        ("flac", flac_with_title),
    ];
    for (extension, build) in cases {
        for to in targets(extension) {
            assert!(
                convert_bytes(&build(MAX_TAG_BYTES), extension, to)
                    .result
                    .is_ok(),
                "{extension} at the limit"
            );
            let outcome = convert_bytes(&build(MAX_TAG_BYTES + 1), extension, to);
            assert_eq!(refusal(&outcome.result.unwrap_err()), "audio-tag-limit");
            assert_eq!(outcome.left, [format!("in.{extension}")]);
        }
    }
}

#[test]
fn a_riff_text_chunk_beyond_the_read_cap_is_skipped_not_loaded() {
    let file = wav_with_title(9 << 20);
    for to in targets("wav") {
        assert!(convert_bytes(&file, "wav", to).result.is_ok());
    }
}

#[test]
fn a_flac_picture_of_the_largest_block_size_converts_within_the_art_limit() {
    let block = picture_block(3, &vec![7; 0xFF_FFFF - 61]);
    assert!(block.len() <= 0xFF_FFFF && 0xFF_FFFF < MAX_ART_BYTES);
    let file = flac_with_blocks(&flac_file(2, 2_000), &[(6, block)]);
    for to in targets("flac") {
        assert!(convert_bytes(&file, "flac", to).result.is_ok());
    }
}

#[test]
fn a_flac_picture_declaring_more_data_than_its_block_holds_is_ignored() {
    let mut block = picture_block(3, &[1; 64]);
    let at = block.len() - 64 - 4;
    block[at..at + 4].copy_from_slice(&u32::MAX.to_be_bytes());
    let file = flac_with_blocks(&flac_file(2, 2_000), &[(6, block)]);
    for to in targets("flac") {
        assert!(convert_bytes(&file, "flac", to).result.is_ok());
    }
}

#[test]
fn vorbis_comment_counts_and_lengths_beyond_the_block_are_ignored() {
    let mut count = vorbis_block(&["TITLE=x".into()]);
    count[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut vendor = vorbis_block(&["TITLE=x".into()]);
    vendor[..4].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut entry = vorbis_block(&["TITLE=x".into()]);
    entry[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    for body in [count, vendor, entry] {
        let file = flac_with_blocks(&flac_file(2, 2_000), &[(4, body)]);
        for to in targets("flac") {
            assert!(convert_bytes(&file, "flac", to).result.is_ok());
        }
    }
}

#[test]
fn a_riff_info_list_with_an_entry_size_beyond_the_list_is_ignored() {
    let mut list = info_chunk(&[(b"INAM", "title")]);
    list[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    let data = signal(Depth::S16, 2, 200);
    let file = wav_with(44_100, 2, Depth::S16, &[list], &data);
    for to in targets("wav") {
        assert!(convert_bytes(&file, "wav", to).result.is_ok());
    }
}

#[test]
fn a_chunk_declaring_more_than_the_file_after_the_format_leaves_no_output() {
    let mut list = info_chunk(&[(b"INAM", "title")]);
    list[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    let data = signal(Depth::S16, 2, 200);
    let file = wav_with(44_100, 2, Depth::S16, &[list], &data);
    assert_refused_everywhere(&file, "wav");
}

#[test]
fn sixty_thousand_empty_text_chunks_still_convert() {
    let empty = info_chunk(&[]);
    let chunks = vec![empty; 60_000];
    let data = signal(Depth::S16, 2, 200);
    let file = wav_with(44_100, 2, Depth::S16, &chunks, &data);
    assert!(convert_bytes(&file, "wav", OutputFormat::Flac)
        .result
        .is_ok());
}
