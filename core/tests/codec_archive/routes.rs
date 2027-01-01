use iqleb_core::OutputFormat;

use super::support::{entries, refusal, run, run_at, source, staged, Codec, CODECS};

#[test]
fn tool_written_fixtures_round_trip_through_zip_and_tar_with_identical_bytes() {
    for codec in CODECS {
        let fixture = codec.fixture();
        let expected = source("data.csv");
        for (to, extension) in [(OutputFormat::Zip, "zip"), (OutputFormat::Tar, "tar")] {
            let dir = tempfile::tempdir().unwrap();
            let input = staged(dir.path(), &fixture, &fixture);
            let archive = dir.path().join(format!("packed.{extension}"));
            run(&input, &archive, to).unwrap();
            assert_eq!(
                entries(&archive),
                [("data.csv".to_string(), expected.clone())],
                "{fixture} to {extension}"
            );
            let back = dir.path().join(format!("back.{}", codec.extension()));
            run(&archive, &back, codec.output()).unwrap();
            assert_eq!(
                codec.decode(&std::fs::read(&back).unwrap()),
                expected,
                "{fixture} via {extension}"
            );
        }
    }
}

#[test]
fn binary_streams_keep_every_byte() {
    for codec in [Codec::Zstd, Codec::Lz4] {
        let name = format!("blob.bin.{}", codec.extension());
        let dir = tempfile::tempdir().unwrap();
        let input = staged(dir.path(), &name, &name);
        let archive = dir.path().join("blob.zip");
        run(&input, &archive, OutputFormat::Zip).unwrap();
        assert_eq!(
            entries(&archive),
            [("blob.bin".to_string(), source("blob.bin"))]
        );
    }
}

#[test]
fn joined_frames_streams_and_skippable_frames_read_as_one_file() {
    let joined = [source("data.csv"), source("part2.csv")].concat();
    for codec in CODECS {
        let name = codec.joined_fixture();
        let dir = tempfile::tempdir().unwrap();
        let input = staged(dir.path(), name, name);
        let archive = dir.path().join("joined.zip");
        run(&input, &archive, OutputFormat::Zip).unwrap();
        let listed = entries(&archive);
        assert_eq!(listed.len(), 1, "{name}");
        assert_eq!(listed[0].1, joined, "{name}");
    }
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "skippable-frame.zst", "skippable.zst");
    let archive = dir.path().join("skippable.zip");
    run(&input, &archive, OutputFormat::Zip).unwrap();
    assert_eq!(entries(&archive)[0].1, source("data.csv"));
}

#[test]
fn levels_change_the_size_but_never_the_bytes() {
    let expected = source("data.csv");
    for (codec, low, high) in [
        (Codec::Zstd, 1, 19),
        (Codec::Xz, 0, 9),
        (Codec::Bzip2, 1, 9),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let tar = dir.path().join("data.tar");
        let input = staged(dir.path(), &codec.fixture(), &codec.fixture());
        run(&input, &tar, OutputFormat::Tar).unwrap();
        let mut sizes = Vec::new();
        for level in [low, high] {
            let back = dir
                .path()
                .join(format!("level{level}.{}", codec.extension()));
            run_at(&tar, &back, codec.output(), Some(level)).unwrap();
            let bytes = std::fs::read(&back).unwrap();
            assert_eq!(codec.decode(&bytes), expected, "{codec:?} level {level}");
            sizes.push(bytes.len());
        }
        assert!(sizes[1] <= sizes[0], "{codec:?} {sizes:?}");
        if codec != Codec::Bzip2 {
            assert!(sizes[1] < sizes[0], "{codec:?} {sizes:?}");
        }
    }
}

#[test]
fn lz4_takes_no_level_and_the_others_refuse_one_out_of_range() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "data.csv.zst", "data.csv.zst");
    let tar = dir.path().join("data.tar");
    run(&input, &tar, OutputFormat::Tar).unwrap();
    for (to, level, kind) in [
        (OutputFormat::Lz4, 1, "archive-level-unsupported"),
        (OutputFormat::Zst, 20, "archive-level-range"),
        (OutputFormat::Zst, 0, "archive-level-range"),
        (OutputFormat::Xz, 10, "archive-level-range"),
        (OutputFormat::Bz2, 0, "archive-level-range"),
    ] {
        let output = dir.path().join("out.bin");
        let error = run_at(&tar, &output, to, Some(level)).unwrap_err();
        assert_eq!(refusal(&error), kind, "{to:?} {level}");
        assert!(!output.exists());
    }
}
