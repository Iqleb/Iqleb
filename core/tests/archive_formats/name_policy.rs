use std::path::Path;

use iqleb_core::archive::{
    detect, open_reader, repack, writer, ArchiveFormat, ArchiveLimits, ArchiveNote, ArchiveOptions,
    ArchiveRequest, MAX_NAME_BYTES,
};
use iqleb_core::ConversionCancellation;

use super::codecs::{archive_level, CODECS, TAR_CODECS};
use super::corpus::{named as zip_of, named_tar as tar_of};
use super::raw::{Member, RawZip, DOS_HOST};
use super::support::{gzip, read_all};

const REFUSED: [(&[u8], &str); 16] = [
    (b"", "archive-name-empty"),
    (b"/etc/passwd", "archive-name-absolute"),
    (b"\\server\\share", "archive-name-absolute"),
    (b"C:/x", "archive-name-drive"),
    (b"z:", "archive-name-drive"),
    (b"..", "archive-name-parent"),
    (b"a/..", "archive-name-parent"),
    (b"../a", "archive-name-parent"),
    (b"a/../../b", "archive-name-parent"),
    (b"a/.. /b", "archive-name-parent"),
    (b"a\\..\\b", "archive-name-parent"),
    (b"a/b/../..", "archive-name-parent"),
    (b"dup", "archive-name-duplicate"),
    (b"./dup", "archive-name-duplicate"),
    (b"dup/", "archive-name-duplicate"),
    (b"x//dup/../dup", "archive-name-parent"),
];

const ACCEPTED: [&[u8]; 14] = [
    b"a",
    b"a/b/c",
    b"dir/",
    b"./a",
    b"a/./b",
    b"...",
    b"..a",
    b"a..",
    b".hidden",
    b"a b",
    b"ab:c",
    b"back\\slash",
    b"caf\xc3\xa9",
    b"\xff\xfe",
];

fn kind_of(ext: &str, bytes: &[u8]) -> Result<Vec<ArchiveNote>, &'static str> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join(format!("input.{ext}"));
    std::fs::write(&input, bytes).unwrap();
    let format = detect(&input).unwrap().unwrap();
    let target = if format == ArchiveFormat::Tar {
        ArchiveFormat::TarGz
    } else {
        ArchiveFormat::Tar
    };
    convert_to(dir.path(), &input, format, target)
}

fn convert_to(
    dir: &Path,
    input: &Path,
    format: ArchiveFormat,
    target: ArchiveFormat,
) -> Result<Vec<ArchiveNote>, &'static str> {
    let output = dir.join("output.bin");
    let mut reader = open_reader(format, input).map_err(|_| "open")?;
    let options = ArchiveOptions {
        level: archive_level(target),
        fail_on_loss: false,
    };
    let limits = ArchiveLimits::default();
    let cancellation = ConversionCancellation::new();
    repack(
        &ArchiveRequest::new(input, &output, &options, &limits, &cancellation),
        &mut reader,
        &mut writer(target).unwrap(),
        |_| {},
    )
    .map(|report| report.notes)
    .map_err(|error| error.kind())
}

fn in_each_format(names: &[&[u8]]) -> Vec<(&'static str, Result<Vec<ArchiveNote>, &'static str>)> {
    let tar = tar_of(names);
    let mut found = vec![
        ("zip", kind_of("zip", &zip_of(names))),
        ("tar", kind_of("tar", &tar)),
        ("tgz", kind_of("tgz", &gzip(&tar))),
    ];
    for codec in TAR_CODECS {
        let ext = codec.tar_extension().unwrap();
        found.push((ext, kind_of(ext, &codec.encode(&tar))));
    }
    found
}

fn in_each_writer(names: &[&[u8]]) -> Vec<(ArchiveFormat, Result<Vec<ArchiveNote>, &'static str>)> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.zip");
    std::fs::write(&input, zip_of(names)).unwrap();
    [
        ArchiveFormat::Tar,
        ArchiveFormat::TarGz,
        ArchiveFormat::TarZst,
        ArchiveFormat::TarXz,
        ArchiveFormat::TarBz2,
    ]
    .into_iter()
    .map(|target| {
        let out = tempfile::tempdir().unwrap();
        (
            target,
            convert_to(out.path(), &input, ArchiveFormat::Zip, target),
        )
    })
    .collect()
}

