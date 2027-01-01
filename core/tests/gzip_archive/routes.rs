use iqleb_core::OutputFormat;

use super::support::{entries, gunzip, gzip_named, header, run, staged, MTIME};

const CASES: [(&str, &str, u32); 6] = [
    ("gzip-named.csv.gz", "data.csv", MTIME),
    ("pigz-named.csv.gz", "data.csv", MTIME),
    ("gzip-anonymous.gz", "gzip-anonymous", 0),
    ("zlib-wrapper.gz", "zlib-wrapper", 0),
    ("gzip-blob.bin.gz", "blob.bin", MTIME),
    ("gzip-two-members.gz", "gzip-two-members", 0),
];

#[test]
fn tool_written_fixtures_round_trip_through_zip_and_tar_with_identical_bytes() {
    for (fixture, entry, mtime) in CASES {
        for (to, extension) in [(OutputFormat::Zip, "zip"), (OutputFormat::Tar, "tar")] {
            let dir = tempfile::tempdir().unwrap();
            let input = staged(dir.path(), fixture, fixture);
            let archive = dir.path().join(format!("packed.{extension}"));
            run(&input, &archive, to).unwrap();
            let listed = entries(&archive);
            assert_eq!(listed.len(), 1, "{fixture} to {extension}");
            assert_eq!(listed[0].0, entry, "{fixture} to {extension}");
            assert_eq!(listed[0].1, gunzip(&input), "{fixture} to {extension}");

            let back = dir.path().join("back.gz");
            run(&archive, &back, OutputFormat::Gz).unwrap();
            assert_eq!(gunzip(&back), gunzip(&input), "{fixture} via {extension}");
            let head = header(&back);
            assert_eq!(
                head.name.as_deref(),
                Some(entry.as_bytes()),
                "{fixture} via {extension}"
            );
            if mtime != 0 {
                assert_eq!(head.mtime, mtime, "{fixture} via {extension}");
            }
        }
    }
}

#[test]
fn the_header_modification_time_lands_in_the_entry() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-named.csv.gz", "data.csv.gz");
    let archive = dir.path().join("data.tar");
    run(&input, &archive, OutputFormat::Tar).unwrap();
    let bytes = std::fs::read(&archive).unwrap();
    let mtime = String::from_utf8_lossy(&bytes[136..147]).into_owned();
    assert_eq!(u64::from_str_radix(&mtime, 8).unwrap(), u64::from(MTIME));
}

#[test]
fn a_multi_member_gzip_reads_as_one_stream_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-two-members.gz", "joined.gz");
    let report = run(&input, &dir.path().join("joined.zip"), OutputFormat::Zip).unwrap();
    assert_eq!(
        report.notes,
        ["The gzip file holds 2 joined members; they were read as one continuous file, as RFC 1952 defines."]
    );
    let single = staged(dir.path(), "gzip-anonymous.gz", "single.gz");
    let report = run(&single, &dir.path().join("single.zip"), OutputFormat::Zip).unwrap();
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn an_unsafe_header_name_is_cut_to_its_last_component() {
    let dir = tempfile::tempdir().unwrap();
    for (stored, expected) in [
        (&b"../../etc/passwd"[..], "passwd"),
        (b"dir\\sub\\file.txt", "file.txt"),
        (b"/abs/olute.txt", "olute.txt"),
        (b"trailing/", "unsafe"),
        ("caf\u{e9}.txt".as_bytes(), "caf\u{e9}.txt"),
    ] {
        let input = dir.path().join("unsafe.gz");
        std::fs::write(&input, gzip_named(stored, 0, b"body")).unwrap();
        let archive = dir.path().join("unsafe.zip");
        run(&input, &archive, OutputFormat::Zip).unwrap();
        assert_eq!(
            entries(&archive),
            [(expected.to_string(), b"body".to_vec())],
            "{}",
            String::from_utf8_lossy(stored)
        );
    }
}

#[test]
fn levels_change_the_size_but_never_the_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let input = staged(dir.path(), "gzip-named.csv.gz", "data.csv.gz");
    let tar = dir.path().join("data.tar");
    run(&input, &tar, OutputFormat::Tar).unwrap();
    let back = dir.path().join("back.gz");
    let level = iqleb_core::ConvertOptions {
        to: OutputFormat::Gz,
        archive_level: Some(9),
        ..iqleb_core::ConvertOptions::default()
    };
    iqleb_core::convert(&tar, &back, &level, |_| {}).unwrap();
    assert_eq!(gunzip(&back), gunzip(&input));
    let smaller = std::fs::metadata(&back).unwrap().len();
    let stored = iqleb_core::ConvertOptions {
        archive_level: Some(0),
        ..level
    };
    let flat = dir.path().join("flat.gz");
    iqleb_core::convert(&tar, &flat, &stored, |_| {}).unwrap();
    assert_eq!(gunzip(&flat), gunzip(&input));
    assert!(std::fs::metadata(&flat).unwrap().len() > smaller);
}
