use iqleb_core::OutputFormat;

use super::mp3_payload as mp3;
use super::support::*;

fn lpcm() -> Vec<u8> {
    caf_desc(44_100.0, b"lpcm", CAF_LITTLE, 4, 1, 2, 16)
}

const SIZE_LIES: [i64; 7] = [
    i64::MAX,
    i64::MIN,
    -2,
    -1_000_000,
    1 << 62,
    1 << 40,
    1 << 33,
];

fn pcm_frames(frames: usize) -> Vec<u8> {
    signal(Depth::S16, 2, frames)
}

fn caf_with_chunk(kind: &[u8; 4], size: i64, body: &[u8]) -> Vec<u8> {
    let info = caf_info(&[("title", "x")]);
    caf_file(&[
        caf_chunk(b"desc", &lpcm()),
        caf_sized(kind, size, body),
        info,
        caf_data(&pcm_frames(40)),
    ])
}

fn every_writer_refuses(file: &[u8], extension_in: &str) {
    for to in [OutputFormat::Wav, OutputFormat::Flac, OutputFormat::Au] {
        assert_refused(&convert_bytes(file, extension_in, to), extension_in);
    }
}

#[test]
fn a_negative_size_on_any_chunk_but_data_is_refused() {
    for kind in [b"desc", b"kuki", b"pakt", b"info", b"free", b"zzzz"] {
        for size in [-1, -2, i64::MIN] {
            let file = caf_with_chunk(kind, size, &[0; 8]);
            every_writer_refuses(&file, "caf");
        }
    }
}

#[test]
fn a_size_beyond_the_file_on_any_chunk_is_refused() {
    for kind in [b"desc", b"kuki", b"pakt", b"info", b"free", b"zzzz"] {
        for size in SIZE_LIES {
            let file = caf_with_chunk(kind, size, &[0; 8]);
            every_writer_refuses(&file, "caf");
        }
    }
}

#[test]
fn a_chunk_that_swallows_every_later_chunk_leaves_no_audio() {
    let file = caf_file(&[
        caf_chunk(b"desc", &lpcm()),
        caf_sized(b"free", 4 + 8 + 4 + 40 * 4, &[0; 4]),
        caf_data(&pcm_frames(40)),
    ]);
    assert_refused(&convert_bytes(&file, "caf", OutputFormat::Wav), "caf");
}

#[test]
fn a_data_size_of_minus_one_runs_to_the_end_of_the_file() {
    let mut body = 0_u32.to_be_bytes().to_vec();
    body.extend(pcm_frames(40));
    let file = caf_file(&[caf_chunk(b"desc", &lpcm()), caf_sized(b"data", -1, &body)]);
    assert_eq!(to_wav(&file, "caf").unwrap().data, pcm_frames(40));
}

#[test]
fn a_partial_frame_at_the_end_of_an_unknown_size_data_chunk_is_dropped() {
    let mut body = 0_u32.to_be_bytes().to_vec();
    body.extend(pcm_frames(40));
    body.extend([1, 2, 3]);
    let file = caf_file(&[caf_chunk(b"desc", &lpcm()), caf_sized(b"data", -1, &body)]);
    assert_eq!(to_wav(&file, "caf").unwrap().data, pcm_frames(40));
}

#[test]
fn bytes_after_an_unknown_size_data_chunk_are_audio_not_chunks() {
    let mut body = 0_u32.to_be_bytes().to_vec();
    body.extend(pcm_frames(40));
    body.extend(caf_chunk(b"info", &[0; 4]));
    let file = caf_file(&[caf_chunk(b"desc", &lpcm()), caf_sized(b"data", -1, &body)]);
    let wav = to_wav(&file, "caf").unwrap();
    assert_eq!(wav.data.len(), (40 * 4) + 16);
}

#[test]
fn an_unknown_size_data_chunk_with_no_audio_is_refused() {
    for body in [vec![], vec![0; 3], vec![0; 4], vec![0; 7]] {
        let file = caf_file(&[caf_chunk(b"desc", &lpcm()), caf_sized(b"data", -1, &body)]);
        assert_refused(&convert_bytes(&file, "caf", OutputFormat::Wav), "caf");
    }
}

#[test]
fn a_data_size_shorter_than_its_four_byte_header_is_refused() {
    for size in 0..4 {
        let file = caf_file(&[
            caf_chunk(b"desc", &lpcm()),
            caf_sized(b"data", size, &vec![0; size as usize]),
        ]);
        assert_refused(&convert_bytes(&file, "caf", OutputFormat::Wav), "caf");
    }
}