#[test]
fn every_refused_name_is_refused_alike_by_every_format() {
    for (name, kind) in REFUSED {
        let names: Vec<&[u8]> = if kind == "archive-name-duplicate" {
            vec![b"dup", name]
        } else {
            vec![name]
        };
        for (ext, result) in in_each_format(&names) {
            assert_eq!(
                result.err(),
                Some(kind),
                "{} in {ext}",
                String::from_utf8_lossy(name)
            );
        }
        for (target, result) in in_each_writer(&names) {
            assert_eq!(
                result.err(),
                Some(kind),
                "{} into {target:?}",
                String::from_utf8_lossy(name)
            );
        }
    }
}

#[test]
fn every_accepted_name_is_accepted_alike_by_every_format() {
    for name in ACCEPTED {
        for (ext, result) in in_each_format(&[name]) {
            assert!(
                result.is_ok(),
                "{} in {ext}: {:?}",
                String::from_utf8_lossy(name),
                result.err()
            );
        }
        for (target, result) in in_each_writer(&[name]) {
            assert!(
                result.is_ok(),
                "{} into {target:?}: {:?}",
                String::from_utf8_lossy(name),
                result.err()
            );
        }
    }
}

#[test]
fn a_nul_byte_refuses_in_a_zip_name() {
    let result = kind_of("zip", &zip_of(&[b"a\0b"]));
    assert_eq!(result.err(), Some("archive-name-nul"));
}

#[test]
fn a_backslash_from_a_windows_tool_is_a_separator_and_from_any_other_tool_a_name_byte() {
    let mut windows = Member::stored(b"a\\b", b"x");
    windows.host = DOS_HOST;
    let parent = Member {
        name: b"dir\\..\\..\\x".to_vec(),
        ..windows.clone()
    };
    assert!(kind_of("zip", &RawZip::with(vec![windows.clone()]).build()).is_ok());
    assert_eq!(
        kind_of("zip", &RawZip::with(vec![parent]).build()).err(),
        Some("archive-name-parent")
    );
    let twice = RawZip::with(vec![
        Member {
            name: b"a\\b".to_vec(),
            ..windows
        },
        Member::stored(b"a/b", b"x"),
    ])
    .build();
    assert_eq!(kind_of("zip", &twice).err(), Some("archive-name-duplicate"));
    let unix_twice = zip_of(&[b"a\\b", b"a/b"]);
    assert!(kind_of("zip", &unix_twice).is_ok());
}

fn windows_names(names: &[&[u8]]) -> u64 {
    let notes = kind_of("zip", &zip_of(names)).unwrap();
    notes
        .iter()
        .find_map(|note| match note {
            ArchiveNote::WindowsNames { count } => Some(*count),
            _ => None,
        })
        .unwrap_or(0)
}

#[test]
fn names_windows_cannot_create_are_reported_not_refused() {
    let reserved: Vec<Vec<u8>> = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
        .iter()
        .map(|name| name.as_bytes().to_vec())
        .chain((1..=9).map(|digit| format!("COM{digit}").into_bytes()))
        .chain((1..=9).map(|digit| format!("LPT{digit}").into_bytes()))
        .chain(
            ["COM\u{b9}", "LPT\u{b2}", "COM\u{b3}"]
                .iter()
                .map(|name| name.as_bytes().to_vec()),
        )
        .collect();
    for name in &reserved {
        for variant in [
            name.clone(),
            name.to_ascii_lowercase(),
            [&name[..], b".txt"].concat(),
            [b"dir/", &name[..], b".tar.gz"].concat(),
            [&name[..], b" .txt"].concat(),
        ] {
            assert_eq!(
                windows_names(&[&variant]),
                1,
                "{}",
                String::from_utf8_lossy(&variant)
            );
        }
    }
}

#[test]
fn trailing_dots_and_spaces_and_illegal_bytes_are_reported() {
    for name in [
        &b"file."[..],
        b"file ",
        b"dir./file",
        b"dir /file",
        b"a<b",
        b"a>b",
        b"d/a:b",
        b"a\"b",
        b"a|b",
        b"a?b",
        b"a*b",
        b"a\x01b",
        b"a\x1fb",
    ] {
        assert_eq!(
            windows_names(&[name]),
            1,
            "{}",
            String::from_utf8_lossy(name).escape_debug()
        );
    }
}

