use iqleb_core::OutputFormat;

use super::support::{
    flac_blocks, fmt_body, info_chunk, run, vorbis_entries, wav, wav_from_fmt, Depth,
};

const MD5_OF_SIGNED_SAMPLES: [(usize, &str); 9] = [
    (1, "05d85804dd3e689e1f1a0aaa1975fb4c"),
    (55, "64561b0b26e7cd1368e787cf9ec64ae4"),
    (56, "c16b93c2a650a6022f68c3050768f2d2"),
    (63, "d62a40f59bea43aec577bc775c411c15"),
    (64, "23802a6de2c9d9ee3fdbe1e7163c8c1b"),
    (65, "31209b32a7bc8a169bb8bafa94e70527"),
    (119, "4f86cac085a0d14668d81caf3d618142"),
    (120, "dfe4a0323a6b361bacb75312b5af59b2"),
    (200, "f2e0e85c9d3a9f02292ef3eb83a3177f"),
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn the_flac_md5_matches_known_digests_at_every_padding_length() {
    for (frames, expected) in MD5_OF_SIGNED_SAMPLES {
        let samples: Vec<u8> = (0..frames).map(|i| ((i * 7 + 3) % 256) as u8).collect();
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("a.wav");
        std::fs::write(&input, wav(8_000, 1, Depth::U8, &samples)).unwrap();
        let output = dir.path().join("a.flac");
        run(&input, &output, OutputFormat::Flac).unwrap();
        let blocks = flac_blocks(&std::fs::read(&output).unwrap());
        let streaminfo = blocks.iter().find(|(kind, _)| *kind == 0).unwrap();
        assert_eq!(hex(&streaminfo.1[18..34]), expected, "{frames} frames");
    }
}

#[test]
fn a_fmt_chunk_shorter_than_its_fields_is_refused() {
    let fmt = fmt_body(44_100, 2, Depth::S16);
    for length in [0, 1, 9, 15] {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("a.wav");
        std::fs::write(&input, wav_from_fmt(&fmt[..length], &[], &[0; 8])).unwrap();
        let output = dir.path().join("a.flac");
        let error = run(&input, &output, OutputFormat::Flac)
            .unwrap_err()
            .to_string();
        assert!(error.contains("declared length"), "{length}: {error}");
    }
}

#[test]
fn a_list_chunk_declared_past_the_end_of_the_file_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("a.wav");
    let mut file = wav(8_000, 1, Depth::U8, &[1, 2, 3, 4]);
    let list = info_chunk(&[(b"INAM", "Blue")]);
    file.extend(&list[..8]);
    file.splice(file.len() - 4..file.len(), 1_000_u32.to_le_bytes());
    file.extend(b"INFOINAM");
    std::fs::write(&input, file).unwrap();
    let output = dir.path().join("a.flac");
    run(&input, &output, OutputFormat::Flac).unwrap();
    let blocks = flac_blocks(&std::fs::read(&output).unwrap());
    let titles: Vec<String> = blocks
        .iter()
        .filter(|(kind, _)| *kind == 4)
        .flat_map(|(_, body)| vorbis_entries(body))
        .filter(|entry| entry.starts_with("TITLE="))
        .collect();
    assert!(titles.is_empty(), "{titles:?}");
}
