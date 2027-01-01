use std::io::Cursor;

use iqleb_core::archive::{
    detect, open_reader, writer, ArchiveFormat, Entry, EntryKind, EntryReader, EntryWriter,
    Timestamp,
};
use iqleb_core::{convert, ConvertOptions, OutputFormat};
use proptest::prelude::*;

use crate::{case_budget, config};

const FORMATS: [ArchiveFormat; 7] = [
    ArchiveFormat::Zip,
    ArchiveFormat::Tar,
    ArchiveFormat::TarGz,
    ArchiveFormat::TarZst,
    ArchiveFormat::TarXz,
    ArchiveFormat::TarBz2,
    ArchiveFormat::SevenZ,
];

const STREAMS: [ArchiveFormat; 4] = [
    ArchiveFormat::Zstd,
    ArchiveFormat::Xz,
    ArchiveFormat::Bzip2,
    ArchiveFormat::Lz4,
];

#[derive(Debug, Clone)]
enum Item {
    File(Vec<u8>),
    Dir,
    Link(String),
}

#[derive(Debug, Clone)]
struct Spec {
    name: String,
    item: Item,
    mode: u32,
    mtime: i64,
}

#[derive(Debug, PartialEq, Eq)]
struct Observed {
    name: String,
    item: String,
    mode: u32,
    mtime: i64,
}

fn extension(format: ArchiveFormat) -> &'static str {
    match format {
        ArchiveFormat::Zip => "zip",
        ArchiveFormat::Tar => "tar",
        ArchiveFormat::TarGz => "tgz",
        ArchiveFormat::TarZst => "tar.zst",
        ArchiveFormat::TarXz => "tar.xz",
        ArchiveFormat::TarBz2 => "tar.bz2",
        ArchiveFormat::SevenZ => "7z",
        ArchiveFormat::Zstd => "zst",
        ArchiveFormat::Xz => "xz",
        ArchiveFormat::Bzip2 => "bz2",
        ArchiveFormat::Lz4 => "lz4",
        _ => unreachable!("not a round-trip format"),
    }
}

fn output_format(format: ArchiveFormat) -> OutputFormat {
    match format {
        ArchiveFormat::Zip => OutputFormat::Zip,
        ArchiveFormat::Tar => OutputFormat::Tar,
        ArchiveFormat::TarGz => OutputFormat::TarGz,
        ArchiveFormat::TarZst => OutputFormat::TarZst,
        ArchiveFormat::TarXz => OutputFormat::TarXz,
        ArchiveFormat::TarBz2 => OutputFormat::TarBz2,
        ArchiveFormat::SevenZ => OutputFormat::SevenZ,
        ArchiveFormat::Zstd => OutputFormat::Zst,
        ArchiveFormat::Xz => OutputFormat::Xz,
        ArchiveFormat::Bzip2 => OutputFormat::Bz2,
        ArchiveFormat::Lz4 => OutputFormat::Lz4,
        _ => unreachable!("not a round-trip format"),
    }
}

fn level(format: ArchiveFormat) -> Option<u32> {
    match format {
        ArchiveFormat::Tar | ArchiveFormat::Lz4 => None,
        ArchiveFormat::TarZst
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::Zstd
        | ArchiveFormat::Xz
        | ArchiveFormat::Bzip2 => Some(1),
        _ => Some(6),
    }
}

fn spec() -> impl Strategy<Value = Spec> {
    let item = prop_oneof![
        prop::collection::vec(any::<u8>(), 0..400).prop_map(Item::File),
        Just(Item::Dir),
        "[a-z./]{1,12}".prop_map(Item::Link),
    ];
    (
        "[a-z0-9]{1,6}(/[a-z0-9]{1,6}){0,2}",
        item,
        prop::sample::select(vec![0o644_u32, 0o755, 0o600, 0o700, 0o4755]),
        (500_000_000_i64..2_000_000_000).prop_map(|seconds| seconds - seconds % 2),
    )
        .prop_map(|(name, item, mode, mtime)| Spec {
            name,
            item,
            mode,
            mtime,
        })
}

fn specs() -> impl Strategy<Value = Vec<Spec>> {
    prop::collection::vec(spec(), 1..8).prop_map(|mut specs| {
        for (index, spec) in specs.iter_mut().enumerate() {
            spec.name = format!("e{index}/{}", spec.name);
        }
        specs
    })
}

fn write_source(path: &std::path::Path, format: ArchiveFormat, specs: &[Spec]) {
    let mut target = writer(format).unwrap();
    let mut sink = Cursor::new(Vec::new());
    target.begin(&mut sink, level(format)).unwrap();
    for spec in specs {
        let (kind, size, body) = match &spec.item {
            Item::File(body) => (EntryKind::File, body.len() as u64, body.as_slice()),
            Item::Dir => (EntryKind::Directory, 0, &[][..]),
            Item::Link(target) => (
                EntryKind::Symlink {
                    target: target.clone().into_bytes(),
                },
                0,
                &[][..],
            ),
        };
        let mut entry = Entry::new(spec.name.clone(), kind, size);
        entry.mode = Some(spec.mode);
        entry.modified = Some(Timestamp {
            seconds: spec.mtime,
            nanos: 0,
        });
        target.start_entry(&mut sink, &entry).unwrap();
        if entry.has_body() {
            target.write_body(&mut sink, body).unwrap();
        }
        target.finish_entry(&mut sink).unwrap();
    }
    target.finish(&mut sink).unwrap();
    std::fs::write(path, sink.into_inner()).unwrap();
}