#[test]
fn near_miss_names_are_not_reported() {
    for name in [
        &b"CONSOLE"[..],
        b"COM10",
        b"LPT10",
        b"AUXILIARY",
        b"nul_",
        b"xCON",
        b"a.b.c",
        b".hidden",
        b"dir/ok",
        b"..a",
    ] {
        assert_eq!(
            windows_names(&[name]),
            0,
            "{}",
            String::from_utf8_lossy(name)
        );
    }
}

#[test]
fn long_paths_are_carried_unchanged_and_not_reported() {
    let long_component = vec![b'c'; 255];
    let deep: Vec<u8> = std::iter::repeat_n(&b"d"[..], 1500)
        .collect::<Vec<_>>()
        .join(&b'/');
    assert!(deep.len() < MAX_NAME_BYTES);
    for name in [&long_component[..], &deep[..]] {
        let bytes = zip_of(&[name]);
        let notes = kind_of("zip", &bytes).unwrap();
        assert!(notes.is_empty(), "{} bytes", name.len());
    }
}

#[test]
fn letter_case_collisions_are_counted_once_per_extra_name() {
    let notes = kind_of("zip", &zip_of(&[b"Readme", b"README", b"readme", b"other"])).unwrap();
    assert!(notes.contains(&ArchiveNote::CaseCollisions { count: 2 }));
}

fn names_written_by(target: ArchiveFormat, names: &[&[u8]]) -> Vec<Vec<u8>> {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.zip");
    std::fs::write(&input, zip_of(names)).unwrap();
    convert_to(dir.path(), &input, ArchiveFormat::Zip, target).unwrap();
    read_all(&dir.path().join("output.bin"), target)
        .unwrap()
        .into_iter()
        .map(|item| item.entry.name)
        .collect()
}

#[test]
fn every_compressed_tar_writer_carries_the_names_the_plain_tar_writer_carries() {
    for name in ACCEPTED {
        let names = [name];
        let plain = names_written_by(ArchiveFormat::Tar, &names);
        assert_eq!(plain.len(), 1);
        for target in [
            ArchiveFormat::TarGz,
            ArchiveFormat::TarZst,
            ArchiveFormat::TarXz,
            ArchiveFormat::TarBz2,
        ] {
            assert_eq!(
                names_written_by(target, &names),
                plain,
                "{} into {target:?}",
                String::from_utf8_lossy(name)
            );
        }
    }
}

#[test]
fn windows_semantics_are_reported_alike_through_every_compressed_tar() {
    let names: [&[u8]; 4] = [b"CON", b"a<b", b"file.", b"Readme"];
    let tar = tar_of(&names);
    let expected = kind_of("tar", &tar).unwrap();
    assert!(!expected.is_empty());
    for codec in TAR_CODECS {
        let ext = codec.tar_extension().unwrap();
        assert_eq!(
            kind_of(ext, &codec.encode(&tar)).unwrap(),
            expected,
            "{ext}"
        );
    }
}

#[test]
fn a_single_file_stream_is_one_entry_named_by_its_file_whatever_its_body_holds() {
    let body = tar_of(&[b"ok", b"a/../../b", b"/etc/x", b"C:/x"]);
    for codec in CODECS {
        for stem in ["plain", "dotted.name", "caf\u{e9}"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(format!("{stem}.{}", codec.extension()));
            std::fs::write(&path, codec.encode(&body)).unwrap();
            let listed = read_all(&path, codec.single()).unwrap();
            assert_eq!(listed.len(), 1, "{codec:?} {stem}");
            assert_eq!(listed[0].entry.name, stem.as_bytes(), "{codec:?} {stem}");
            assert_eq!(listed[0].body, body, "{codec:?} {stem}");
            let notes = convert_to(dir.path(), &path, codec.single(), ArchiveFormat::Zip);
            assert!(notes.is_ok(), "{codec:?} {stem}: {:?}", notes.err());
        }
    }
}
