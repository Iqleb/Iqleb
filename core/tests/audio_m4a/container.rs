use super::support::*;

fn alac(channels: u8, depth: u8) -> Alac {
    Alac {
        rate: 48_000,
        channels,
        depth,
        frame_length: 256,
    }
}

#[test]
fn verbatim_packets_decode_exactly_at_every_bit_depth() {
    for depth in [16_u8, 20, 24, 32] {
        let alac = alac(2, depth);
        let frames = frames_of(2, 700, u32::from(depth), full_scale);
        let file = M4a::new(alac, &frames).build();
        assert_eq!(
            decode_bytes(&file).unwrap(),
            pcm_bytes(&frames, u32::from(depth)),
            "{depth}-bit"
        );
    }
}

#[test]
fn every_alac_channel_count_lands_in_wav_channel_order() {
    for channels in 1..=8_u8 {
        let alac = alac(channels, 16);
        let frames: Vec<Vec<i32>> = (0..300)
            .map(|frame| {
                (0..i32::from(channels))
                    .map(|channel| (channel + 1) * 1000 + frame % 97)
                    .collect()
            })
            .collect();
        let file = M4a::new(alac, &frames).build();
        assert_eq!(
            decode_bytes(&file).unwrap(),
            pcm_bytes(&frames, 16),
            "{channels} channels"
        );
    }
}

#[test]
fn the_sample_table_layout_does_not_change_the_samples() {
    let (alac, frames) = stereo(5_000);
    let expected = pcm_bytes(&frames, 16);
    for per_chunk in [1, 2, 3, 7] {
        for co64 in [false, true] {
            for moov_first in [false, true] {
                let mut file = M4a::new(alac, &frames);
                file.per_chunk = per_chunk;
                file.co64 = co64;
                file.moov_first = moov_first;
                assert_eq!(decode_bytes(&file.build()).unwrap(), expected);
            }
        }
    }
}

#[test]
fn a_quicktime_sound_description_with_a_wave_box_reads_its_cookie() {
    let (alac, frames) = stereo(2_000);
    let mut file = M4a::new(alac, &frames);
    let mut frma_box = vec![0, 0, 0, 12];
    frma_box.extend(b"frma");
    frma_box.extend(b"alac");
    let wave = boxed(
        b"wave",
        &[frma_box, full(b"alac", 0, &alac.cookie())].concat(),
    );
    file.entry = audio_entry(b"alac", &alac, 1, &wave);
    assert_eq!(decode_bytes(&file.build()).unwrap(), pcm_bytes(&frames, 16));
}

#[test]
fn a_single_edit_trims_the_priming_and_the_padding() {
    let (alac, frames) = stereo(3_000);
    for version in [0, 1] {
        let mut file = M4a::new(alac, &frames);
        file.movie_timescale = 44_100;
        file.edits = Some((version, vec![(0, -1), (2_500, 100)]));
        assert_eq!(
            decode_bytes(&file.build()).unwrap(),
            pcm_bytes(&frames[100..2_600], 16)
        );
    }
}

#[test]
fn an_edit_in_another_timescale_is_rescaled_to_samples() {
    let (alac, frames) = stereo(4_410);
    let mut file = M4a::new(alac, &frames);
    file.movie_timescale = 1_000;
    file.edits = Some((0, vec![(50, 441)]));
    assert_eq!(
        decode_bytes(&file.build()).unwrap(),
        pcm_bytes(&frames[441..441 + 2_205], 16)
    );
}

#[test]
fn itunes_gapless_data_trims_when_there_is_no_edit() {
    let (alac, frames) = stereo(3_000);
    let mut file = M4a::new(alac, &frames);
    file.ilst = vec![freeform(
        "iTunSMPB",
        " 00000000 00000040 00000064 0000000000000B54 00000000 00000000",
    )];
    assert_eq!(
        decode_bytes(&file.build()).unwrap(),
        pcm_bytes(&frames[64..64 + 2_900], 16)
    );
}

#[test]
fn a_whole_track_edit_leaves_the_gapless_data_in_charge() {
    let (alac, frames) = stereo(3_000);
    let mut file = M4a::new(alac, &frames);
    file.movie_timescale = 44_100;
    file.edits = Some((0, vec![(3_000, 0)]));
    file.ilst = vec![freeform(
        "iTunSMPB",
        " 00000000 00000010 00000000 0000000000000064",
    )];
    assert_eq!(
        decode_bytes(&file.build()).unwrap(),
        pcm_bytes(&frames[16..116], 16)
    );
}