#[test]
fn a_known_data_size_that_stops_inside_a_frame_keeps_the_whole_frames() {
    for extra in 1..4 {
        let mut body = 0_u32.to_be_bytes().to_vec();
        body.extend(pcm_frames(40));
        body.extend(vec![9; extra]);
        let file = caf_file(&[caf_chunk(b"desc", &lpcm()), caf_chunk(b"data", &body)]);
        assert_eq!(to_wav(&file, "caf").unwrap().data, pcm_frames(40));
    }
}

#[test]
fn a_known_data_size_shorter_than_the_file_ignores_what_follows() {
    let file = caf_file(&[
        caf_chunk(b"desc", &lpcm()),
        caf_data(&pcm_frames(40)),
        caf_chunk(b"free", &[0xFF; 64]),
    ]);
    assert_eq!(to_wav(&file, "caf").unwrap().data, pcm_frames(40));
}

#[test]
fn the_chunk_walk_stops_at_the_cap_and_never_reaches_a_later_data_chunk() {
    let walk = |free: usize| {
        let mut chunks = vec![caf_chunk(b"desc", &lpcm())];
        chunks.extend((0..free).map(|_| caf_chunk(b"free", &[])));
        chunks.push(caf_data(&pcm_frames(8)));
        caf_file(&chunks)
    };
    assert_eq!(
        to_wav(&walk(65_534), "caf").unwrap().data,
        pcm_frames(8),
        "the last chunk the walk visits"
    );
    assert_refused(
        &convert_bytes(&walk(65_535), "caf", OutputFormat::Wav),
        "caf",
    );
}

#[test]
fn the_first_desc_and_the_first_data_chunk_win() {
    let liar = caf_desc(0.0, b"lpcm", CAF_LITTLE, 0, 1, 0, 16);
    let file = caf_file(&[
        caf_chunk(b"desc", &lpcm()),
        caf_chunk(b"desc", &liar),
        caf_data(&pcm_frames(10)),
        caf_data(&pcm_frames(20)),
    ]);
    assert_eq!(to_wav(&file, "caf").unwrap().data, pcm_frames(10));
}

#[test]
fn a_second_data_chunk_that_lies_about_its_size_is_refused() {
    let file = caf_file(&[
        caf_chunk(b"desc", &lpcm()),
        caf_data(&pcm_frames(10)),
        caf_sized(b"data", 1 << 40, &[0; 8]),
    ]);
    assert_refused(&convert_bytes(&file, "caf", OutputFormat::Wav), "caf");
}

fn au_pcm(frames: usize) -> Vec<u8> {
    be(&signal(Depth::S16, 2, frames), 2)
}