fn observe(path: &std::path::Path) -> Vec<Observed> {
    let format = detect(path).unwrap().expect("an archive");
    observe_as(path, format)
}

fn observe_as(path: &std::path::Path, format: ArchiveFormat) -> Vec<Observed> {
    let mut reader = open_reader(format, path).unwrap();
    let mut seen = Vec::new();
    while let Some(entry) = reader.next_entry().unwrap() {
        let mut body = Vec::new();
        let mut buf = [0_u8; 512];
        while entry.has_body() {
            let read = reader.read_body(&mut buf).unwrap();
            if read == 0 {
                break;
            }
            body.extend_from_slice(&buf[..read]);
        }
        let item = match &entry.kind {
            EntryKind::File => format!("file {body:?}"),
            EntryKind::Directory => "dir".to_string(),
            EntryKind::Symlink { target } => format!("link {}", String::from_utf8_lossy(target)),
            other => format!("{other:?}"),
        };
        seen.push(Observed {
            name: String::from_utf8_lossy(&entry.name)
                .trim_end_matches('/')
                .to_string(),
            item,
            mode: entry.mode.unwrap_or(0),
            mtime: entry.modified.map_or(0, |time| time.seconds),
        });
    }
    seen
}

fn expected(specs: &[Spec]) -> Vec<Observed> {
    specs
        .iter()
        .map(|spec| Observed {
            name: spec.name.clone(),
            item: match &spec.item {
                Item::File(body) => format!("file {body:?}"),
                Item::Dir => "dir".to_string(),
                Item::Link(target) => format!("link {target}"),
            },
            mode: spec.mode,
            mtime: spec.mtime,
        })
        .collect()
}

fn check(specs: &[Spec], from: ArchiveFormat, to: ArchiveFormat) -> Result<(), TestCaseError> {
    let dir = tempfile::tempdir().map_err(|e| TestCaseError::fail(e.to_string()))?;
    let source = dir.path().join(format!("source.{}", extension(from)));
    write_source(&source, from, specs);
    prop_assert_eq!(observe(&source), expected(specs), "the source itself");
    let output = dir.path().join(format!("output.{}", extension(to)));
    let options = ConvertOptions {
        to: output_format(to),
        archive_level: level(to),
        ..ConvertOptions::default()
    };
    convert(&source, &output, &options, |_| {})
        .map_err(|error| TestCaseError::fail(format!("{from:?} to {to:?}: {error}")))?;
    prop_assert_eq!(observe(&output), expected(specs), "{:?} to {:?}", from, to);
    Ok(())
}

proptest! {
    #![proptest_config(config(case_budget(24)))]

    #[test]
    fn every_pair_keeps_names_kinds_bodies_links_modes_and_times(specs in specs()) {
        for from in FORMATS {
            for to in FORMATS {
                if from == to && level(to).is_none() {
                    continue;
                }
                check(&specs, from, to)?;
            }
        }
    }
}

fn check_stream(body: &[u8], from: ArchiveFormat, to: ArchiveFormat) -> Result<(), TestCaseError> {
    let dir = tempfile::tempdir().map_err(|e| TestCaseError::fail(e.to_string()))?;
    let source = dir.path().join(format!("source.{}", extension(from)));
    let one = Spec {
        name: "ignored".to_string(),
        item: Item::File(body.to_vec()),
        mode: 0o644,
        mtime: 1_000_000_000,
    };
    write_source(&source, from, &[one]);
    let wanted = vec![format!("file {body:?}")];
    let items = |path: &std::path::Path, format| -> Vec<String> {
        observe_as(path, format)
            .into_iter()
            .map(|seen| seen.item)
            .collect()
    };
    prop_assert_eq!(items(&source, from), wanted.clone(), "the source itself");
    let output = dir.path().join(format!("output.{}", extension(to)));
    let options = ConvertOptions {
        to: output_format(to),
        archive_level: level(to),
        ..ConvertOptions::default()
    };
    convert(&source, &output, &options, |_| {})
        .map_err(|error| TestCaseError::fail(format!("{from:?} to {to:?}: {error}")))?;
    prop_assert_eq!(items(&output, to), wanted, "{:?} to {:?}", from, to);
    Ok(())
}

proptest! {
    #![proptest_config(config(case_budget(24)))]

    #[test]
    fn a_single_file_keeps_its_body_through_every_stream_and_archive(
        body in prop::collection::vec(any::<u8>(), 0..2000),
    ) {
        for stream in STREAMS {
            for archive in [ArchiveFormat::Zip, ArchiveFormat::Tar] {
                check_stream(&body, stream, archive)?;
                check_stream(&body, archive, stream)?;
            }
        }
    }
}