#[test]
fn tags_read_from_a_meta_box_with_or_without_its_version() {
    let (alac, frames) = stereo(500);
    for meta_full_box in [true, false] {
        let mut file = M4a::new(alac, &frames);
        file.meta_full_box = meta_full_box;
        file.ilst = vec![
            text_item(b"\xA9nam", "Name"),
            text_item(b"\xA9ART", "Artist"),
            text_item(b"\xA9day", "1999"),
            item(b"trkn", 0, &[0, 0, 0, 4, 0, 9, 0, 0]),
            item(b"covr", 13, b"\xFF\xD8\xFF\xE0jpeg"),
        ];
        let dir = tempfile::tempdir().unwrap();
        let input = write(dir.path(), "in.m4a", &file.build());
        let output = dir.path().join("out.flac");
        run(&input, &output, iqleb_core::OutputFormat::Flac).unwrap();
        let blocks = flac_blocks(&std::fs::read(&output).unwrap());
        let comments = vorbis_entries(&blocks.iter().find(|(kind, _)| *kind == 4).unwrap().1);
        for expected in [
            "TITLE=Name",
            "ARTIST=Artist",
            "DATE=1999",
            "TRACKNUMBER=4",
            "TRACKTOTAL=9",
        ] {
            assert!(comments.iter().any(|entry| entry == expected), "{expected}");
        }
        let picture = &blocks.iter().find(|(kind, _)| *kind == 6).unwrap().1;
        assert!(picture.windows(10).any(|window| window == b"image/jpeg"));
    }
}

#[test]
fn damaged_tags_are_ignored_rather_than_refusing_the_audio() {
    let (alac, frames) = stereo(500);
    let mut file = M4a::new(alac, &frames);
    file.ilst = vec![vec![0, 0, 0, 200, 0xA9, b'n', b'a', b'm']];
    assert_eq!(decode_bytes(&file.build()).unwrap(), pcm_bytes(&frames, 16));
}

#[test]
fn chapter_text_tracks_are_ignored() {
    let (alac, frames) = stereo(500);
    let mut file = M4a::new(alac, &frames);
    file.extra_traks = vec![boxed(b"trak", &boxed(b"mdia", &hdlr(b"text")))];
    assert_eq!(decode_bytes(&file.build()).unwrap(), pcm_bytes(&frames, 16));
}

#[test]
fn a_damaged_tag_item_keeps_the_gapless_trim() {
    let (alac, frames) = stereo(3_000);
    let mut file = M4a::new(alac, &frames);
    file.ilst = vec![
        boxed(b"\xA9nam", &boxed(b"data", &[0, 0, 0, 1])),
        freeform("iTunSMPB", " 00000000 00000040 00000064 0000000000000B54"),
    ];
    assert_eq!(
        decode_bytes(&file.build()).unwrap(),
        pcm_bytes(&frames[64..64 + 2_900], 16)
    );
}

#[test]
fn a_moov_with_a_64_bit_size_reads() {
    let (alac, frames) = stereo(2_000);
    let mut file = M4a::new(alac, &frames);
    file.moov_first = false;
    let bytes = file.build();
    let at = bytes
        .windows(4)
        .rposition(|window| window == b"moov")
        .unwrap()
        - 4;
    let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as u64 + 8;
    let mut large = bytes[..at].to_vec();
    large.extend(1_u32.to_be_bytes());
    large.extend(b"moov");
    large.extend(size.to_be_bytes());
    large.extend(&bytes[at + 8..]);
    assert_eq!(decode_bytes(&large).unwrap(), pcm_bytes(&frames, 16));
}

#[test]
fn empty_boxes_inside_moov_are_skipped() {
    let (alac, frames) = stereo(500);
    let mut file = M4a::new(alac, &frames);
    file.extra_traks = vec![boxed(b"free", &[])];
    assert_eq!(decode_bytes(&file.build()).unwrap(), pcm_bytes(&frames, 16));
}

#[test]
fn a_packet_padded_to_the_largest_allowed_size_decodes() {
    let (alac, frames) = stereo(1_024);
    let mut file = M4a::new(alac, &frames);
    file.packets[0].resize(1_024 * 2 * 4 + 1_024, 0);
    assert_eq!(decode_bytes(&file.build()).unwrap(), pcm_bytes(&frames, 16));
}

#[test]
fn a_media_timescale_other_than_the_rate_is_rescaled() {
    let (alac, frames) = stereo(3_000);
    let mut file = M4a::new(alac, &frames);
    file.timescale = 88_200;
    file.durations
        .iter_mut()
        .for_each(|duration| *duration *= 2);
    assert_eq!(decode_bytes(&file.build()).unwrap(), pcm_bytes(&frames, 16));
}