fn put(file: &mut [u8], at: usize, value: u32) {
    file[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

#[test]
fn an_au_size_of_all_ones_runs_to_the_end_of_the_file() {
    let mut file = au_file(AU_S16, 8_000, 2, &au_pcm(40), &[]);
    put(&mut file, 8, u32::MAX);
    assert_eq!(to_wav(&file, "au").unwrap().data, signal(Depth::S16, 2, 40));
}

#[test]
fn an_au_size_one_below_all_ones_is_a_size_like_any_other() {
    let mut file = au_file(AU_S16, 8_000, 2, &au_pcm(40), &[]);
    put(&mut file, 8, u32::MAX - 1);
    assert_refused(&convert_bytes(&file, "au", OutputFormat::Wav), "au");
}

#[test]
fn au_sizes_that_overshoot_the_file_by_one_byte_or_more_are_refused() {
    let data = au_pcm(40);
    for over in [1_u32, 2, 4, 1 << 16, 1 << 31] {
        let mut file = au_file(AU_S16, 8_000, 2, &data, &[]);
        put(&mut file, 8, data.len() as u32 + over);
        assert_refused(&convert_bytes(&file, "au", OutputFormat::Wav), "au");
    }
}

#[test]
fn an_au_size_that_stops_inside_a_frame_keeps_the_whole_frames() {
    let mut file = au_file(AU_S16, 8_000, 2, &au_pcm(40), &[]);
    put(&mut file, 8, 40 * 4 - 3);
    assert_eq!(to_wav(&file, "au").unwrap().data, signal(Depth::S16, 2, 39));
}

#[test]
fn an_au_size_smaller_than_one_frame_is_refused() {
    for size in 0..4 {
        let mut file = au_file(AU_S16, 8_000, 2, &au_pcm(40), &[]);
        put(&mut file, 8, size);
        assert_refused(&convert_bytes(&file, "au", OutputFormat::Wav), "au");
    }
}

#[test]
fn an_au_offset_that_leaves_no_data_is_refused_for_every_size() {
    for size in [0, 4, u32::MAX] {
        let mut file = au_file(AU_S16, 8_000, 2, &au_pcm(40), &[]);
        let len = file.len() as u32;
        put(&mut file, 4, len);
        put(&mut file, 8, size);
        assert_refused(&convert_bytes(&file, "au", OutputFormat::Wav), "au");
    }
}

#[test]
fn an_au_offset_one_past_the_end_is_refused() {
    let mut file = au_file(AU_S16, 8_000, 2, &au_pcm(40), &[]);
    let len = file.len() as u32;
    put(&mut file, 4, len + 1);
    assert_refused(&convert_bytes(&file, "au", OutputFormat::Wav), "au");
}

#[test]
fn an_au_offset_that_skips_into_the_audio_shifts_it_and_shortens_it_safely() {
    let data = au_pcm(40);
    for skip in [1_u32, 2, 3, 4, 100] {
        let mut file = au_file(AU_S16, 8_000, 2, &data, &[]);
        put(&mut file, 4, 24 + skip);
        put(&mut file, 8, u32::MAX);
        let outcome = convert_bytes(&file, "au", OutputFormat::Wav);
        assert_converted_or_refused(&outcome, "au", OutputFormat::Wav);
    }
}

#[test]
fn an_au_annotation_field_is_read_up_to_the_tag_limit_and_refused_beyond_it() {
    for (length, refused) in [(1 << 20, false), ((1 << 20) + 1, true), (8 << 20, true)] {
        let file = au_file(AU_S16, 8_000, 2, &au_pcm(40), &vec![b'a'; length]);
        let outcome = convert_bytes(&file, "au", OutputFormat::Wav);
        if refused {
            let error = outcome.result.expect_err("converted");
            assert_eq!(refusal(&error), "audio-tag-limit", "{length}");
        } else {
            assert!(outcome.result.is_ok(), "{length}: {:?}", outcome.result);
        }
    }
}

#[test]
fn an_au_annotation_field_past_the_bytes_the_reader_keeps_is_skipped_not_read() {
    let mut notes = b"TITLE=kept\n".to_vec();
    notes.resize((8 << 20) + 4_096, 0);
    let file = au_file(AU_S16, 8_000, 2, &au_pcm(40), &notes);
    assert_eq!(to_wav(&file, "au").unwrap().data, signal(Depth::S16, 2, 40));
}

#[test]
fn an_au_annotation_that_is_not_text_is_carried_as_a_comment_or_dropped() {
    for notes in [
        vec![0xFF; 64],
        vec![0; 64],
        b"=\n=\n=".to_vec(),
        vec![b'\n'; 64],
    ] {
        let file = au_file(AU_S16, 8_000, 2, &au_pcm(40), &notes);
        assert_eq!(to_wav(&file, "au").unwrap().data, signal(Depth::S16, 2, 40));
    }
}

fn mp3_honest() -> Vec<u8> {
    mp3::with_table(6, 0, 0, 0)
}

fn mp3_sized(kind: &[u8; 4], size: i64) -> Vec<u8> {
    let mut file = mp3_honest();
    let at = file.windows(4).position(|window| window == kind).unwrap() + 4;
    file[at..at + 8].copy_from_slice(&size.to_be_bytes());
    file
}

#[test]
fn an_mp3_pakt_or_data_size_beyond_the_file_is_refused() {
    for kind in [b"pakt", b"data", b"desc"] {
        for size in SIZE_LIES {
            every_writer_refuses(&mp3_sized(kind, size), "caf");
        }
    }
}

#[test]
fn an_mp3_data_size_that_stops_before_the_last_packet_ends_is_refused() {
    let payload: usize = mp3::packets(6).iter().map(Vec::len).sum();
    for kept in [0, 1, 4, 416, 417, 418, payload / 2, payload - 1] {
        every_writer_refuses(&mp3_sized(b"data", 4 + kept as i64), "caf");
    }
}

#[test]
fn an_mp3_data_size_of_minus_one_reads_the_same_frames_as_the_honest_size() {
    let honest = to_wav(&mp3_honest(), "caf").unwrap();
    let mut file = mp3_sized(b"data", -1);
    file.extend([0x55; 37]);
    assert_eq!(to_wav(&file, "caf").unwrap().data, honest.data);
}

#[test]
fn mp3_bytes_after_the_last_listed_packet_are_not_audio() {
    let honest = to_wav(&mp3_honest(), "caf").unwrap();
    let payload: usize = mp3::packets(6).iter().map(Vec::len).sum();
    let extra = mp3::packets(2).concat();
    let mut file = mp3_sized(b"data", (4 + payload + extra.len()) as i64);
    file.extend(extra);
    assert_eq!(to_wav(&file, "caf").unwrap().data, honest.data);
}
