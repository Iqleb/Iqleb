use iqleb_core::OutputFormat;

use super::support::*;

const MAX_CHUNKS: usize = 65_536;

fn junk() -> Vec<u8> {
    raw_chunk(b"JUNK", &[])
}

fn wav_after(junk_chunks: usize) -> Vec<u8> {
    let data = signal(Depth::S16, 1, 64);
    let mut body = b"WAVE".to_vec();
    body.extend(junk().repeat(junk_chunks));
    body.extend(raw_chunk(b"fmt ", &fmt_body(44_100, 1, Depth::S16)));
    body.extend(raw_chunk(b"data", &data));
    let mut file = b"RIFF".to_vec();
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(body);
    file
}

#[test]
fn the_chunk_walk_stops_after_its_cap_and_the_last_allowed_chunk_still_counts() {
    for to in targets("wav") {
        let inside = convert_bytes(&wav_after(MAX_CHUNKS - 2), "wav", to);
        assert!(inside.result.is_ok());
    }
    assert_refused_everywhere(&wav_after(MAX_CHUNKS - 1), "wav");
    assert_refused_everywhere(&wav_after(MAX_CHUNKS + 1), "wav");
}

#[test]
fn a_riff_inside_a_riff_is_skipped_as_an_unknown_chunk() {
    let inner = wav_file(1, 64);
    let mut body = b"WAVE".to_vec();
    body.extend(raw_chunk(b"RIFF", &inner));
    let mut file = b"RIFF".to_vec();
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(body);
    assert_refused_everywhere(&file, "wav");
}

#[test]
fn repeated_format_and_data_chunks_use_the_last_format_and_the_first_data() {
    let first = signal(Depth::S16, 1, 40);
    let second = signal(Depth::S16, 1, 80);
    let mut body = b"WAVE".to_vec();
    body.extend(raw_chunk(b"fmt ", &fmt_body(44_100, 1, Depth::S16)));
    body.extend(raw_chunk(b"data", &first));
    body.extend(raw_chunk(b"fmt ", &fmt_body(22_050, 1, Depth::S16)));
    body.extend(raw_chunk(b"data", &second));
    let mut file = b"RIFF".to_vec();
    file.extend((body.len() as u32).to_le_bytes());
    file.extend(body);
    let outcome = convert_bytes(&file, "wav", OutputFormat::Flac);
    let (rate, _, _, frames) = flac_streaminfo(&outcome.output.unwrap());
    assert_eq!((rate, frames), (22_050, 40));
}

#[test]
fn an_aiff_inside_a_form_and_a_chunk_flood_are_refused() {
    let inner = aiff_file(1, 64);
    let mut body = b"AIFF".to_vec();
    let mut nested = b"FORM".to_vec();
    nested.extend((inner.len() as u32 - 8).to_be_bytes());
    nested.extend(&inner[8..]);
    body.extend(nested);
    let mut file = b"FORM".to_vec();
    file.extend((body.len() as u32).to_be_bytes());
    file.extend(body);
    assert_refused_everywhere(&file, "aiff");
}

fn aiff_after(junk_chunks: usize) -> Vec<u8> {
    let data = swapped(&signal(Depth::S16, 1, 64), 2);
    let filler = vec![aiff_text(b"JUNK", ""); junk_chunks];
    aiff_with(RATE_44100, 1, 64, 16, None, &filler, &data)
}

#[test]
fn the_aiff_chunk_walk_stops_after_its_cap_and_the_last_allowed_chunk_still_counts() {
    for to in targets("aiff") {
        assert!(convert_bytes(&aiff_after(MAX_CHUNKS - 2), "aiff", to)
            .result
            .is_ok());
    }
    assert_refused_everywhere(&aiff_after(MAX_CHUNKS - 1), "aiff");
}

#[test]
fn a_flac_with_fifty_thousand_padding_blocks_converts() {
    let blocks = vec![(1_u8, Vec::new()); 50_000];
    let file = flac_with_blocks(&flac_file(1, 4_000), &blocks);
    for to in targets("flac") {
        assert!(convert_bytes(&file, "flac", to).result.is_ok());
    }
}

#[test]
fn a_flac_metadata_chain_that_never_sets_its_last_flag_is_refused() {
    let original = flac_file(1, 4_000);
    let streaminfo = flac_blocks(&original).remove(0).1;
    let mut file = b"fLaC".to_vec();
    file.extend(flac_block(0, false, &streaminfo));
    for _ in 0..1_000 {
        file.extend(flac_block(1, false, &[0; 4]));
    }
    assert_refused_everywhere(&file, "flac");
}

#[test]
fn chained_id3_tags_and_repeated_flac_markers_are_refused() {
    let flac = flac_file(1, 4_000);
    let id3 = |size: u8| {
        let mut tag = b"ID3\x04\x00\x00\x00\x00\x00".to_vec();
        tag.push(size);
        tag.extend(vec![0; size as usize]);
        tag
    };
    let mut chained = id3(8);
    chained.extend(id3(8));
    chained.extend(&flac);
    assert_refused_everywhere(&chained, "flac");

    let mut doubled = b"fLaC".to_vec();
    doubled.extend(&flac);
    assert_refused_everywhere(&doubled, "flac");

    let mut single = id3(8);
    single.extend(&flac);
    for to in targets("flac") {
        assert!(convert_bytes(&single, "flac", to).result.is_ok());
    }
}

#[test]
fn an_id3_tag_declaring_more_bytes_than_the_file_holds_is_refused() {
    let mut file = b"ID3\x04\x00\x00\x7F\x7F\x7F\x7F".to_vec();
    file.extend(flac_file(1, 1_000));
    assert_refused_everywhere(&file, "flac");
}
